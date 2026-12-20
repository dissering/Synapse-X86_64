//! Bounded role inference on the final binding graph. This pass only changes
//! Local.0: no expression, identity, capture mode, field, global or type changes.
//! Candidate priorities rank evidence; they are not probabilities or effect facts.
use std::{borrow::Cow, collections::{BTreeMap, BTreeSet}, fmt::Write};

use parking_lot::Mutex;
use rustc_hash::{FxHashMap, FxHashSet};
use triomphe::Arc;

use crate::{Block, Call, Function, LValue, Literal, RValue, RcLocal, Select, Statement, Traverse, Upvalue};

#[derive(Clone, Copy)]
pub struct Options {
    pub dont_reuse_var: bool,
    pub emit_report: bool,
    pub node_budget: usize,
    pub binding_budget: usize,
    pub depth_budget: usize,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            dont_reuse_var: false,
            emit_report: false,
            node_budget: 100_000,
            binding_budget: 50_000,
            depth_budget: 256,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Candidate {
    pub name: String,
    pub priority: u8,
    pub reason: &'static str,
    pub witness: String,
    pub from_binding: Option<u64>,
}

#[derive(Debug)]
pub struct BindingReport {
    pub id: u64,
    pub before: String,
    pub after: String,
    pub name_tier: crate::NameTier,
    pub kind: &'static str,
    pub scope: Option<usize>,
    pub status: &'static str,
    pub candidates: Vec<Candidate>,
    pub type_evidence: Vec<TypeEvidence>,
}

#[derive(Debug, Clone)]
pub struct TypeEvidence {
    pub representation: String,
    pub origin: &'static str,
}

#[derive(Debug, Default)]
pub struct Report {
    pub visited_nodes: usize,
    pub binding_count: usize,
    pub scope_count: usize,
    pub renamed: usize,
    pub conflicts: usize,
    pub unresolved_calls: usize,
    pub refused_edges: usize,
    pub budget_exhausted: bool,
    pub bindings: Vec<BindingReport>,
}

struct Node {
    local: RcLocal,
    name_tier: crate::NameTier,
    before: String,
    kind: &'static str,
    scope: Option<usize>,
    ambiguous_owner: bool,
    writes: usize,
    reads: usize,
    ref_capture: bool,
    source_protected: bool,
    key_use: bool,
    module_leaf: Option<String>,
    candidates: Vec<Candidate>,
    type_evidence: Vec<TypeEvidence>,
    overflow: bool,
    changed_round: u8,
    /// The byte length of the base a namer counted from to spell `before`, and
    /// its counter (`part` and 2 for `part2`; `v` and 7 for `v7`): what suffix
    /// compaction may return to.
    stem: Option<(usize, usize)>,
    /// The spelling compaction tries before counting from the base: the
    /// private field the base was read from (`_light` for `light2` of
    /// `self._light`). Never for a recorded source name.
    alternative: Option<String>,
    /// Clock at which the binding becomes visible: the end of its declaring
    /// statement, or the start of a parameter's or loop variable's body.
    visible_from: Option<u32>,
    /// `[visible_from, exit of its scope]` on the graph clock (`Graph::tick`).
    region: Option<(u32, u32)>,
    /// The clock of every reference (read, write or capture) and of the
    /// declaration itself, in order.
    references: Vec<u32>,
    /// Where the binding was first met in the walk (its index in `order`).
    position: usize,
}

enum ReturnRole {
    Binding(u64),
    Field(String),
}

struct FunctionRoles {
    parameters: Vec<u64>,
    // Only a straight-line body with a fixed tuple of scalar local/field
    // reads. Field names describe result roles, not effect-free value aliases.
    // Never a guessed open pack, implicit nil, branch or nested-function return.
    returns: Option<Vec<ReturnRole>>,
    variadic: bool,
}

struct ResultUse {
    callee: Option<u64>,
    arguments: Option<usize>,
    destinations: Vec<Option<u64>>,
}

struct Graph {
    options: Options,
    nodes: BTreeMap<u64, Node>,
    order: Vec<u64>,
    scopes: Vec<Option<usize>>,
    /// One preorder clock over statements, references and scope exits. Two
    /// statements of one scope are ordered, and a binding's region is never
    /// empty (it holds at least its scope's exit).
    clock: u32,
    /// The bindings each scope declares, closed into regions at its exit.
    scope_declarations: Vec<Vec<u64>>,
    /// Globals the output prints without a node for them (`table.pack` of an
    /// open SETLIST, `vector.create` of a vector literal, ...): no binding may
    /// take these names anywhere.
    globals: BTreeSet<String>,
    /// The clocks at which the tree reads or writes each global.
    global_references: FxHashMap<String, Vec<u32>>,
    copies: Vec<(u64, u64)>,
    functions: BTreeMap<u64, FunctionRoles>,
    results: Vec<ResultUse>,
    reads: Vec<(u64, String)>,
    joins: Vec<(u64, u64, u64)>,
    calls: Vec<(Option<u64>, Vec<Option<u64>>)>,
    /// `local value = use(state)`: (value, state).
    state_reads: Vec<(u64, u64)>,
    /// Locals declared as a table constructor.
    tables: BTreeSet<u64>,
    /// The locals `merge(table, props)` calls start from.
    merge_bases: Vec<u64>,
    /// `local a, b = helper(...)` calls the de-inliner rebuilt: (helper,
    /// result locals, the constant arguments by position).
    rebuilt_results: Vec<(u64, Vec<Option<u64>>, Vec<Option<RValue>>)>,
    /// The function each local is declared as, read only for the helpers of
    /// `rebuilt_results`.
    closures: BTreeMap<u64, Arc<Mutex<Function>>>,
    report: Report,
}

// Explanations never participate in candidate ranking, deduplication or budgets.
// Source-only callers still collect all naming evidence, but need no report text.
fn report_witness(emit: bool, build: impl FnOnce() -> String) -> String {
    if emit { build() } else { String::new() }
}

fn generated(name: &str) -> bool {
    let mut chars = name.chars();
    matches!(chars.next(), Some('p' | 'v')) && chars.all(|c| c.is_ascii_digit())
}

/// `v7` counts from `v`, `p3` from `p`.
fn generated_stem(name: &str) -> Option<(usize, usize)> {
    let stem = name.get(..1).filter(|_| generated(name))?;
    Some((1, crate::name_spelling::suffix_of(name, stem)?))
}

/// A local named only after the Fusion constructor that made it (`computed`
/// for `scope:Computed(..)`, `value` for `scope:Value(..)`): strong role
/// evidence, such as the property it is bound to, names it better.
fn weak(node: &Node) -> bool {
    node.name_tier == crate::NameTier::TypeFallback
        || node.kind == "local" && matches!(node.before.trim_end_matches(|c: char| c.is_ascii_digit()), "computed" | "value")
}

/// The name `node` carries before any counter a namer added (`part` for
/// `part2`): what its role is when another binding borrows it.
fn base_name(node: &Node) -> &str {
    node.stem.map_or(&node.before, |(stem, _)| &node.before[..stem])
}

/// The lowest priority that renames `node`'s current name.
fn rename_floor(node: &Node) -> u8 {
    if node.name_tier == crate::NameTier::TypeFallback { 21 }
    else if weak(node) { 80 } else { 40 }
}

fn useful(name: &str) -> bool {
    name.len() <= 64
        && crate::valid_source_name(name)
        && name != "self"
        && name != "_"
        && !generated(name)
}

fn string(value: &RValue) -> Option<&str> {
    match value {
        RValue::Literal(Literal::String(bytes)) => std::str::from_utf8(bytes).ok(),
        _ => None,
    }
}

fn field_role(key: &str) -> Option<String> {
    // Internal warning/constant keys with shouting underscore-separated words
    // are poor parameter roles (and lowercasing only their first letter yields
    // names such as eXTREMELY_DANGEROUS_usedAsValue). Keep the prior name instead.
    // Ordinary private fields such as `_scope` still carry useful role evidence.
    if key.contains('_')
        && key.split('_').any(|word| {
            word.len() > 1
                && word
                    .bytes()
                    .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
        })
    {
        return None;
    }
    crate::name_locals::param_name_from_field_key(key)
}

/// `FrameClock()` builds a `frameClock` (`name_locals::type_call_name`).
fn type_call_role(value: &RValue) -> Option<String> {
    let RValue::Local(callee) = as_call(value)?.value.as_ref() else { return None; };
    let name = callee.0.lock().0.clone()?;
    crate::name_locals::type_call_name(&name)
}

/// `Utils.merge` or a local `merge`: a call merging tables into a new one.
fn is_merge(callee: &RValue) -> bool {
    match callee {
        RValue::Index(index) => matches!(string(&index.right), Some("merge" | "Merge")),
        RValue::Local(local) => local.0.lock().0.as_deref() == Some("merge"),
        _ => false,
    }
}

/// The state a Fusion read `use(state)` (or `use(state) or default`) reads.
fn state_read_source(value: &RValue) -> Option<u64> {
    let value = match value {
        RValue::Binary(binary) if binary.operation == crate::BinaryOperation::Or => &*binary.left,
        value => value,
    };
    let call = as_call(value)?;
    let [RValue::Local(state)] = call.arguments.as_slice() else { return None; };
    let reader = match call.value.as_ref() {
        RValue::Local(callee) => callee.0.lock().0.clone()?,
        RValue::Global(global) => String::from_utf8_lossy(&global.0).into_owned(),
        RValue::Index(index) => string(&index.right)?.to_owned(),
        _ => return None,
    };
    crate::name_locals::is_state_reader(&reader).then(|| state.stable_id())
}

fn local_id(value: &RValue) -> Option<u64> {
    value.as_local().map(RcLocal::stable_id)
}

/// Describe a retained arithmetic snapshot after motion has finished. These
/// names describe syntax, not recovered source names or runtime numeric facts.
/// Keep this deliberately small: generic `sum/product/value` labels obscure
/// dependencies, while midpoint and half-of-a-named-quantity carry a role.
fn arithmetic_snapshot_role(value: &RValue) -> Option<String> {
    let RValue::Binary(binary) = value else { return None; };
    if binary.operation != crate::BinaryOperation::Div
        || !matches!(&*binary.right, RValue::Literal(Literal::Number(n)) if *n == 2.0) { return None; }
    if let RValue::Binary(sum) = &*binary.left && sum.operation == crate::BinaryOperation::Add {
        let axis = |value: &RValue| -> Option<char> {
            let name = match value {
                RValue::Local(local) => local.0.lock().0.clone(),
                RValue::Index(index) => string(&index.right).map(str::to_owned),
                _ => None,
            }?;
            let mut chars = name.chars(); let first = chars.next()?;
            (matches!(first, 'X' | 'Y' | 'Z' | 'x' | 'y' | 'z') && chars.all(|c| c.is_ascii_digit()))
                .then_some(first.to_ascii_uppercase())
        };
        if let Some(first) = axis(&sum.left) && axis(&sum.right) == Some(first) {
            return Some(format!("midpoint{first}"));
        }
        return Some("midpoint".into());
    }
    let subject = match &*binary.left {
        RValue::Local(local) => local.0.lock().0.clone(),
        RValue::Index(index) => string(&index.right).and_then(field_role),
        _ => None,
    }?;
    if !useful(&subject) || subject.len() > 32 { return None; }
    let stem = subject.trim_end_matches(|c: char| c.is_ascii_digit());
    if matches!(stem, "vector" | "number" | "value" | "data" | "object" | "item" | "result") { return None; }
    let mut chars = subject.chars();
    Some(format!("half{}{}", chars.next()?.to_ascii_uppercase(), chars.as_str()))
}

fn as_call(value: &RValue) -> Option<&Call> {
    match value {
        RValue::Call(c) | RValue::Select(Select::Call(c)) => Some(c),
        _ => None,
    }
}

// Only a syntactically static script path. This is naming context, not module
// resolution or a claim that require is pure or that exports have known types.
fn module_leaf(value: &RValue) -> Option<String> {
    let call = as_call(value)?;
    if !matches!(&*call.value, RValue::Global(g) if g.0 == b"require") || call.arguments.len() != 1
    {
        return None;
    }
    let mut current = &call.arguments[0];
    let mut leaf = None;
    for _ in 0..64 {
        match current {
            RValue::Index(index) => {
                let key = string(&index.right)?;
                if !useful(key) {
                    return None;
                }
                if leaf.is_none() {
                    leaf = Some(key.to_string());
                }
                current = &index.left;
            }
            RValue::Global(g) if g.0 == b"script" => {
                return leaf.filter(|name| {
                    name.as_bytes()[0].is_ascii_uppercase() && name != "Parent" && name != "Init"
                })
            }
            _ => return None,
        }
    }
    None
}

// Assertion messages must name exactly one identifier, and the guard must
// refer to exactly one local through supported expressions. No free-text guess.
fn assertion_name(message: &str) -> Option<&str> {
    let parts: Vec<_> = message.split('`').take(4).collect();
    (parts.len() == 3 && useful(parts[1])).then(|| parts[1])
}

fn guard_local(value: &RValue, depth: usize) -> Option<u64> {
    fn collect(value: &RValue, depth: usize, ids: &mut BTreeSet<u64>) -> bool {
        if depth == 0 {
            return false;
        }
        match value {
            RValue::Local(local) => {
                ids.insert(local.stable_id());
                true
            }
            RValue::Literal(_) => true,
            RValue::Unary(_) | RValue::Binary(_) => value
                .rvalues()
                .into_iter()
                .all(|v| collect(v, depth - 1, ids)),
            RValue::Call(c) | RValue::Select(Select::Call(c))
                if matches!(&*c.value, RValue::Global(g) if g.0 == b"typeof" || g.0 == b"type")
                    && c.arguments.len() == 1 =>
            {
                collect(&c.arguments[0], depth - 1, ids)
            }
            _ => false,
        }
    }
    let mut ids = BTreeSet::new();
    (collect(value, depth.min(64), &mut ids) && ids.len() == 1).then(|| *ids.first().unwrap())
}

impl Graph {
    fn new(options: Options) -> Self {
        Self {
            options, nodes: BTreeMap::new(), order: Vec::new(), scopes: vec![None],
            clock: 0, scope_declarations: vec![Vec::new()], global_references: FxHashMap::default(),
            globals: BTreeSet::new(), copies: Vec::new(), functions: BTreeMap::new(),
            results: Vec::new(), reads: Vec::new(), joins: Vec::new(), calls: Vec::new(),
            state_reads: Vec::new(), tables: BTreeSet::new(), merge_bases: Vec::new(),
            rebuilt_results: Vec::new(), closures: BTreeMap::new(),
            report: Report::default(),
        }
    }

    fn visit(&mut self, depth: usize) -> bool {
        if self.report.budget_exhausted {
            return false;
        }
        if depth > self.options.depth_budget
            || self.report.visited_nodes >= self.options.node_budget
        {
            self.report.budget_exhausted = true;
            return false;
        }
        self.report.visited_nodes += 1;
        true
    }

    fn node(&mut self, local: &RcLocal) -> Option<&mut Node> {
        let id = local.stable_id();
        if !self.nodes.contains_key(&id) {
            if self.nodes.len() >= self.options.binding_budget {
                self.report.budget_exhausted = true;
                return None;
            }
            let data = local.0.lock();
            let before = data.0.clone().unwrap_or_default();
            let source_protected = !data.2.is_empty();
            // Only a counter some pass appended (and recorded) is one: in
            // `wheel_2` for the child `Wheel_2` the number is evidence. A
            // recorded source name only ever compacts back to itself.
            let stem = data
                .namer_stem()
                .map(|(stem, counter)| (stem.len(), counter))
                .or_else(|| generated_stem(&before))
                .filter(|&(stem, _)| !source_protected || data.source_name() == Some(&before[..stem]));
            let alternative = data
                .namer_stem()
                .filter(|_| data.4.private_stem && !source_protected)
                .map(|(stem, _)| format!("_{stem}"));
            let mut candidates = vec![Candidate {
                name: before.clone(),
                priority: 20,
                reason: "prior_deterministic_namer",
                witness: report_witness(self.options.emit_report, || "selected legacy name; legacy alternatives are not collected here".into()),
                from_binding: None,
            }];
            for source in &data.2 {
                candidates.push(Candidate {
                    name: source.name.clone(),
                    priority: 255,
                    reason: "recorded_source_binding",
                    witness: report_witness(self.options.emit_report, || format!("{:?}", source.origin)),
                    from_binding: None,
                });
            }
            if data.4.conditional_result && !data.4.parameter && generated(&before) {
                candidates.push(Candidate {
                    name: "selected".into(), priority: 40,
                    reason: "preserved_conditional_result",
                    witness: report_witness(self.options.emit_report, || "private two-arm SSA join; returned and observed separately; no source spelling claim".into()),
                    from_binding: None,
                });
            }
            let type_evidence = data.1.as_ref().filter(|_| self.options.emit_report).map(|hint| TypeEvidence {
                representation: hint.clone(), origin: "recorded_bytecode_local_type_naming_hint",
            }).into_iter().collect();
            let name_tier = data.4.name_tier;
            drop(data);
            self.nodes.insert(
                id,
                Node {
                    local: local.clone(),
                    name_tier,
                    before,
                    kind: "external",
                    scope: None,
                    ambiguous_owner: false,
                    writes: 0,
                    reads: 0,
                    ref_capture: false,
                    source_protected,
                    key_use: false,
                    module_leaf: None,
                    candidates,
                    type_evidence,
                    overflow: false,
                    changed_round: 0,
                    stem,
                    alternative,
                    visible_from: None,
                    region: None,
                    references: Vec::new(),
                    position: self.order.len(),
                },
            );
            self.order.push(id);
        }
        self.nodes.get_mut(&id)
    }

    fn declare(&mut self, local: &RcLocal, scope: usize, kind: &'static str) {
        if let Some(node) = self.node(local) {
            if node.scope.is_some() {
                node.ambiguous_owner = true;
            }
            node.scope = Some(scope);
            node.kind = kind;
            self.scope_declarations[scope].push(local.stable_id());
        }
    }

    fn tick(&mut self) -> u32 {
        self.clock += 1;
        self.clock
    }

    /// A read, write or capture of `local` at the current point.
    fn reference(&mut self, local: &RcLocal) -> Option<&mut Node> {
        let at = self.tick();
        let node = self.node(local)?;
        node.references.push(at);
        Some(node)
    }

    fn global_reference(&mut self, name: &[u8]) {
        let at = self.tick();
        // A name no identifier spells prints as `getfenv(1)["name"]`.
        if !crate::formatter::Formatter::<std::fmt::Formatter>::is_valid_name(name) {
            self.globals.insert("getfenv".into());
        }
        let name = String::from_utf8_lossy(name);
        match self.global_references.get_mut(name.as_ref()) {
            Some(clocks) => clocks.push(at),
            None => {
                self.global_references.insert(name.into_owned(), vec![at]);
            }
        }
    }

    /// The bindings `locals` become visible at `at`. The declaration counts
    /// as a reference too, so two bindings of one name never overlap, even
    /// unread: no output shadows a binding.
    fn make_visible<'b>(&mut self, locals: impl IntoIterator<Item = &'b RcLocal>, at: u32) {
        for local in locals {
            if let Some(node) = self.nodes.get_mut(&local.stable_id())
                && node.visible_from.is_none()
            {
                node.visible_from = Some(at);
                // A local function's body references it before its statement ends.
                let position = node.references.partition_point(|&earlier| earlier < at);
                node.references.insert(position, at);
            }
        }
    }

    /// Close the regions of the bindings `scope` declared.
    fn exit_scope(&mut self, scope: usize) {
        let exit = self.tick();
        for id in std::mem::take(&mut self.scope_declarations[scope]) {
            if let Some(node) = self.nodes.get_mut(&id)
                && node.scope == Some(scope)
                && let Some(start) = node.visible_from
            {
                node.region = Some((start, exit));
            }
        }
    }

    fn candidate(&mut self, id: u64, candidate: Candidate) -> bool {
        if !useful(&candidate.name) {
            return false;
        }
        let Some(node) = self.nodes.get_mut(&id) else {
            return false;
        };
        if let Some(existing) = node.candidates.iter_mut().find(|c| {
            c.name == candidate.name
                && c.reason == candidate.reason
                && c.from_binding == candidate.from_binding
        }) {
            if candidate.priority > existing.priority {
                *existing = candidate;
                return true;
            }
        } else if node.candidates.len() < 24 {
            node.candidates.push(candidate);
            return true;
        } else {
            node.overflow = true;
        }
        false
    }

    fn role(&mut self, key: &RValue, value: &RValue) {
        let (Some(key), RValue::Local(local)) = (string(key), value) else {
            return;
        };
        let Some(name) = field_role(key) else {
            return;
        };
        self.node(local);
        self.candidate(
            local.stable_id(),
            Candidate {
                name,
                priority: 85,
                reason: "record_field_value",
                witness: report_witness(self.options.emit_report, || key.into()),
                from_binding: None,
            },
        );
    }

    fn key(&mut self, value: &RValue) {
        if let RValue::Local(local) = value
            && let Some(node) = self.node(local)
        {
            node.key_use = true;
        }
    }

    fn call(&mut self, call: &Call) {
        if call.arguments.len() >= 2
            && let RValue::Local(base) = &call.arguments[0]
            && is_merge(&call.value)
        {
            self.merge_bases.push(base.stable_id());
        }
        self.calls.push((
            local_id(&call.value),
            call.arguments.iter().map(local_id).collect(),
        ));
        if matches!(&*call.value, RValue::Global(g) if g.0 == b"assert")
            && call.arguments.len() == 2
            && let Some(message) = string(&call.arguments[1])
            && let Some(name) = assertion_name(message)
            && let Some(id) = guard_local(&call.arguments[0], self.options.depth_budget)
            && self
                .nodes
                .get(&id)
                .is_some_and(|node| node.kind == "parameter")
        {
            self.candidate(
                id,
                Candidate {
                    name: name.into(),
                    priority: 95,
                    reason: "assertion_parameter",
                    witness: report_witness(self.options.emit_report, || format!("assert guard with one binding; message identifier `{name}`")),
                    from_binding: None,
                },
            );
        }
    }

    fn expression(&mut self, value: &RValue, scope: usize, depth: usize) {
        if !self.visit(depth) {
            return;
        }
        match value {
            RValue::Local(local) => {
                if let Some(node) = self.reference(local) {
                    node.reads += 1;
                }
            }
            RValue::Global(global) => self.global_reference(&global.0),
            // Vector literals print through the `vector` library.
            RValue::Literal(Literal::Vector(..) | Literal::VectorD(..)) => {
                self.globals.insert("vector".into());
            }
            RValue::Closure(closure) => {
                for upvalue in &closure.upvalues {
                    let (Upvalue::Copy(local) | Upvalue::Ref(local)) = upvalue;
                    if let Some(node) = self.reference(local) {
                        node.ref_capture |= matches!(upvalue, Upvalue::Ref(_));
                    }
                }
                let child = self.child_scope(scope);
                let function = closure.function.lock();
                for (index, parameter) in function.parameters.iter().enumerate() {
                    self.declare(parameter, child, "parameter");
                    if self.options.emit_report && let Some(node) = self.nodes.get_mut(&parameter.stable_id()) {
                        if let Some(annotation) = function.parameter_annotations.get(index).and_then(Option::as_ref) {
                            node.type_evidence.push(TypeEvidence { representation: annotation.clone(),
                                origin: "recorded_bytecode_parameter_annotation" });
                        }
                        if let Some(hint) = function.parameter_name_hints.get(index).and_then(Option::as_ref) {
                            node.type_evidence.push(TypeEvidence { representation: hint.clone(),
                                origin: "recorded_bytecode_parameter_type_naming_hint" });
                        }
                    }
                }
                let body = self.tick();
                self.make_visible(&function.parameters, body);
                self.block(&function.body, child, depth + 1);
                self.exit_scope(child);
                return;
            }
            RValue::Table(table) => {
                for (key, value) in &table.0 {
                    if let Some(key) = key {
                        self.key(key);
                        self.role(key, value);
                    }
                }
            }
            RValue::Index(index) => self.key(&index.right),
            RValue::Call(call) | RValue::Select(Select::Call(call)) => self.call(call),
            RValue::MethodCall(_) | RValue::Select(Select::MethodCall(_)) => {
                self.report.unresolved_calls += 1
            }
            _ => {}
        }
        value.visit_rvalues(&mut |child| {
            self.expression(child, scope, depth + 1);
            true
        });
    }

    fn child_scope(&mut self, parent: usize) -> usize {
        let child = self.scopes.len();
        self.scopes.push(Some(parent));
        self.scope_declarations.push(Vec::new());
        child
    }

    fn child_block(&mut self, block: &Block, parent: usize, depth: usize) {
        let child = self.child_scope(parent);
        self.block(block, child, depth + 1);
        self.exit_scope(child);
    }

    fn block(&mut self, block: &Block, scope: usize, depth: usize) {
        for (index, statement) in block.iter().enumerate() {
            if !self.visit(depth) {
                return;
            }
            let start = self.tick();
            if let Statement::If(branch) = statement {
                let arm = |body: &Block| -> Option<(u64, u64)> {
                    if body.len() != 1 { return None; }
                    let Statement::Assign(a) = &body[0] else { return None; };
                    if a.prefix || a.left.len() != 1 || a.right.len() != 1 { return None; }
                    Some((a.left[0].as_local()?.stable_id(), local_id(&a.right[0])?))
                };
                let (a, b) = (arm(&branch.then_block.lock()), arm(&branch.else_block.lock()));
                if let (Some((dest, left)), Some((other, right))) = (a, b) {
                    if dest == other && index > 0 {
                        if let Statement::Assign(declaration) = &block[index - 1] {
                            if declaration.prefix && declaration.left.len() == 1
                                && declaration.left[0].as_local().is_some_and(|l| l.stable_id() == dest)
                                && (declaration.right.is_empty() || matches!(declaration.right.as_slice(), [RValue::Literal(Literal::Nil)])) {
                                self.joins.push((dest, left, right));
                            }
                        }
                    }
                }
            }
            match statement {
                Statement::Assign(assign) => {
                    for left in &assign.left {
                        match left {
                            LValue::Local(local) => {
                                let node = if assign.prefix {
                                    self.declare(local, scope, "local");
                                    self.node(local)
                                } else {
                                    self.reference(local)
                                };
                                if let Some(node) = node {
                                    node.writes += 1;
                                }
                            }
                            LValue::Global(global) => self.global_reference(&global.0),
                            LValue::Index(index) => {
                                self.key(&index.right);
                                self.expression(&index.left, scope, depth + 1);
                                self.expression(&index.right, scope, depth + 1);
                            }
                        }
                    }
                    if assign.right.len() == 1 {
                        if let Some(call) = as_call(&assign.right[0]) {
                            // In assignment position the lifter also uses
                            // Select::Call for a fixed multi-result CALL. The
                            // formatter emits it bare; the LHS fixes its arity.
                            self.results.push(ResultUse { callee: local_id(&call.value),
                                arguments: call.arguments.last().is_none_or(|arg| !matches!(arg, RValue::Call(_) | RValue::MethodCall(_) | RValue::VarArg(_))).then_some(call.arguments.len()),
                                destinations: assign.left.iter().map(|v| v.as_local().map(RcLocal::stable_id)).collect() });
                            if call.rebuilt.is_some() && assign.prefix && let Some(callee) = local_id(&call.value) {
                                self.rebuilt_results.push((callee, assign.left.iter().map(|v| v.as_local().map(RcLocal::stable_id)).collect(),
                                    call.arguments.iter().map(|a| matches!(a, RValue::Literal(_)).then(|| a.clone())).collect()));
                            }
                        }
                    }
                    for (left, right) in assign.left.iter().zip(&assign.right) {
                        match left {
                            LValue::Index(index) => self.role(&index.right, right),
                            LValue::Local(local) => {
                                if let RValue::Local(source) = right {
                                    self.copies.push((local.stable_id(), source.stable_id()));
                                }
                                if assign.prefix && !assign.parallel && assign.left.len() == 1 && assign.right.len() == 1
                                    && let Some(name) = arithmetic_snapshot_role(right)
                                {
                                    self.candidate(local.stable_id(), Candidate {
                                        name, priority: 40, reason: "retained_arithmetic_snapshot",
                                        witness: report_witness(self.options.emit_report, || "final expression shape; naming context only, not a numeric or motion proof".into()),
                                        from_binding: None,
                                    });
                                }
                                if assign.prefix && let RValue::Table(_) = right {
                                    self.tables.insert(local.stable_id());
                                }
                                if assign.prefix && assign.left.len() == 1
                                    && let RValue::Table(table) = right
                                    && let Some(name) = crate::name_locals::module_table_hint(table)
                                {
                                    self.candidate(local.stable_id(), Candidate {
                                        name, priority: 45, reason: "module_table",
                                        witness: report_witness(self.options.emit_report, || "table of required modules; role only".into()),
                                        from_binding: None,
                                    });
                                }
                                if assign.prefix && assign.left.len() == 1
                                    && let Some(state) = state_read_source(right)
                                {
                                    self.state_reads.push((local.stable_id(), state));
                                }
                                if assign.prefix && assign.left.len() == 1
                                    && let Some(name) = type_call_role(right)
                                {
                                    self.candidate(local.stable_id(), Candidate {
                                        name, priority: 41, reason: "type_named_call",
                                        witness: report_witness(self.options.emit_report, || "call to a local function named like a type; role only".into()),
                                        from_binding: None,
                                    });
                                }
                                if let Some(node) = self.nodes.get_mut(&local.stable_id()) {
                                    node.module_leaf = module_leaf(right);
                                }
                                if let RValue::Index(index) = right {
                                    if let Some(role) = string(&index.right).and_then(field_role) {
                                        self.reads.push((local.stable_id(), role));
                                    }
                                }
                                if let RValue::Closure(closure) = right {
                                    self.closures.insert(local.stable_id(), closure.function.0.clone());
                                    let function = closure.function.lock();
                                    let returns = (function.body.len() <= self.options.node_budget && function.parameters.len() <= self.options.binding_budget).then(|| function.body.last()).flatten().and_then(|tail| {
                                        let Statement::Return(ret) = tail else { return None; };
                                        if function.body.iter().take(function.body.len() - 1).any(|s| !matches!(s,
                                            Statement::Assign(_) | Statement::Call(_) | Statement::MethodCall(_))) {
                                            return None;
                                        }
                                        ret.values.iter().map(|value| match value {
                                            RValue::Local(local) => Some(ReturnRole::Binding(local.stable_id())),
                                            RValue::Index(index) => string(&index.right).and_then(field_role).map(ReturnRole::Field),
                                            _ => None,
                                        }).collect::<Option<Vec<_>>>()
                                    });
                                    self.functions.insert(local.stable_id(), FunctionRoles {
                                        parameters: function.parameters.iter().map(RcLocal::stable_id).collect(),
                                        returns, variadic: function.is_variadic,
                                    });
                                }
                            }
                            _ => {}
                        }
                    }
                }
                Statement::Call(call) => self.call(call),
                Statement::MethodCall(_) => self.report.unresolved_calls += 1,
                Statement::SetList(list) => {
                    if let Some(node) = self.reference(&list.object_local) {
                        node.reads += 1;
                    }
                    if list.tail.is_some() {
                        self.globals.insert("table".into());
                    }
                }
                Statement::Close(close) => {
                    for local in &close.locals {
                        if let Some(node) = self.reference(local) {
                            node.reads += 1;
                        }
                    }
                    self.globals.insert("__close_uv".into());
                }
                // Repeat's condition is in its body's scope.
                Statement::Repeat(repeat) => {
                    let child = self.child_scope(scope);
                    self.block(&repeat.block.lock(), child, depth + 1);
                    self.expression(&repeat.condition, child, depth + 1);
                    self.exit_scope(child);
                    continue;
                }
                _ => {}
            }
            statement.visit_rvalues(&mut |value| {
                self.expression(value, scope, depth + 1);
                true
            });
            match statement {
                Statement::If(branch) => {
                    self.child_block(&branch.then_block.lock(), scope, depth);
                    self.child_block(&branch.else_block.lock(), scope, depth);
                }
                Statement::While(loop_) => self.child_block(&loop_.block.lock(), scope, depth),
                Statement::NumericFor(loop_) => {
                    let child = self.child_scope(scope);
                    self.declare(&loop_.counter, child, "iteration");
                    let body = self.tick();
                    self.make_visible([&loop_.counter], body);
                    self.block(&loop_.block.lock(), child, depth + 1);
                    self.exit_scope(child);
                }
                Statement::GenericFor(loop_) => {
                    let child = self.child_scope(scope);
                    for local in &loop_.res_locals {
                        self.declare(local, child, "iteration");
                    }
                    let body = self.tick();
                    self.make_visible(&loop_.res_locals, body);
                    self.block(&loop_.block.lock(), child, depth + 1);
                    self.exit_scope(child);
                }
                _ => {}
            }
            // A declared local is visible after its statement, except that
            // `local f = function ... end` prints as `local function f`, whose
            // body already sees `f`.
            if let Statement::Assign(assign) = statement
                && assign.prefix
            {
                let local_function = matches!(
                    (assign.left.as_slice(), assign.right.as_slice()),
                    ([LValue::Local(_)], [RValue::Closure(_)])
                );
                let visible = if local_function { start } else { self.tick() };
                self.make_visible(assign.left.iter().filter_map(LValue::as_local), visible);
            }
        }
    }

    fn immutable(&self, id: u64) -> bool {
        self.nodes.get(&id).is_some_and(|node| {
            !node.ambiguous_owner
                && !node.ref_capture
                && node.scope.is_some()
                && if node.kind == "parameter" {
                    node.writes == 0
                } else {
                    node.kind == "local" && node.writes == 1
                }
        })
    }

    fn resolvable_function(&self, id: u64) -> bool {
        // A Ref capture alone does not rebind a function. Resolve only a
        // lexically owned closure declaration with exactly one write in the
        // entire graph, including nested closures. Value-role copy edges still
        // use the stricter immutable() gate and never unify capture cells.
        self.functions.contains_key(&id) && self.nodes.get(&id).is_some_and(|node|
            node.kind == "local" && node.writes == 1 && node.scope.is_some() && !node.ambiguous_owner)
    }

    /// The one name the best useful candidates of `id` agree on, if they rank
    /// at 40 or above.
    fn best(&self, id: u64) -> Option<(String, u8)> {
        let candidates = &self.nodes[&id].candidates;
        let priority = candidates.iter().filter(|c| useful(&c.name)).map(|c| c.priority).max()?;
        let names: BTreeSet<_> = candidates.iter().filter(|c| c.priority == priority).map(|c| &c.name).collect();
        (priority >= 40 && names.len() == 1).then(|| ((*names.first().unwrap()).clone(), priority))
    }

    fn propagate<const INCREMENTAL: bool>(&mut self) {
        let mut edges = Vec::new();
        for &(left, right) in &self.copies {
            if self.immutable(left) && self.immutable(right) {
                edges.push((left, right, "immutable_copy_role"));
                edges.push((right, left, "immutable_copy_role"));
            } else {
                self.report.refused_edges += 1;
            }
        }
        for (callee, arguments) in &self.calls {
            let Some(id) = callee.filter(|id| self.resolvable_function(*id)) else {
                self.report.unresolved_calls += 1;
                continue;
            };
            let Some(function) = self.functions.get(&id) else {
                self.report.unresolved_calls += 1;
                continue;
            };
            // Only exact-arity local arguments are connected, never guessed tail
            // results, dynamic dispatch, writes or mutable capture cells.
            let parameters = &function.parameters;
            if function.variadic || parameters.len() != arguments.len() {
                self.report.refused_edges += 1;
                continue;
            }
            for (parameter, argument) in parameters.iter().zip(arguments) {
                if let Some(argument) = argument
                    && self.immutable(*parameter)
                    && self.immutable(*argument)
                {
                    edges.push((*parameter, *argument, "resolved_local_call_argument"));
                } else {
                    self.report.refused_edges += 1;
                }
            }
        }
        let mut result_fields = Vec::new();
        for result in &self.results {
            let function = result.callee.filter(|id| self.resolvable_function(*id))
                .and_then(|id| self.functions.get(&id));
            let Some(function) = function else { continue; };
            let Some(returns) = &function.returns else { self.report.refused_edges += 1; continue; };
            if function.variadic || Some(function.parameters.len()) != result.arguments || returns.len() != result.destinations.len() {
                self.report.refused_edges += 1;
                continue;
            }
            for (source, target) in returns.iter().zip(&result.destinations) {
                let Some(target) = target.filter(|&id| self.immutable(id)) else {
                    self.report.refused_edges += 1;
                    continue;
                };
                match source {
                    ReturnRole::Binding(source) if self.immutable(*source) => {
                        edges.push((*source, target, "resolved_local_call_result"));
                    }
                    ReturnRole::Field(name) => result_fields.push((target, name.clone(), result.callee.unwrap())),
                    _ => self.report.refused_edges += 1,
                }
            }
        }
        for (id, name, callee) in result_fields {
            self.candidate(id, Candidate { name, priority: 65, reason: "resolved_local_call_field_result",
                witness: report_witness(self.options.emit_report, || format!("fixed return field slot in helper b{callee}; role only, field evaluation is unchanged")),
                from_binding: Some(callee) });
        }
        for (id, name) in std::mem::take(&mut self.reads) {
            if self.immutable(id) {
                self.candidate(id, Candidate { name, priority: 80, reason: "record_field_read",
                    witness: report_witness(self.options.emit_report, || "literal field read assigned to an immutable local; role only".into()), from_binding: None });
            } else { self.report.refused_edges += 1; }
        }
        let joins: Vec<_> = std::mem::take(&mut self.joins).into_iter().filter(|&(dest, a, b)| {
            let valid = self.immutable(a) && self.immutable(b) && self.nodes.get(&dest).is_some_and(|node|
                node.kind == "local" && node.scope.is_some() && !node.ambiguous_owner && !node.ref_capture && node.writes == 3);
            if !valid { self.report.refused_edges += 1; }
            valid
        }).collect();
        // Keep exactly four synchronous rounds and the original join/edge order.
        // Candidates are only appended or replaced by a strictly higher priority.
        // Re-emitting an unchanged source cannot change a target, even at its cap:
        // an earlier refusal already set overflow, and candidates are never removed.
        for round in 0..4 {
            let mut pending = Vec::new();
            for &(dest, a, b) in &joins {
                if INCREMENTAL && self.nodes[&a].changed_round < round
                    && self.nodes[&b].changed_round < round { continue; }
                if let (Some((name, x)), Some((other, y))) = (self.best(a), self.best(b)) {
                    if name == other {
                        pending.push((dest, Candidate { name, priority: x.min(y).min(66) - 1,
                            reason: "private_diamond_role_consensus",
                            witness: report_witness(self.options.emit_report, || format!("immutable inputs b{a} and b{b}; complete adjacent assignment diamond; role only")),
                            from_binding: None }));
                    }
                }
            }
            for &(source, target, reason) in &edges {
                if INCREMENTAL && self.nodes[&source].changed_round < round { continue; }
                for candidate in &self.nodes[&source].candidates {
                    if candidate.priority < 40 || !useful(&candidate.name) {
                        continue;
                    }
                    pending.push((
                        target,
                        Candidate {
                            name: candidate.name.clone(),
                            priority: candidate.priority.min(66) - 1,
                            reason,
                            witness: report_witness(self.options.emit_report, || "role only; binding identities remain distinct".into()),
                            from_binding: Some(source),
                        },
                    ));
                }
            }
            for (id, candidate) in pending {
                if self.candidate(id, candidate) {
                    self.nodes.get_mut(&id).unwrap().changed_round = round + 1;
                }
            }
        }
    }

    /// The results of a call the de-inliner rebuilt take the names of the
    /// locals the helper returns (`local track = loadTrack(...)` for a
    /// helper ending `return track`), else the subject its name gives
    /// (`loadTrack` -> `track`): the inlined copy held the value in that
    /// local before the call was rebuilt. Priority 40, the rename floor, so
    /// any other role evidence of the result decides first.
    fn name_rebuilt_results(&mut self) {
        let mut returned: BTreeMap<(u64, usize), Vec<Option<u64>>> = BTreeMap::new();
        for (callee, destinations, constants) in std::mem::take(&mut self.rebuilt_results) {
            if !self.resolvable_function(callee) {
                continue;
            }
            let Some(function) = self.closures.get(&callee).cloned() else { continue };
            let budget = self.options.node_budget;
            let slots = returned
                .entry((callee, destinations.len()))
                .or_insert_with(|| returned_locals(&function.lock(), destinations.len(), budget))
                .clone();
            for (slot, destination) in destinations.iter().enumerate() {
                let Some(destination) = *destination else { continue };
                let source = slots[slot];
                let name = source
                    .and_then(|id| constant_lookup_name(&function.lock(), id, &constants))
                    .or_else(|| source.and_then(|id| self.nodes.get(&id)).map(|node| base_name(node).to_string()))
                    .filter(|name| useful(name))
                    .or_else(|| {
                        let helper = &self.nodes.get(&callee)?.before;
                        (slot == 0).then(|| crate::name_locals::helper_result_noun(helper)).flatten()
                    });
                let Some(name) = name else { continue };
                self.candidate(destination, Candidate {
                    name, priority: 40, reason: "rebuilt_call_result",
                    witness: report_witness(self.options.emit_report, || format!("result of a rebuilt call of helper b{callee}; role only")),
                    from_binding: source,
                });
            }
        }
    }

    /// Final spellings, each checked against declared regions (`NameIndex`):
    /// - an unread generated local becomes `_`, as source spells a discarded
    ///   value (`local _, value = f()`), unless another `_` overlaps it;
    /// - a role proposal takes its name, or the first free counted spelling;
    /// - a counted name returns to the lowest free spelling of its base:
    ///   `part2` -> `part` once the binding that held `part` there is gone,
    ///   `p2` -> `p` after the receiver became `self`, a nested `i2` -> `j`.
    fn respell(&mut self, proposals: &BTreeMap<u64, String>, statuses: &mut BTreeMap<u64, &'static str>) {
        // Every reference must lie in the binding's own region, or printing
        // could resolve it elsewhere.
        fn renamable(node: &Node) -> bool {
            !node.ambiguous_owner
                && node.scope.is_some()
                && node.region.is_some_and(|region| {
                    node.references.first().is_none_or(|&first| first >= region.0)
                        && node.references.last().is_none_or(|&last| last <= region.1)
                })
        }
        let emit = self.options.emit_report;
        // The bases every query below spells from: only names counted from one
        // of them are ever asked about, so only those are indexed.
        let mut bases: FxHashSet<Cow<str>> = proposals.values().map(|base| Cow::Owned(proposal_base(base))).collect();
        let mut underscore_unread = !self.global_references.contains_key("_");
        let mut unread = Vec::new();
        let mut compactions = Vec::new();
        for (&id, node) in &self.nodes {
            underscore_unread &= node.before != "_" || node.reads == 0;
            if proposals.contains_key(&id) || !renamable(node) {
                continue;
            }
            if node.kind == "local" && node.reads == 0 && !node.source_protected && generated(&node.before) {
                unread.push((node.position, id));
            } else if node.stem.is_some() && node.before != "self" {
                compactions.push((node.position, id));
            }
        }
        // Unread temps become `_` unless the script reads a `_`; one whose
        // region another `_` overlaps keeps its counted name instead.
        if !underscore_unread {
            compactions.extend(unread.drain(..).filter(|(_, id)| self.nodes[id].stem.is_some()));
        }
        if proposals.is_empty() && unread.is_empty() && compactions.is_empty() {
            return;
        }
        if !unread.is_empty() {
            bases.insert(Cow::Borrowed("_"));
        }
        unread.sort_unstable();
        for (_, id) in unread.iter().chain(&compactions) {
            let node = &self.nodes[id];
            let stem = &node.before[..node.stem.map_or(0, |(stem, _)| stem)];
            if node.kind == "iteration" && stem == "i" {
                bases.extend(["j", "k"].map(Cow::Borrowed));
            }
            bases.insert(Cow::Borrowed(stem));
            if let Some(alternative) = &node.alternative {
                bases.insert(Cow::Borrowed(alternative));
            }
        }
        // Every candidate is a base, or a base and a counter (`part2`,
        // `bit32_2`, `clone_2`).
        let relevant = |name: &str| {
            let counted = name.trim_end_matches(|c: char| c.is_ascii_digit());
            bases.contains(name) || bases.contains(counted) || counted.strip_suffix('_').is_some_and(|base| bases.contains(base))
        };
        let mut index = NameIndex::new(&self.nodes, &self.globals, &self.global_references, self.options.dont_reuse_var, relevant);
        for (position, id) in unread {
            let node = &self.nodes[&id];
            if !index.free("_", node) {
                if node.stem.is_some() {
                    compactions.push((position, id));
                }
                continue;
            }
            index.remove(&node.before, node);
            index.insert(Cow::Borrowed("_"), node);
            node.local.0.lock().0 = Some("_".into());
            if emit { statuses.insert(id, "discarded_unread"); }
            self.report.renamed += 1;
        }
        // Earlier bindings take the lower counts.
        compactions.sort_unstable();
        let mut candidate = String::new();
        let mut proposed: Vec<_> = proposals.iter().map(|(id, base)| (self.nodes[id].position, *id, base)).collect();
        proposed.sort_unstable();
        for (_, id, base) in proposed {
            let node = &self.nodes[&id];
            if !renamable(node) {
                continue;
            }
            index.remove(&node.before, node);
            let base = proposal_base(base);
            let found = (1..=256).any(|counter| {
                spell_counted(&mut candidate, &base, counter);
                !crate::name_spelling::soft_reserved(&candidate) && index.free(&candidate, node)
            });
            if !found {
                index.insert(Cow::Borrowed(node.before.as_str()), node);
                continue;
            }
            index.insert(Cow::Owned(candidate.clone()), node);
            {
                let mut local = node.local.0.lock();
                local.0 = Some(candidate.clone());
                local.4.name_tier = crate::NameTier::Evidence;
            }
            if emit { statuses.insert(id, "renamed"); }
            self.report.renamed += 1;
        }
        for (_, id) in compactions {
            let node = &self.nodes[&id];
            let Some((stem, counter)) = node.stem else { continue };
            let stem = &node.before[..stem];
            // Nested loop counters read `i`, `j`, `k`, as source spells them.
            let ladder: &[&str] = if node.kind == "iteration" && stem == "i" { &["i", "j", "k"] } else { &[stem] };
            // The base's distinct spelling comes before any counter.
            let rungs = ladder.len() + usize::from(node.alternative.is_some());
            let attempts = rungs + counter.saturating_sub(2);
            for attempt in 0..attempts.min(32) {
                match (ladder.get(attempt), &node.alternative) {
                    (Some(name), _) => {
                        candidate.clear();
                        candidate.push_str(name);
                    }
                    (None, Some(alternative)) if attempt == ladder.len() => {
                        candidate.clear();
                        candidate.push_str(alternative);
                    }
                    // A `clone_3` family stays spelled with `_`.
                    _ if node.before.as_bytes()[stem.len()] == b'_' && !stem.ends_with(|c: char| c.is_ascii_digit()) => {
                        candidate.clear();
                        let _ = write!(candidate, "{stem}_{}", attempt - rungs + 2);
                    }
                    _ => spell_counted(&mut candidate, stem, attempt - rungs + 2),
                }
                if candidate == node.before {
                    break;
                }
                if index.free(&candidate, node) {
                    index.remove(&node.before, node);
                    index.insert(Cow::Owned(candidate.clone()), node);
                    node.local.0.lock().0 = Some(candidate.clone());
                    if emit { statuses.insert(id, "compacted"); }
                    self.report.renamed += 1;
                    break;
                }
            }
        }
    }

    fn solve(mut self) -> Report {
        self.report.binding_count = self.nodes.len();
        self.report.scope_count = self.scopes.len();
        if !self.report.budget_exhausted {
            for id in self.order.clone() {
                let node = &self.nodes[&id];
                if node.key_use
                    && node.writes == 1
                    && let Some(name) = &node.module_leaf
                {
                    self.candidate(
                        id,
                        Candidate {
                            name: name.clone(),
                            priority: 90,
                            reason: "static_module_key",
                            witness: report_witness(self.options.emit_report, || "static script path leaf used as a table key".into()),
                            from_binding: None,
                        },
                    );
                }
            }
            self.propagate::<true>();
            // A read of a state's current value is named after the state, once
            // the state's own name is settled (`use(anchorPoint)` ->
            // `currentAnchorPoint`).
            for (value, state) in std::mem::take(&mut self.state_reads) {
                let Some(node) = self.nodes.get(&state) else { continue; };
                let name = match self.best(state) {
                    Some((name, priority)) if (generated(&node.before) || weak(node)) && priority >= rename_floor(node) => Some(name),
                    _ if generated(&node.before) => None,
                    _ => Some(base_name(node).to_string()),
                };
                if self.immutable(value)
                    && let Some(name) = name.as_deref().and_then(crate::name_locals::state_value_name)
                {
                    self.candidate(value, Candidate {
                        name, priority: 40, reason: "state_current_value",
                        witness: report_witness(self.options.emit_report, || "single read of a named state; role only".into()),
                        from_binding: Some(state),
                    });
                }
            }
            // The table `merge(table, props)` starts from holds the defaults
            // the props override.
            for table in std::mem::take(&mut self.merge_bases) {
                if self.tables.contains(&table) && self.immutable(table) {
                    self.candidate(table, Candidate {
                        name: "defaults".into(), priority: 42, reason: "merge_defaults",
                        witness: report_witness(self.options.emit_report, || "table constructor merged with overrides; role only".into()),
                        from_binding: None,
                    });
                }
            }
            self.name_rebuilt_results();
        }
        let mut statuses = BTreeMap::new();
        let mut proposals = BTreeMap::new();
        for (&id, node) in &self.nodes {
            let generic_parameter = node.kind == "parameter"
                && matches!(
                    node.before.as_str(),
                    "value"
                        | "data"
                        | "object"
                        | "options"
                        | "callback"
                        | "flag"
                        | "number"
                        | "string"
                        | "table"
                        | "items"
                        | "list"
                );
            let module_key = node.key_use
                && node
                    .module_leaf
                    .as_ref()
                    .is_some_and(|leaf| node.before == leaf.to_lowercase());
            let status = if self.report.budget_exhausted {
                "budget_exhausted"
            } else if node.source_protected {
                "source_protected"
            } else if node.before == "self" {
                "method_receiver_protected"
            } else if node.ambiguous_owner || node.scope.is_none() {
                "unknown_owner"
            } else if node.overflow {
                "candidate_budget_exhausted"
            } else if !(generated(&node.before) || generic_parameter || module_key || weak(node)) {
                "kept_existing_role"
            } else {
                let floor = rename_floor(node);
                let best = node
                    .candidates
                    .iter()
                    .filter(|c| c.priority >= floor && (c.reason != "retained_arithmetic_snapshot" || node.writes == 1))
                    .map(|c| c.priority)
                    .max();
                let names: BTreeSet<_> = node
                    .candidates
                    .iter()
                    .filter(|c| Some(c.priority) == best && (c.reason != "retained_arithmetic_snapshot" || node.writes == 1))
                    .map(|c| &c.name)
                    .collect();
                if best.is_none() {
                    "no_stronger_evidence"
                } else if names.len() > 1 {
                    self.report.conflicts += 1;
                    "conflicting_evidence"
                } else {
                    let name = (*names.first().unwrap()).clone();
                    if name == node.before {
                        "kept_matching_role"
                    } else {
                        proposals.insert(id, name);
                        "proposed"
                    }
                }
            };
            if self.options.emit_report { statuses.insert(id, status); }
        }
        if !self.report.budget_exhausted {
            self.respell(&proposals, &mut statuses);
        }
        if self.options.emit_report {
            for id in self.order {
                let node = self.nodes.remove(&id).unwrap();
                let after = node.local.0.lock().0.clone().unwrap_or_default();
                self.report.bindings.push(BindingReport {
                    id,
                    before: node.before,
                    after,
                    name_tier: node.local.0.lock().4.name_tier,
                    kind: node.kind,
                    scope: node.scope,
                    status: statuses[&id],
                    candidates: node.candidates,
                    type_evidence: node.type_evidence,
                });
            }
        }
        self.report
    }
}

/// Where every name is declared and referenced, on the graph clock
/// (`Graph::tick`). Clocks run in preorder, so every scope spans one clock
/// interval, and a binding's region (from where it becomes visible to its
/// scope's exit) holds exactly the points it is visible at. A name is free for
/// a binding exactly when no other entity of that name, binding or global, is
/// referenced inside the binding's region (a declaration counts as a
/// reference), and no reference of the binding lies inside another same-named
/// binding's region: the new spelling neither captures a reference nor
/// shadows a binding.
///
/// A binding indexed by region has every reference inside it (any other is
/// reserved everywhere), so only bindings whose regions overlap can conflict:
/// a name with few holders is checked holder by holder, and a crowded one
/// (`p`, `v`) through sorted lists built on first use. A query costs one hash
/// lookup and O(log n) per reference of the binding.
struct NameIndex<'a> {
    file_unique: bool,
    names: FxHashMap<Cow<'a, str>, NameEntry<'a>>,
}

#[derive(Default)]
struct NameEntry<'a> {
    /// No binding may take the name anywhere: a global the output prints
    /// without a node, or a holder without a region holding all its references.
    universal: bool,
    /// The sorted reference clocks of the global of this name.
    global: &'a [u32],
    holders: Holders<'a>,
    occupancy: Option<Occupancy<'a>>,
}

/// The bindings holding one name; most names have one.
enum Holders<'a> {
    One(&'a Node),
    Many(Vec<&'a Node>),
}

impl Default for Holders<'_> {
    fn default() -> Self {
        Holders::Many(Vec::new())
    }
}

impl<'a> Holders<'a> {
    fn nodes(&self) -> &[&'a Node] {
        match self {
            Holders::One(node) => std::slice::from_ref(node),
            Holders::Many(nodes) => nodes,
        }
    }

    fn push(&mut self, node: &'a Node) {
        match self {
            Holders::One(first) => *self = Holders::Many(vec![*first, node]),
            Holders::Many(nodes) if nodes.is_empty() => *self = Holders::One(node),
            Holders::Many(nodes) => nodes.push(node),
        }
    }

    fn remove(&mut self, node: &Node) {
        match self {
            Holders::One(first) if std::ptr::eq(*first, node) => *self = Holders::Many(Vec::new()),
            Holders::One(_) => {}
            Holders::Many(nodes) => {
                if let Some(position) = nodes.iter().position(|&holder| std::ptr::eq(holder, node)) {
                    nodes.swap_remove(position);
                }
            }
        }
    }
}

/// A name with more holders than this is checked through sorted lists.
const CROWDED: usize = 16;

/// One crowded name's references and regions, sorted for binary search.
#[derive(Default)]
struct Occupancy<'a> {
    references: Vec<u32>,
    /// Sorted by start, with `reach[i]` the latest end among the first `i + 1`:
    /// some region holds `at` exactly when the last one starting at or before
    /// `at` has `reach >= at`.
    regions: Vec<(u32, u32)>,
    reach: Vec<u32>,
    /// Holders that took the name after the lists were built, checked one by one.
    joined: Vec<&'a Node>,
    /// Holders in the lists that have since left the name, discounted exactly.
    left: Vec<&'a Node>,
}

impl<'a> Occupancy<'a> {
    fn build(holders: &[&'a Node]) -> Self {
        let mut occupancy = Self::default();
        for node in holders {
            occupancy.references.extend(&node.references);
            occupancy.regions.extend(node.region);
        }
        occupancy.references.sort_unstable();
        occupancy.regions.sort_unstable();
        let mut reach = 0;
        occupancy.reach = occupancy.regions.iter().map(|&(_, end)| { reach = reach.max(end); reach }).collect();
        occupancy
    }

    /// Whether a reference of a current listed holder lies in `region`.
    fn referenced_within(&self, region: (u32, u32)) -> bool {
        let all = count_within(&self.references, region);
        // The references of holders that left are a subset of the lists.
        all > 0 && all > self.left.iter().map(|node| count_within(&node.references, region)).sum::<usize>()
    }

    /// Whether some listed region holds `at`, the regions of holders that left
    /// included.
    fn covers(&self, at: u32) -> bool {
        let starting = self.regions.partition_point(|&(start, _)| start <= at);
        starting > 0 && self.reach[starting - 1] >= at
    }
}

/// How many references in the sorted `references` lie in `[start, end]`.
fn count_within(references: &[u32], (start, end): (u32, u32)) -> usize {
    references.partition_point(|&at| at <= end) - references.partition_point(|&at| at < start)
}

/// Whether some reference in the sorted `references` lies in `[start, end]`.
fn referenced_within(references: &[u32], (start, end): (u32, u32)) -> bool {
    let first = references.partition_point(|&at| at < start);
    references.get(first).is_some_and(|&at| at <= end)
}

fn holds(region: Option<(u32, u32)>, at: u32) -> bool {
    region.is_some_and(|(start, end)| start <= at && at <= end)
}

/// The base a role proposal spells from: a builtin's spelling reads as its
/// alternative (`type` -> `kind`).
fn proposal_base(base: &str) -> String {
    match crate::name_spelling::soft_reserved(base) {
        true => crate::name_spelling::builtin_alternative(base).unwrap_or_else(|| base.to_string()),
        false => base.to_string(),
    }
}

/// Spell the `counter`-th name counted from `base` into `out`, the base
/// itself first.
fn spell_counted(out: &mut String, base: &str, counter: usize) {
    out.clear();
    if counter < 2 {
        out.push_str(base);
    } else {
        crate::name_spelling::push_suffixed(out, base, counter);
    }
}

/// Whether two bindings may share a name: neither references a point inside
/// the other's region.
fn compatible(node: &Node, other: &Node) -> bool {
    let (Some(region), Some(other_region)) = (node.region, other.region) else { return false };
    other_region.1 < region.0
        || region.1 < other_region.0
        || (!referenced_within(&other.references, region) && !referenced_within(&node.references, other_region))
}

impl<'a> NameIndex<'a> {
    /// Index the bindings and globals whose names are `relevant`: the only
    /// names queries ask about.
    fn new(
        nodes: &'a BTreeMap<u64, Node>, globals: &'a BTreeSet<String>, references: &'a FxHashMap<String, Vec<u32>>,
        file_unique: bool, relevant: impl Fn(&str) -> bool,
    ) -> Self {
        let mut index = Self { file_unique, names: FxHashMap::default() };
        for name in globals {
            index.names.entry(Cow::Borrowed(name.as_str())).or_default().universal = true;
        }
        for (name, clocks) in references {
            if relevant(name) {
                index.names.entry(Cow::Borrowed(name.as_str())).or_default().global = clocks;
            }
        }
        for node in nodes.values() {
            if relevant(&node.before) {
                index.insert(Cow::Borrowed(node.before.as_str()), node);
            }
        }
        index
    }

    fn insert(&mut self, name: Cow<'a, str>, node: &'a Node) {
        if name.is_empty() {
            return;
        }
        let enclosed = node.region.is_some_and(|region| {
            node.references.first().is_none_or(|&first| first >= region.0)
                && node.references.last().is_none_or(|&last| last <= region.1)
        });
        let entry = self.names.entry(name).or_default();
        entry.universal |= !enclosed || node.ambiguous_owner;
        entry.holders.push(node);
        if let Some(occupancy) = &mut entry.occupancy {
            // Rebuilt once enough holders joined to make one-by-one checks slow.
            if occupancy.joined.len() < 64 {
                occupancy.joined.push(node);
            } else {
                entry.occupancy = None;
            }
        }
    }

    fn remove(&mut self, name: &str, node: &'a Node) {
        let Some(entry) = self.names.get_mut(name) else { return };
        entry.holders.remove(node);
        if let Some(occupancy) = &mut entry.occupancy {
            match occupancy.joined.iter().position(|&joined| std::ptr::eq(joined, node)) {
                Some(position) => {
                    occupancy.joined.swap_remove(position);
                }
                // Rebuilt once enough holders left to make discounting slow.
                None if occupancy.left.len() < 64 => occupancy.left.push(node),
                None => entry.occupancy = None,
            }
        }
    }

    /// Whether `node` may be spelled `name`.
    fn free(&mut self, name: &str, node: &Node) -> bool {
        let Some(entry) = self.names.get_mut(name) else { return true };
        if entry.universal {
            return false;
        }
        let holders = entry.holders.nodes();
        if self.file_unique {
            return holders.is_empty() && entry.global.is_empty();
        }
        let Some(region) = node.region else { return false };
        if referenced_within(entry.global, region) {
            return false;
        }
        if holders.len() <= CROWDED {
            return holders.iter().all(|other| compatible(node, other));
        }
        let occupancy = entry.occupancy.get_or_insert_with(|| Occupancy::build(holders));
        let covered = |at: u32| {
            occupancy.covers(at)
                && (!occupancy.left.iter().any(|other| holds(other.region, at))
                    // A region of a holder that left holds `at`: ask the holders.
                    || holders.iter().any(|other| holds(other.region, at)))
        };
        !occupancy.referenced_within(region)
            && !node.references.iter().any(|&at| covered(at))
            && occupancy.joined.iter().all(|other| compatible(node, other))
    }
}

/// The local a function returns in each of its first `slots` results: the
/// same one of its own locals (never a parameter) on every `return` that
/// gives the slot a value other than `nil`. Nested functions' returns are
/// theirs; `budget` bounds the statements visited.
/// The name the value of `local` (declared at `function`'s top) takes
/// with the call's constant arguments for its parameters: a lookup by a
/// parameter (`local child = instance:FindFirstChild(childName)`) called
/// with `"Drop"` gives `drop`, as the copy's own `FindFirstChild("Drop")`
/// named it before the call was rebuilt.
fn constant_lookup_name(function: &Function, local: u64, constants: &[Option<RValue>]) -> Option<String> {
    fn substitute(value: &mut RValue, parameters: &[RcLocal], constants: &[Option<RValue>], changed: &mut bool) {
        if let RValue::Local(read) = value
            && let Some(at) = parameters.iter().position(|parameter| parameter == read)
            && let Some(Some(constant)) = constants.get(at)
        {
            *value = constant.clone();
            *changed = true;
            return;
        }
        if !matches!(value, RValue::Closure(_)) {
            value.visit_rvalues_mut(&mut |child| { substitute(child, parameters, constants, changed); true });
        }
    }
    if constants.iter().all(Option::is_none) {
        return None;
    }
    let mut value = function.body.0.iter().find_map(|statement| match statement {
        Statement::Assign(assign) if assign.prefix => match (assign.left.as_slice(), assign.right.as_slice()) {
            ([LValue::Local(declared)], [value]) if declared.stable_id() == local => Some(value.clone()),
            _ => None,
        },
        _ => None,
    })?;
    let mut changed = false;
    substitute(&mut value, &function.parameters, constants, &mut changed);
    changed.then(|| crate::name_locals::rvalue_hint(&value)).flatten()
}

fn returned_locals(function: &Function, slots: usize, budget: usize) -> Vec<Option<u64>> {
    #[derive(Clone, Copy, PartialEq)]
    enum Slot {
        Unseen,
        Local(u64),
        Mixed,
    }
    fn visit(block: &[Statement], parameters: &[RcLocal], slots: &mut [Slot], budget: &mut usize) {
        for statement in block {
            if *budget == 0 {
                slots.fill(Slot::Mixed);
                return;
            }
            *budget -= 1;
            match statement {
                Statement::Return(ret) => {
                    for (slot, value) in slots.iter_mut().zip(&ret.values) {
                        let seen = match value {
                            RValue::Literal(Literal::Nil) => continue,
                            RValue::Local(local) if !parameters.contains(local) => Slot::Local(local.stable_id()),
                            _ => Slot::Mixed,
                        };
                        *slot = match *slot {
                            Slot::Unseen => seen,
                            same if same == seen => same,
                            _ => Slot::Mixed,
                        };
                    }
                }
                Statement::If(branch) => {
                    visit(&branch.then_block.lock().0, parameters, slots, budget);
                    visit(&branch.else_block.lock().0, parameters, slots, budget);
                }
                Statement::While(node) => visit(&node.block.lock().0, parameters, slots, budget),
                Statement::Repeat(node) => visit(&node.block.lock().0, parameters, slots, budget),
                Statement::NumericFor(node) => visit(&node.block.lock().0, parameters, slots, budget),
                Statement::GenericFor(node) => visit(&node.block.lock().0, parameters, slots, budget),
                _ => {}
            }
        }
    }
    let mut found = vec![Slot::Unseen; slots];
    let mut budget = budget;
    visit(&function.body.0, &function.parameters, &mut found, &mut budget);
    found
        .into_iter()
        .map(|slot| match slot {
            Slot::Local(id) => Some(id),
            _ => None,
        })
        .collect()
}

pub fn refine_final_names(block: &Block, options: Options) -> Report {
    let mut graph = Graph::new(options);
    graph.block(block, 0, 0);
    graph.exit_scope(0);
    graph.solve()
}

