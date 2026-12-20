//! Conservative register-pressure reduction for generated source-like ASTs.
//!
//! SSA destruction deliberately gives every value a distinct `RcLocal`.  A
//! large type-dispatch function can therefore contain more source locals than
//! Luau's 255-register limit even though the original bytecode reuses those
//! registers on mutually-exclusive branches.  This pass coalesces only
//! unnamed, non-captured locals whose conservative lexical live ranges do not
//! overlap.  Loop bindings and locals crossing a loop boundary remain
//! untouched.

use rustc_hash::{FxHashMap, FxHashSet};

use crate::{Block, LocalRw, RValue, RcLocal, Statement, Traverse};

#[derive(Clone)]
struct Occurrence {
    position: usize,
    branches: Vec<(usize, bool)>,
    read: bool,
    written: bool,
    /// Written by a table constructor (`t = {...}`).
    builds_table: bool,
    /// Read only as the table a store writes into (`t.k = v`).
    stores_into: bool,
}

#[derive(Clone)]
struct LocalInfo {
    local: RcLocal,
    occurrences: Vec<Occurrence>,
    first: usize,
    last: usize,
    loop_scope: Vec<usize>,
    branch_scope: Vec<(usize, bool)>,
    blocked: bool,
}

/// A representative and every local already assigned to that storage slot.
///
/// Checking only the representative's range is unsound: two later locals can
/// each be disjoint from the first value while overlapping one another.  The
/// latter pair would then be incorrectly assigned the same source variable.
struct CoalesceGroup {
    representative: LocalInfo,
    members: Vec<LocalInfo>,
}

impl LocalInfo {
    fn new(local: RcLocal, occurrence: Occurrence, loop_scope: &[usize], blocked: bool) -> Self {
        Self {
            local,
            first: occurrence.position,
            last: occurrence.position,
            branch_scope: occurrence.branches.clone(),
            occurrences: vec![occurrence],
            loop_scope: loop_scope.to_vec(),
            blocked,
        }
    }

    fn add(&mut self, occurrence: Occurrence, loop_scope: &[usize], blocked: bool) {
        self.first = self.first.min(occurrence.position);
        self.last = self.last.max(occurrence.position);
        let common = self
            .branch_scope
            .iter()
            .zip(&occurrence.branches)
            .take_while(|(left, right)| left == right)
            .count();
        self.branch_scope.truncate(common);
        if self.loop_scope != loop_scope {
            self.blocked = true;
            let common = self
                .loop_scope
                .iter()
                .zip(loop_scope)
                .take_while(|(left, right)| left == right)
                .count();
            self.loop_scope.truncate(common);
        }
        self.blocked |= blocked;
        self.occurrences.push(occurrence);
    }
}

/// Coalesce generated locals above Luau's 200-local source limit. Captured
/// cells keep their identities for the full closure lifetime; unrelated local
/// values may still reuse storage after their last lexical occurrence.
pub fn coalesce_generated_locals(block: &mut Block, protected: &FxHashSet<RcLocal>) {
    coalesce_generated_locals_in_function(block, protected, &[], &[], Sharing::Eager);
}

/// The full occurrence collector is needed only above the source binding
/// limit. Count exactly its local identities first, without retaining local
/// owners, path vectors, capture sets or per-statement read/write sets.
struct PressureCensus {
    seen: FxHashSet<u64>,
    owned: usize,
    available: usize,
    statements: u64,
    operands: u64,
}

impl PressureCensus {
    fn local(&mut self, local: &RcLocal) -> bool {
        self.operands += 1;
        self.owned += usize::from(self.seen.insert(local.stable_id()));
        self.owned <= self.available
    }

    fn block(&mut self, block: &Block) -> bool {
        for statement in block.iter() {
            self.statements += 1;
            if !statement.visit_local_reads(&mut |local| self.local(local))
                || !statement.visit_local_writes(&mut |local| self.local(local))
            {
                return false;
            }
            // Match collect_block's frame boundary exactly: structured
            // blocks belong to this frame, closure bodies do not. Closure
            // capture operands (including indexed LHSs) were read above.
            let complete = match statement {
                Statement::If(branch) => {
                    // The two arms may deliberately share one Arc. Release
                    // its guard before acquiring the next arm's lock.
                    let then_complete = {
                        let block = branch.then_block.lock();
                        self.block(&block)
                    };
                    then_complete && {
                        let block = branch.else_block.lock();
                        self.block(&block)
                    }
                }
                Statement::While(node) => self.block(&node.block.lock()),
                Statement::Repeat(node) => self.block(&node.block.lock()),
                Statement::NumericFor(node) => self.block(&node.block.lock()),
                Statement::GenericFor(node) => self.block(&node.block.lock()),
                _ => true,
            };
            if !complete { return false; }
        }
        true
    }
}

fn pressure_within_limit(block: &Block, parameters: &[RcLocal], upvalues: &[RcLocal], limit: usize) -> bool {
    let Some(available) = limit.checked_sub(parameters.len()) else { return false; };
    let mut census = PressureCensus {
        // Preseeding excludes both incoming upvalues and parameter identities
        // from owned bindings; parameters.len still counts unused/duplicate
        // parameter slots exactly as the established pressure rule does.
        seen: parameters.iter().chain(upvalues).map(RcLocal::stable_id).collect(),
        owned: 0,
        available,
        statements: 0,
        operands: 0,
    };
    let within_limit = census.block(block);
    crate::telemetry::count("coalesce_pressure_census_statements", census.statements);
    crate::telemetry::count("coalesce_pressure_census_operands", census.operands);
    within_limit
}

#[cfg(test)]
thread_local! {
    static REFERENCE_PRESSURE_COLLECTOR: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Locals a Luau function may declare at once.
pub const LOCAL_LIMIT: usize = 200;

/// How freely locals share storage in a function over [`LOCAL_LIMIT`]. A
/// decompile starts `Deferred` and retries with the next level while the
/// finished output still declares too many ([`declared_locals_exceed_limit`])
/// or needs too many registers
/// ([`crate::register_pressure::registers_exceed_limit`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Sharing {
    /// Temporaries later passes fold into their use stay apart.
    #[default]
    Deferred,
    /// Every unnamed temporary, and source locals of one name (`do local a
    /// = ... end` repeated past the limit becomes one reassigned `a`).
    Eager,
    /// Source locals of any names too; a slot holding several names takes
    /// none of them (naming infers one), which no source spelled.
    AnyName,
}

impl Sharing {
    /// The next, freer level, if any.
    pub fn next(self) -> Option<Self> {
        match self {
            Sharing::Deferred => Some(Sharing::Eager),
            Sharing::Eager => Some(Sharing::AnyName),
            Sharing::AnyName => None,
        }
    }
}

/// Explicit frame ownership keeps unused parameters in the root pressure count
/// and excludes incoming upvalues, which do not consume local binding slots.
/// `sharing`: which locals may share storage ([`Sharing`]); short of
/// `Eager`, temporaries later passes fold into their use
/// ([`folds_into_its_use`]) stay apart, and the caller checks the finished
/// function ([`declared_locals_exceed_limit`]).
pub fn coalesce_generated_locals_in_function(
    block: &mut Block,
    protected: &FxHashSet<RcLocal>,
    parameters: &[RcLocal],
    upvalues: &[RcLocal],
    sharing: Sharing,
) {
    let _phase = crate::telemetry::Span::new("GENERATED_LOCAL_COALESCE");
    // A retry (`Eager` on) also comes when the finished output needed more
    // registers than Luau has ([`crate::register_pressure`]): the locals
    // then leave room for the widest statement's temporaries as well.
    let limit = match sharing {
        Sharing::Deferred => LOCAL_LIMIT,
        _ => LOCAL_LIMIT.min(
            crate::register_pressure::REGISTER_LIMIT
                .saturating_sub(crate::register_pressure::widest_statement(&block.0, upvalues)),
        ),
    };
    #[cfg(not(test))]
    let precheck = true;
    #[cfg(test)]
    let precheck = !REFERENCE_PRESSURE_COLLECTOR.with(std::cell::Cell::get);
    if precheck {
        if pressure_within_limit(block, parameters, upvalues, limit) {
            crate::telemetry::count("coalesce_pressure_census_accepted", 1);
            return;
        }
        crate::telemetry::count("coalesce_pressure_census_refused", 1);
    }
    let parameter_set: FxHashSet<_> = parameters.iter().cloned().collect();
    let external_set: FxHashSet<_> = upvalues.iter().cloned().collect();
    let mut position = 0;
    let mut branch_id = 0;
    let mut loop_id = 0;
    let mut captured = FxHashSet::default();
    let mut infos: FxHashMap<RcLocal, LocalInfo> = FxHashMap::default();
    collect_block(
        block,
        &mut position,
        &mut branch_id,
        &mut loop_id,
        &mut Vec::new(),
        &mut Vec::new(),
        &mut captured,
        &mut infos,
        protected,
    );
    let owned_bindings = infos.keys().filter(|local|
        !parameter_set.contains(*local) && !external_set.contains(*local)).count();
    if owned_bindings.saturating_add(parameters.len()) <= limit { return; }
    for (local, info) in &mut infos {
        info.blocked |= captured.contains(local) || parameter_set.contains(local) || external_set.contains(local);
    }

    // Count declarations along a lexical scope chain, not across the entire
    // function. Hundreds of locals in separate dispatch arms never occupy
    // registers at the same time. Coalescing those functions needlessly makes
    // unrelated computations share identities and hides inline helper shapes.
    let mut scope_sizes: FxHashMap<(Vec<usize>, Vec<(usize, bool)>), usize> = FxHashMap::default();
    for info in infos.values().filter(|info|
        !parameter_set.contains(&info.local) && !external_set.contains(&info.local)) {
        *scope_sizes
            .entry((info.loop_scope.clone(), info.branch_scope.clone()))
            .or_default() += 1;
    }
    *scope_sizes.entry((Vec::new(), Vec::new())).or_default() += parameters.len();
    if !scope_pressure_exceeds(&scope_sizes, limit) { return; }

    // Do not split branch-private identities here.  That transformation needs
    // block/region liveness and definite-assignment facts; a local may be live
    // into or out of a nested loop even when a shallow sibling walk cannot see
    // the use.  Keeping the conservative interval coalescer is preferable to
    // manufacturing fresh, uninitialised cells.  Large functions that still
    // exceed the register limit are left for the certified fallback.

    let mut values = infos.into_values().collect::<Vec<_>>();
    values.sort_by_key(|info| (info.first, info.last, info.local.stable_id()));
    let (replacements, mixed) = coalesce_values(values, sharing);
    if !replacements.is_empty() {
        crate::replace_locals::replace_locals(block, &replacements);
    }
    for local in mixed {
        local.0.lock().0 = None;
    }
}

type ScopeKey = (Vec<usize>, Vec<(usize, bool)>);

fn scope_pressure_exceeds(sizes: &FxHashMap<ScopeKey, usize>, limit: usize) -> bool {
    let mut by_loops: FxHashMap<&[usize], FxHashMap<&[(usize, bool)], usize>> = FxHashMap::default();
    for ((loops, branches), &count) in sizes {
        by_loops.entry(loops).or_default().insert(branches, count);
    }
    sizes.keys().any(|(loops, branches)| {
        let mut pressure = 0;
        for loop_depth in 0..=loops.len() {
            if let Some(scopes) = by_loops.get(&loops[..loop_depth]) {
                for branch_depth in 0..=branches.len() {
                    pressure += scopes.get(&branches[..branch_depth]).copied().unwrap_or(0);
                    if pressure > limit { return true; }
                }
            }
        }
        false
    })
}

/// Minimum eligible position over source-ordered groups. A group containing a
/// member first used directly in its declaration scope certainly interferes
/// until that member's last use: its first occurrence shares the scope prefix
/// with every later candidate. Other branch-sensitive groups still undergo the
/// unchanged all-member proof; the index only skips certified conflicts.
#[derive(Default)]
struct GroupAvailability {
    size: usize,
    len: usize,
    minimum: Vec<usize>,
}

impl GroupAvailability {
    fn push(&mut self, ready: usize) {
        if self.len == self.size {
            let size = (self.size * 2).max(1);
            let mut minimum = vec![usize::MAX; size * 2];
            for index in 0..self.len { minimum[size + index] = self.minimum[self.size + index]; }
            for node in (1..size).rev() { minimum[node] = minimum[node * 2].min(minimum[node * 2 + 1]); }
            self.minimum = minimum;
            self.size = size;
        }
        let index = self.len;
        self.len += 1;
        self.set(index, ready);
    }

    fn set(&mut self, index: usize, ready: usize) {
        let mut node = self.size + index;
        self.minimum[node] = ready;
        while node > 1 {
            node /= 2;
            self.minimum[node] = self.minimum[node * 2].min(self.minimum[node * 2 + 1]);
        }
    }

    fn first_ready(&self, start: usize, position: usize) -> Option<usize> {
        if self.len == 0 { return None; }
        self.search(1, 0, self.size, start, position)
    }

    fn search(&self, node: usize, left: usize, right: usize, start: usize, position: usize) -> Option<usize> {
        if right <= start || self.minimum[node] > position { return None; }
        if right - left == 1 { return Some(left); }
        let middle = (left + right) / 2;
        self.search(node * 2, left, middle, start, position)
            .or_else(|| self.search(node * 2 + 1, middle, right, start, position))
    }
}

#[derive(Default)]
struct ScopeGroups {
    groups: Vec<CoalesceGroup>,
    available: GroupAvailability,
}

/// Whether some function in `block` declares more locals at once than Luau
/// accepts: a scope's declarations stay live to its end, a nested scope adds
/// its own, and a closure starts from its parameters.
pub fn declared_locals_exceed_limit(block: &Block) -> bool {
    fn scope(statements: &[Statement], mut active: usize) -> bool {
        for statement in statements {
            let mut exceeded = false;
            statement.traverse_rvalues_ref(&mut |value| {
                if !exceeded && let RValue::Closure(closure) = value {
                    let function = closure.function.0.lock();
                    exceeded = scope(&function.body.0, function.parameters.len());
                }
            });
            exceeded = exceeded || match statement {
                Statement::Assign(assign) if assign.prefix => {
                    active += assign.left.len();
                    false
                }
                Statement::If(node) => scope(&node.then_block.lock().0, active) || scope(&node.else_block.lock().0, active),
                Statement::While(node) => scope(&node.block.lock().0, active),
                Statement::Repeat(node) => scope(&node.block.lock().0, active),
                Statement::NumericFor(node) => scope(&node.block.lock().0, active + 1),
                Statement::GenericFor(node) => scope(&node.block.lock().0, active + node.res_locals.len()),
                _ => false,
            };
            if exceeded || active > LOCAL_LIMIT {
                return true;
            }
        }
        false
    }
    scope(&block.0, 0)
}

/// Scopes the declarations of every function over Luau's local limit with
/// `do ... end`, the way the source did before the output flattened its `do`
/// blocks (`do local u = i; local function c() ... end; t[i] = c end`): each
/// run of statements from a declaration to the last statement using what the
/// run declares, unless the run already ends its block.
// shortcut: runs are found by rescanning from each declaration, quadratic in
// a block of long-lived declarations; only functions over the limit pay it.
pub fn scope_declarations_over_limit(block: &mut Block) {
    scope_function(block, 0);
}

fn scope_function(body: &mut Block, parameters: usize) {
    // The function's own block first; nested blocks only if that is not enough.
    if own_locals_exceed_limit(&body.0, parameters) {
        scope_runs(body, None);
        if own_locals_exceed_limit(&body.0, parameters) {
            scope_nested_runs(body);
        }
    }
    for_each_closure(body, &mut |function| {
        let parameters = function.parameters.len();
        scope_function(&mut function.body, parameters);
    });
}

/// [`declared_locals_exceed_limit`] for one function, its closures apart.
fn own_locals_exceed_limit(statements: &[Statement], mut active: usize) -> bool {
    statements.iter().any(|statement| {
        let nested = match statement {
            Statement::Assign(assign) if assign.prefix => {
                active += assign.left.len();
                false
            }
            Statement::If(node) => own_locals_exceed_limit(&node.then_block.lock().0, active)
                || own_locals_exceed_limit(&node.else_block.lock().0, active),
            Statement::While(node) => own_locals_exceed_limit(&node.block.lock().0, active),
            Statement::Repeat(node) => own_locals_exceed_limit(&node.block.lock().0, active),
            Statement::NumericFor(node) => own_locals_exceed_limit(&node.block.lock().0, active + 1),
            Statement::GenericFor(node) => own_locals_exceed_limit(&node.block.lock().0, active + node.res_locals.len()),
            _ => false,
        };
        nested || active > LOCAL_LIMIT
    })
}

/// Every closure of the function `body` belongs to, nested blocks included.
fn for_each_closure(body: &mut Block, visit: &mut impl FnMut(&mut crate::Function)) {
    for statement in &mut body.0 {
        statement.traverse_rvalues(&mut |value| {
            if let RValue::Closure(closure) = value {
                visit(&mut closure.function.lock());
            }
        });
        for_each_nested_block(statement, &mut |block| for_each_closure(block, visit));
    }
}

fn for_each_nested_block(statement: &mut Statement, visit: &mut impl FnMut(&mut Block)) {
    match statement {
        Statement::If(node) => {
            visit(&mut node.then_block.lock());
            visit(&mut node.else_block.lock());
        }
        Statement::While(node) => visit(&mut node.block.lock()),
        Statement::Repeat(node) => visit(&mut node.block.lock()),
        Statement::NumericFor(node) => visit(&mut node.block.lock()),
        Statement::GenericFor(node) => visit(&mut node.block.lock()),
        _ => {}
    }
}

/// Every local `statement` reads or writes, its nested blocks included (a
/// closure reads what it captures).
fn for_each_reference(statement: &Statement, visit: &mut impl FnMut(&RcLocal)) {
    statement.visit_local_reads(&mut |local| { visit(local); true });
    statement.visit_local_writes(&mut |local| { visit(local); true });
    let mut block = |block: &Block| block.0.iter().for_each(|statement| for_each_reference(statement, visit));
    match statement {
        Statement::If(node) => {
            block(&node.then_block.lock());
            block(&node.else_block.lock());
        }
        Statement::While(node) => block(&node.block.lock()),
        Statement::Repeat(node) => block(&node.block.lock()),
        Statement::NumericFor(node) => block(&node.block.lock()),
        Statement::GenericFor(node) => block(&node.block.lock()),
        _ => {}
    }
}

/// [`scope_runs`] in every block nested in `block`, closures apart.
fn scope_nested_runs(block: &mut Block) {
    for statement in &mut block.0 {
        if let Statement::Repeat(node) = statement {
            let mut body = node.block.lock();
            scope_runs(&mut body, Some(&node.condition));
            scope_nested_runs(&mut body);
        } else {
            for_each_nested_block(statement, &mut |block| {
                scope_runs(block, None);
                scope_nested_runs(block);
            });
        }
    }
}

/// Wraps the runs of `block` in scopes. `trailing` reads after the block's
/// last statement (a `repeat` condition).
fn scope_runs(block: &mut Block, trailing: Option<&RValue>) {
    let count = block.0.len();
    let mut last_use = FxHashMap::<RcLocal, usize>::default();
    for (index, statement) in block.0.iter().enumerate() {
        for_each_reference(statement, &mut |local| { last_use.insert(local.clone(), index); });
    }
    if let Some(condition) = trailing {
        condition.visit_local_reads(&mut |local| { last_use.insert(local.clone(), count); true });
    }
    let declared_until = |statement: &Statement| match statement {
        Statement::Assign(assign) if assign.prefix => assign.left.iter()
            .filter_map(|left| left.as_local())
            .filter_map(|local| last_use.get(local).copied())
            .max(),
        _ => None,
    };
    let mut runs = Vec::new();
    let mut index = 0;
    while index < count {
        let Some(mut end) = declared_until(&block.0[index]) else {
            index += 1;
            continue;
        };
        let start = index;
        let mut next = start;
        while next < end {
            next += 1;
            end = end.max(declared_until(&block.0[next]).unwrap_or(next));
        }
        if end + 1 < count && !block.0[start..=end].iter().any(jumps) {
            runs.push(start..end + 1);
            index = end + 1;
        } else {
            // A run reaching the block's end (`local M = {}` returned last)
            // can still hold runs of its own.
            index += 1;
        }
    }
    if !runs.is_empty() {
        let mut runs = runs.into_iter().peekable();
        let mut scoped = Vec::with_capacity(count);
        let mut body = Vec::new();
        for (index, statement) in std::mem::take(&mut block.0).into_iter().enumerate() {
            let Some(run) = runs.peek().filter(|run| run.contains(&index)) else {
                scoped.push(statement);
                continue;
            };
            body.push(statement);
            if index + 1 == run.end {
                runs.next();
                let scope = crate::If::new(crate::Literal::Boolean(true).into(), Block(std::mem::take(&mut body)), Block::default());
                scoped.push(scope.into());
            }
        }
        block.0 = scoped;
    }
}

/// Whether control can leave `statement` for a label: a scope would hide it.
fn jumps(statement: &Statement) -> bool {
    matches!(statement, Statement::Goto(_) | Statement::Label(_))
        || match statement {
            Statement::If(node) => node.then_block.lock().0.iter().any(jumps) || node.else_block.lock().0.iter().any(jumps),
            Statement::While(node) => node.block.lock().0.iter().any(jumps),
            Statement::Repeat(node) => node.block.lock().0.iter().any(jumps),
            Statement::NumericFor(node) => node.block.lock().0.iter().any(jumps),
            Statement::GenericFor(node) => node.block.lock().0.iter().any(jumps),
            _ => false,
        }
}

/// A temporary later passes fold into its one use, which a storage slot
/// shared with other temporaries would forbid, leaving one local reassigned
/// throughout (`Players = game:GetService("ReplicatedStorage")`): a value
/// the very next statement reads (`t = game:GetService("X"); services.X =
/// t`), or a table built by stores into it and then read once (`t = {...};
/// t.X = x; ...; Services = t`).
fn folds_into_its_use(info: &LocalInfo) -> bool {
    match info.occurrences.as_slice() {
        [definition, use_] if use_.position == definition.position + 1 => {
            definition.written && !definition.read && use_.read && !use_.written
                && use_.branches == definition.branches
        }
        [definition, stores @ .., use_] => {
            definition.builds_table && !definition.read
                && stores.iter().all(|store| store.stores_into && store.branches == definition.branches)
                && use_.read && !use_.written && use_.branches == definition.branches
        }
        _ => false,
    }
}

/// The replacements, and the slots that took locals of other names.
fn coalesce_values(values: Vec<LocalInfo>, sharing: Sharing) -> (FxHashMap<RcLocal, RcLocal>, Vec<RcLocal>) {
    let mut scopes: FxHashMap<(ScopeKey, Option<String>), ScopeGroups> = FxHashMap::default();
    let mut replacements = FxHashMap::default();
    let mut mixed = Vec::new();
    for info in values {
        if info.blocked || (sharing < Sharing::Eager && folds_into_its_use(&info)) { continue; }
        // Storage is shared only between locals of one spelling: unnamed
        // temporaries, or, when eager, source locals of the same name (`do
        // local a = ... end` repeated past the limit, flattened into one
        // scope, becomes one reassigned `a`); at `AnyName`, any.
        let Some(spelling) = storage_spelling(&info.local, sharing) else { continue; };
        let spelling = if sharing == Sharing::AnyName { None } else { spelling };
        let ready = if info.occurrences.iter().any(|occurrence|
            occurrence.position == info.first && occurrence.branches == info.branch_scope)
        { info.last + 1 } else { 0 };
        let scope = scopes.entry(((info.loop_scope.clone(), info.branch_scope.clone()), spelling)).or_default();
        let mut start = 0;
        let mut selected = None;
        while let Some(index) = scope.available.first_ready(start, info.first) {
            let group = &mut scope.groups[index];
            // First positions are monotone. Expired intervals cannot interfere
            // with this or any later candidate, even on conditional branches.
            group.members.retain(|member| member.last >= info.first);
            if can_join_group(group, &info) { selected = Some(index); break; }
            start = index + 1;
        }
        if let Some(index) = selected {
            let group = &mut scope.groups[index];
            if sharing == Sharing::AnyName
                && storage_spelling(&info.local, sharing) != storage_spelling(&group.representative.local, sharing)
                && !mixed.contains(&group.representative.local)
            {
                mixed.push(group.representative.local.clone());
            }
            replacements.insert(info.local.clone(), group.representative.local.clone());
            group.members.push(info);
            scope.available.set(index, ready.max(scope.available.minimum[scope.available.size + index]));
        } else {
            scope.groups.push(CoalesceGroup { representative: info.clone(), members: vec![info] });
            scope.available.push(ready);
        }
    }
    (replacements, mixed)
}

fn can_join_group(group: &CoalesceGroup, info: &LocalInfo) -> bool {
    !group.representative.blocked
        && group.representative.loop_scope == info.loop_scope
        // Separate lexical arms already reuse VM registers when compiled.
        // Merging their source locals forces the declaration into their common
        // parent, *increasing* live register pressure and preventing de-inline
        // matching. Only reuse storage within the same declaration scope.
        && group.representative.branch_scope == info.branch_scope
        && group
            .members
            .iter()
            .all(|member| !ranges_interfere(member, info))
}

/// Capture records are reads at closure construction, but their cells can
/// remain live after the last shallow read. Protect Copy and Ref captures and
/// include closures in indexed assignment targets; never descend into a child
/// function's body as though that body executed in this lexical scope.
fn collect_statement_captures(statement: &Statement, captured: &mut FxHashSet<RcLocal>) {
    statement.traverse_rvalues_ref(&mut |value| {
        if let RValue::Closure(closure) = value {
            captured.extend(closure.upvalues.iter().map(|upvalue| match upvalue {
                crate::Upvalue::Copy(local) | crate::Upvalue::Ref(local) => local.clone(),
            }));
        }
    });
}

fn is_unnamed(local: &RcLocal) -> bool {
    !local.preserve_binding() && local.0.0.lock().0.is_none()
}

/// The spelling a local brings to a shared storage slot: `Some(None)` for an
/// unnamed temporary, `Some(Some(name))` from `Eager` on for a source local
/// whose debug intervals all name it the same, `None` when it keeps its own.
fn storage_spelling(local: &RcLocal, sharing: Sharing) -> Option<Option<String>> {
    if is_unnamed(local) {
        return Some(None);
    }
    if sharing < Sharing::Eager {
        return None;
    }
    let inner = local.0.lock();
    if inner.4.conditional_result || inner.4.parameter
        || !inner.2.iter().all(|binding| matches!(binding.origin, crate::BindingOrigin::DebugLocal { .. }))
    {
        return None;
    }
    let name = inner.source_name()?;
    inner.0.as_deref().is_none_or(|own| own == name).then(|| Some(name.to_owned()))
}

fn paths_are_exclusive(left: &[(usize, bool)], right: &[(usize, bool)]) -> bool {
    left.iter().any(|(id, branch)| {
        right
            .iter()
            .any(|(other_id, other_branch)| id == other_id && branch != other_branch)
    })
}

fn ranges_interfere(left: &LocalInfo, right: &LocalInfo) -> bool {
    if left.last < right.first || right.last < left.first {
        return false;
    }
    // If every pair of occurrences is on opposite arms of at least one
    // conditional, the values can never be live at the same time.
    left.occurrences.iter().any(|left_occurrence| {
        right.occurrences.iter().any(|right_occurrence| {
            !paths_are_exclusive(&left_occurrence.branches, &right_occurrence.branches)
                && !(left_occurrence.position < right_occurrence.position
                    && left.last < right_occurrence.position)
                && !(right_occurrence.position < left_occurrence.position
                    && right.last < left_occurrence.position)
        })
    })
}

/// `local = {...}`.
fn builds_table(statement: &Statement, local: &RcLocal) -> bool {
    matches!(statement, Statement::Assign(assign)
        if matches!(assign.left.as_slice(), [crate::LValue::Local(written)] if written == local)
            && matches!(assign.right.as_slice(), [RValue::Table(_)]))
}

/// `local.k = v` / `local[k] = v` reading `local` nowhere else.
fn stores_into(statement: &Statement, local: &RcLocal) -> bool {
    let Statement::Assign(assign) = statement else { return false };
    let mut base = false;
    for left in &assign.left {
        match left {
            crate::LValue::Index(index) => {
                if index.right.any_local_read(&mut |read| read == local) {
                    return false;
                }
                match index.left.as_ref() {
                    RValue::Local(read) if read == local => base = true,
                    other if other.any_local_read(&mut |read| read == local) => return false,
                    _ => {}
                }
            }
            crate::LValue::Local(written) if written == local => return false,
            _ => {}
        }
    }
    base && !assign.right.iter().any(|value| value.any_local_read(&mut |read| read == local))
}

fn record_statement(
    statement: &Statement,
    position: usize,
    branches: &[(usize, bool)],
    loop_scope: &[usize],
    blocked: bool,
    infos: &mut FxHashMap<RcLocal, LocalInfo>,
    protected: &FxHashSet<RcLocal>,
) {
    let reads = statement
        .values_read()
        .into_iter()
        .cloned()
        .collect::<FxHashSet<_>>();
    let writes = statement
        .values_written()
        .into_iter()
        .cloned()
        .collect::<FxHashSet<_>>();
    for local in reads.union(&writes) {
        let occurrence = Occurrence {
            position,
            branches: branches.to_vec(),
            read: reads.contains(local),
            written: writes.contains(local),
            builds_table: builds_table(statement, local),
            stores_into: stores_into(statement, local),
        };
        let local_blocked = blocked
            || protected.contains(local)
            || (occurrence.read && occurrence.written && !loop_scope.is_empty());
        if let Some(info) = infos.get_mut(local) {
            info.add(occurrence, loop_scope, local_blocked);
        } else {
            infos.insert(
                local.clone(),
                LocalInfo::new(local.clone(), occurrence, loop_scope, local_blocked),
            );
        }
    }
}

fn collect_block(
    block: &mut Block,
    position: &mut usize,
    branch_id: &mut usize,
    loop_id: &mut usize,
    branches: &mut Vec<(usize, bool)>,
    loop_scope: &mut Vec<usize>,
    captured: &mut FxHashSet<RcLocal>,
    infos: &mut FxHashMap<RcLocal, LocalInfo>,
    protected: &FxHashSet<RcLocal>,
) {
    for statement in block.iter_mut() {
        let current_position = *position;
        *position += 1;
        collect_statement_captures(statement, captured);
        record_statement(
            statement,
            current_position,
            branches,
            loop_scope,
            false,
            infos,
            protected,
        );
        match statement {
            Statement::If(if_statement) => {
                let id = *branch_id;
                *branch_id += 1;
                branches.push((id, true));
                collect_block(
                    &mut if_statement.then_block.lock(),
                    position,
                    branch_id,
                    loop_id,
                    branches,
                    loop_scope,
                    captured,
                    infos,
                    protected,
                );
                branches.pop();
                branches.push((id, false));
                collect_block(
                    &mut if_statement.else_block.lock(),
                    position,
                    branch_id,
                    loop_id,
                    branches,
                    loop_scope,
                    captured,
                    infos,
                    protected,
                );
                branches.pop();
            }
            Statement::While(while_statement) => {
                let id = *loop_id;
                *loop_id += 1;
                loop_scope.push(id);
                collect_block(
                    &mut while_statement.block.lock(),
                    position,
                    branch_id,
                    loop_id,
                    branches,
                    loop_scope,
                    captured,
                    infos,
                    protected,
                );
                loop_scope.pop();
            }
            Statement::Repeat(repeat_statement) => {
                let id = *loop_id;
                *loop_id += 1;
                loop_scope.push(id);
                collect_block(
                    &mut repeat_statement.block.lock(),
                    position,
                    branch_id,
                    loop_id,
                    branches,
                    loop_scope,
                    captured,
                    infos,
                    protected,
                );
                loop_scope.pop();
            }
            Statement::NumericFor(for_loop) => {
                let id = *loop_id;
                *loop_id += 1;
                mark_blocked(&for_loop.counter, infos);
                loop_scope.push(id);
                collect_block(
                    &mut for_loop.block.lock(),
                    position,
                    branch_id,
                    loop_id,
                    branches,
                    loop_scope,
                    captured,
                    infos,
                    protected,
                );
                loop_scope.pop();
            }
            Statement::GenericFor(for_loop) => {
                let id = *loop_id;
                *loop_id += 1;
                for result in &for_loop.res_locals {
                    mark_blocked(result, infos);
                }
                loop_scope.push(id);
                collect_block(
                    &mut for_loop.block.lock(),
                    position,
                    branch_id,
                    loop_id,
                    branches,
                    loop_scope,
                    captured,
                    infos,
                    protected,
                );
                loop_scope.pop();
            }
            _ => {}
        }
    }
}

fn mark_blocked(local: &RcLocal, infos: &mut FxHashMap<RcLocal, LocalInfo>) {
    if let Some(info) = infos.get_mut(local) {
        info.blocked = true;
    }
}

