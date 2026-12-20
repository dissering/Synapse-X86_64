//! Semantics-preserving fallback for CFGs whose source-shaped region proof
//! cannot be established.
//!
//! The normal structurer emits source-level conditionals and loops only after
//! proving region ownership and every exit transfer. Irreducible graphs and
//! unproven VM protocols cannot pass that boundary by guessing a jump target.
//!
//! This module is a fail-closed fallback: it translates the *original,
//! post-SSA* CFG into a local state machine.  Every CFG edge becomes an explicit
//! state transition, so no edge is discarded and no source-level goto/label is
//! needed.  Generic-for VM markers are deliberately rejected here until the
//! CFG preserves VM prep-kind and edge-sensitive write metadata.  Treating
//! `FORGPREP` as an identity assignment is not equivalent for tables, `__iter`,
//! `__call`, or unsupported values, and treating `FORGLOOP` as a plain call can
//! get hidden-control exhaustion semantics wrong.  Returning `None` keeps this
//! fallback fail-closed instead of emitting plausible but incorrect Luau.

use ast::{
    Assign, Binary, BinaryOperation, Block, Continue, Global, If, LValue, Literal, Local, LocalRw,
    RValue, RcLocal, Statement, Traverse, Upvalue, While,
};
use cfg::{block::BlockEdge, function::Function};
use itertools::Either;
use petgraph::{stable_graph::NodeIndex, visit::EdgeRef};
use rustc_hash::{FxHashMap, FxHashSet};

/// Purpose of a local synthesized by the certified CFG fallback.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SyntheticRole {
    ProgramCounter,
    DispatchSignal,
    DispatchExit,
}

#[derive(Clone, Debug)]
pub struct SyntheticLocal {
    pub local: RcLocal,
    pub role: SyntheticRole,
}

/// A fallback block together with identity-based metadata for every synthetic
/// control local it introduced.  Policies can inspect this without relying on
/// generated names such as `controlFlowState`.
#[derive(Debug)]
pub struct CertifiedFallback {
    pub block: Block,
    pub synthetic_locals: Vec<SyntheticLocal>,
}

/// Lower a post-SSA CFG to a valid Luau state machine.
///
/// `None` means that the CFG contains a construct for which this conservative
/// fallback does not yet have a proven lowering.  Callers must retain their
/// existing fail-closed behaviour in that case; this function never emits a
/// partial program.
pub fn lift(function: Function) -> Option<Block> {
    let locals_to_ignore = function
        .parameters
        .iter()
        .cloned()
        .collect::<FxHashSet<_>>();
    lift_with_ignored_locals(function, &locals_to_ignore)
}

/// Build a fallback state machine while preserving the lexical scope of
/// locals that are live across dispatcher iterations.
///
/// A `continue` in the generated dispatcher starts a new iteration of the
/// enclosing `while`.  Lua locals declared inside that loop are consequently
/// re-created (and reset to `nil`) on every transition.  Any value that flows
/// from one CFG state to another must therefore be declared outside the loop.
/// The normal local-declaration pass does not know that our synthetic loop is a
/// dispatcher, so we seed declarations here for exactly those values.  The
/// caller supplies parameters and upvalues in `locals_to_ignore`; declaring one
/// of those would shadow the function's actual inputs and change semantics.
pub fn lift_with_ignored_locals(
    function: Function,
    locals_to_ignore: &FxHashSet<RcLocal>,
) -> Option<Block> {
    lift_certified_with_ignored_locals(function, locals_to_ignore).map(|result| result.block)
}

pub fn lift_certified_with_ignored_locals(
    function: Function,
    locals_to_ignore: &FxHashSet<RcLocal>,
) -> Option<CertifiedFallback> {
    let entry = *function.entry().as_ref()?;
    let nodes = reachable_nodes(&function, entry);
    if nodes.is_empty() {
        return None;
    }

    // The dispatcher only has a proven lowering for the flat, post-SSA CFG
    // statements above.  A prestructured statement with an embedded block is
    // opaque to the CFG edge/liveness analysis below: `If::values_read` and
    // `Traverse` intentionally expose only the condition, while the nested
    // body can contain writes or reference captures.  Lowering such a block
    // as an ordinary state statement can therefore reset a captured local on
    // the next dispatcher iteration.  Reject it until nested-block effects
    // have a dedicated scope-aware analysis.
    if nodes.iter().any(|&node| {
        function.block(node).is_some_and(|block| {
            block.iter().any(statement_has_embedded_block)
        })
    }) {
        return None;
    }

    // Break/continue statements are source-level control transfers whose
    // target is an enclosing loop.  The synthetic dispatcher introduces a
    // different loop, so copying one of these statements into a state would
    // break or continue the dispatcher itself instead of the original loop.
    // Post-SSA CFG input normally represents these transfers as edges; reject
    // any pre-existing marker rather than guessing its ownership.
    if nodes.iter().any(|&node| {
        function.block(node).is_some_and(|block| {
            block.iter().any(|statement| {
                matches!(statement, Statement::Break(_) | Statement::Continue(_))
            })
        })
    }) {
        return None;
    }

    // A GenericForInit/GenericForNext pair is still a low-level VM protocol,
    // not a source-level iterator expression.  The current Function IR does
    // not retain the FORGPREP variant/AUX metadata needed to distinguish the
    // table fast path, `__iter`, `__call`, and callable-generator paths, nor
    // the path-specific result writes on exhaustion.  Refuse every reachable
    // marker until that provenance is available; callers then produce the
    // explicit unsupported-structuring sentinel rather than wrong source.
    if nodes.iter().any(|&node| {
        function
            .block(node)
            .is_some_and(crate::region::block_contains_unlowered_control)
            || function.edges(node).any(|edge| {
                edge.weight()
                    .arguments
                    .iter()
                    .any(|(_, value)| crate::region::rvalue_contains_unlowered_control(value))
            })
    }) {
        return None;
    }

    let states: FxHashMap<NodeIndex, usize> = nodes
        .iter()
        .enumerate()
        .map(|(state, &node)| (node, state))
        .collect();
    let state_local = fresh_synthetic_local(&function, "controlFlowState");

    let mut plans = Vec::with_capacity(nodes.len());
    let mut state_facts = Vec::with_capacity(nodes.len());
    let mut state_successors = Vec::with_capacity(nodes.len());
    for &node in &nodes {
        let statements = function.block(node)?.clone().0;
        let edges = function
            .edges(node)
            .map(|edge| (edge.target(), edge.weight().clone()))
            .collect::<Vec<_>>();
        state_successors.push(edges.iter().map(|(target, _)| *target).collect());
        state_facts.push(analyze_state(&statements, &edges));

        let body = lower_block(statements, &edges, &states, &state_local)?;
        plans.push(body);
    }

    // Build the dispatch ladder backwards so every branch has a structurally
    // valid else block.  Each state body ends in `continue`, `break`, or
    // `return`; the fallback never relies on accidental fall-through.
    let mut dispatch = Block(vec![Statement::Break(ast::Break {}).into()]);
    for (state, body) in plans.into_iter().enumerate().rev() {
        let condition = Binary::new(
            state_local.clone().into(),
            Literal::Number(state as f64).into(),
            BinaryOperation::Equal,
        )
        .into();
        dispatch = Block(vec![If::new(condition, body, dispatch).into()]);
    }

    let entry_state = *states.get(&entry)?;
    let mut root = Block::default();

    // Seed declarations before the synthetic `while`.  Keep ordering stable so
    // generated output remains deterministic regardless of hash iteration
    // order.  Locals that are initialized before every read remain scoped by
    // `LocalDeclarer`, preserving the readable output of the normal pipeline.
    let persistent_locals =
        persistent_locals(&state_facts, &state_successors, &states, locals_to_ignore);
    // A local captured by reference can represent a fresh per-iteration Lua
    // cell.  Hoisting that binding outside the synthetic dispatcher would make
    // closures from different iterations share one cell, changing observable
    // behaviour.  We do not have enough lexical-scope information in a flat
    // post-SSA CFG to split such cells soundly, so reject this one shape rather
    // than emit code with a plausible but incorrect capture lifetime.  By-value
    // captures are snapshots and remain safe to hoist; parameters/upvalues are
    // excluded from `persistent_locals` by the caller.
    if contains_ref_capture(
        &function,
        &nodes,
        &state_facts,
        &state_successors,
        &states,
        &persistent_locals,
        locals_to_ignore,
    ) {
        return None;
    }
    if !persistent_locals.is_empty() {
        let mut declaration = Assign::new(
            persistent_locals.into_iter().map(LValue::Local).collect(),
            Vec::new(),
        );
        declaration.prefix = true;
        root.push(declaration.into());
    }
    root.push(
        Assign::new(vec![LValue::Local(state_local.clone())], vec![
            Literal::Number(entry_state as f64).into(),
        ])
        .into(),
    );
    root.push(While::new(Literal::Boolean(true).into(), dispatch).into());
    Some(CertifiedFallback {
        block: root,
        synthetic_locals: vec![SyntheticLocal {
            local: state_local,
            role: SyntheticRole::ProgramCounter,
        }],
    })
}

fn statement_has_embedded_block(statement: &Statement) -> bool {
    match statement {
        // An empty If is the CFG conditional terminator and is safe: its real
        // branches are represented by BlockEdges.  A non-empty branch is an
        // already-structured subgraph whose effects are not visible to the
        // fallback's flat-state analysis.
        Statement::If(if_statement) => {
            !if_statement.then_block.lock().is_empty()
                || !if_statement.else_block.lock().is_empty()
        }
        // These statements always own an embedded body.  They are not emitted
        // by the post-SSA CFG fallback input and must not be treated as opaque
        // state statements until their nested effects are analyzed.
        Statement::While(_)
        | Statement::Repeat(_)
        | Statement::NumericFor(_)
        | Statement::GenericFor(_) => true,
        _ => false,
    }
}

fn fresh_synthetic_local(function: &Function, base: &str) -> RcLocal {
    let mut used_names = FxHashSet::default();
    let mut seen_closures = FxHashSet::default();
    let mut incomplete_closure = false;

    for local in &function.parameters {
        remember_local_name(local, &mut used_names);
    }
    for (node, block) in function.blocks() {
        remember_names_in_block(
            block,
            &mut used_names,
            &mut seen_closures,
            &mut incomplete_closure,
        );
        for edge in function.edges(node) {
            for (destination, value) in &edge.weight().arguments {
                remember_local_name(destination, &mut used_names);
                remember_globals_in_rvalue(
                    value,
                    &mut used_names,
                    &mut seen_closures,
                    &mut incomplete_closure,
                );
            }
        }
    }

    if incomplete_closure {
        // A child function may still be decompiled on another worker.  Its
        // eventual body can introduce a global whose name is unavailable now;
        // leave the synthetic binding unnamed so the pre-naming AST remains
        // independent of that scheduling race.  The normal naming pass will
        // assign a readable collision-free name once all child bodies exist.
        return RcLocal::default();
    }

    let mut candidate = base.to_string();
    let mut suffix = 0usize;
    while used_names.contains(&candidate) {
        suffix += 1;
        candidate = format!("{base}_{suffix}");
    }
    RcLocal::new(Local::new(Some(candidate)))
}

fn remember_names_in_block(
    block: &Block,
    used_names: &mut FxHashSet<String>,
    seen_closures: &mut FxHashSet<usize>,
    incomplete_closure: &mut bool,
) {
    for statement in block.iter() {
        for local in statement.values() {
            remember_local_name(local, used_names);
        }
        if let Statement::Close(close) = statement {
            // `Close` intentionally has an empty LocalRw summary because it
            // only closes cells, but its locals still occupy source names.
            for local in &close.locals {
                remember_local_name(local, used_names);
            }
        }
        let mut statement_copy = statement.clone();
        let _: Option<()> = statement_copy.traverse_values(&mut |_, value| -> Option<()> {
            match value {
                Either::Left(LValue::Global(global))
                | Either::Right(RValue::Global(global)) => {
                    remember_global_name(global, used_names)
                }
                Either::Right(RValue::Closure(closure)) => {
                    remember_closure_names(
                        closure,
                        used_names,
                        seen_closures,
                        incomplete_closure,
                    )
                }
                _ => {}
            }
            None
        });
        match statement {
            Statement::If(node) => {
                remember_names_in_block(
                    &node.then_block.lock(),
                    used_names,
                    seen_closures,
                    incomplete_closure,
                );
                remember_names_in_block(
                    &node.else_block.lock(),
                    used_names,
                    seen_closures,
                    incomplete_closure,
                );
            }
            Statement::While(node) => {
                remember_names_in_block(
                    &node.block.lock(),
                    used_names,
                    seen_closures,
                    incomplete_closure,
                )
            }
            Statement::Repeat(node) => {
                remember_names_in_block(
                    &node.block.lock(),
                    used_names,
                    seen_closures,
                    incomplete_closure,
                )
            }
            Statement::NumericFor(node) => {
                remember_local_name(&node.counter, used_names);
                remember_names_in_block(
                    &node.block.lock(),
                    used_names,
                    seen_closures,
                    incomplete_closure,
                );
            }
            Statement::GenericFor(node) => {
                for local in &node.res_locals {
                    remember_local_name(local, used_names);
                }
                remember_names_in_block(
                    &node.block.lock(),
                    used_names,
                    seen_closures,
                    incomplete_closure,
                );
            }
            _ => {}
        }
    }
}

fn remember_closure_names(
    closure: &ast::Closure,
    used_names: &mut FxHashSet<String>,
    seen_closures: &mut FxHashSet<usize>,
    incomplete_closure: &mut bool,
) {
    let identity = closure.function.0.as_ptr() as usize;
    if !seen_closures.insert(identity) {
        return;
    }
    let (parameters, body) = {
        let function = closure.function.lock();
        (function.parameters.clone(), function.body.clone())
    };
    for parameter in &parameters {
        remember_local_name(parameter, used_names);
    }
    if body.is_empty() {
        *incomplete_closure = true;
    } else {
        remember_names_in_block(&body, used_names, seen_closures, incomplete_closure);
    }
}

fn remember_local_name(local: &RcLocal, used_names: &mut FxHashSet<String>) {
    if let Some(name) = local.0.0.lock().0.clone() {
        used_names.insert(name);
    }
}

fn remember_global_name(global: &Global, used_names: &mut FxHashSet<String>) {
    if let Ok(name) = std::str::from_utf8(&global.0) {
        used_names.insert(name.to_string());
    }
}

fn remember_globals_in_rvalue(
    value: &RValue,
    used_names: &mut FxHashSet<String>,
    seen_closures: &mut FxHashSet<usize>,
    incomplete_closure: &mut bool,
) {
    if let RValue::Local(local) = value {
        remember_local_name(local, used_names);
    }
    if let RValue::Global(global) = value {
        remember_global_name(global, used_names);
    }
    if let RValue::Closure(closure) = value {
        remember_closure_names(closure, used_names, seen_closures, incomplete_closure);
    }
    value.traverse_rvalues_ref(&mut |nested| {
        match nested {
            RValue::Local(local) => remember_local_name(local, used_names),
            RValue::Global(global) => remember_global_name(global, used_names),
            RValue::Closure(closure) => {
                remember_closure_names(closure, used_names, seen_closures, incomplete_closure)
            }
            _ => {}
        }
    });
}

fn remember_ref_captures_in_rvalue(value: &RValue, captured_ref: &mut FxHashSet<RcLocal>) {
    // `traverse_rvalues` visits nested expressions but deliberately does not
    // call the visitor for the root value, so inspect the root explicitly.
    if let RValue::Closure(closure) = value {
        for upvalue in &closure.upvalues {
            if let Upvalue::Ref(local) = upvalue {
                captured_ref.insert(local.clone());
            }
        }
    }
    let mut remember = |value: &RValue| {
        if let RValue::Closure(closure) = value {
            for upvalue in &closure.upvalues {
                if let Upvalue::Ref(local) = upvalue {
                    captured_ref.insert(local.clone());
                }
            }
        }
    };
    value.traverse_rvalues_ref(&mut remember);
}

fn contains_ref_capture(
    function: &Function,
    nodes: &[NodeIndex],
    facts: &[StateFacts],
    successors: &[Vec<NodeIndex>],
    states: &FxHashMap<NodeIndex, usize>,
    persistent_locals: &[RcLocal],
    locals_to_ignore: &FxHashSet<RcLocal>,
) -> bool {
    if facts.iter().all(|state| state.captured_ref.iter()
        .all(|local| locals_to_ignore.contains(local))) {
        return false;
    }
    // Build the set of local values carried by each outgoing edge.  The
    // destination (`param`) is a write that does not appear in a source
    // statement, while RHS reads can be hidden by a same-state definition in
    // `StateFacts`; both must participate in the ambiguity check below.
    let edge_values = nodes
        .iter()
        .map(|&node| {
            function
                .edges(node)
                .flat_map(|edge| {
                    edge.weight().arguments.iter().flat_map(|(param, value)| {
                        std::iter::once(param).chain(value.values_read().into_iter())
                    })
                })
                .cloned()
                .collect::<FxHashSet<_>>()
        })
        .collect::<Vec<_>>();

    let persistent = persistent_locals.iter().collect::<FxHashSet<_>>();
    let cyclic = std::cell::OnceCell::new();
    let local_states = std::cell::OnceCell::new();
    for (capture_state, state) in facts.iter().enumerate() {
        for local in &state.captured_ref {
            // Parameters and already-linked upvalues have function scope, so
            // their cells are not recreated by the synthetic dispatcher.
            if locals_to_ignore.contains(local) {
                continue;
            }
            // Hoisting a reference capture is only safe when its cell is known
            // to live across all dispatcher iterations.  `persistent_locals`
            // is intentionally conservative, but it can miss a capture that
            // is followed solely by a write (the write kills normal liveness).
            // Such a shape is still ambiguous after CLOSEUPVALS was discarded,
            // so fail closed regardless of whether liveness selected it.
            if persistent.contains(local)
                || cyclic.get_or_init(|| cyclic_states(successors, states))[capture_state]
                || edge_values
                    .get(capture_state)
                    .is_some_and(|values| values.contains(local))
                || local_states.get_or_init(|| {
                    let mut index = FxHashMap::default();
                    for (state, facts) in facts.iter().enumerate() {
                        for local in facts.captured_ref.iter().chain(&facts.use_before_def)
                            .chain(&facts.defs).chain(&edge_values[state]) {
                            index.entry(local).and_modify(|owner| {
                                if *owner != Some(state) { *owner = None; }
                            }).or_insert(Some(state));
                        }
                    }
                    index
                }).get(local) == Some(&None)
            {
                return true;
            }
        }
    }
    false
}

/// Compute cyclic-state membership once, rather than searching every
/// captured state's reachable suffix. Two iterative DFS passes compute SCCs;
/// a singleton is cyclic exactly when it has a self edge. Unknown successors
/// are ignored, matching the dispatcher-state reachability contract.
fn cyclic_states(
    successors: &[Vec<NodeIndex>],
    states: &FxHashMap<NodeIndex, usize>,
) -> Vec<bool> {
    let edges: Vec<Vec<usize>> = successors.iter().map(|targets| {
        targets.iter().filter_map(|node| states.get(node).copied()).collect()
    }).collect();
    let mut predecessors = vec![Vec::new(); edges.len()];
    for (source, targets) in edges.iter().enumerate() {
        for &target in targets { predecessors[target].push(source); }
    }
    let mut visited = vec![false; edges.len()];
    let mut order = Vec::with_capacity(edges.len());
    let mut walk = Vec::new();
    for start in 0..edges.len() {
        walk.push((start, false));
        while let Some((node, exiting)) = walk.pop() {
            if exiting {
                order.push(node);
            } else if !visited[node] {
                visited[node] = true;
                walk.push((node, true));
                walk.extend(edges[node].iter().filter(|&&target| !visited[target])
                    .map(|&target| (target, false)));
            }
        }
    }
    visited.fill(false);
    let mut cyclic = vec![false; edges.len()];
    let mut work = Vec::new();
    let mut component = Vec::new();
    for start in order.into_iter().rev() {
        if visited[start] { continue; }
        component.clear();
        work.push(start);
        while let Some(node) = work.pop() {
            if std::mem::replace(&mut visited[node], true) { continue; }
            component.push(node);
            work.extend(predecessors[node].iter().copied());
        }
        if component.len() > 1 || edges[start].contains(&start) {
            for &node in &component { cyclic[node] = true; }
        }
    }
    cyclic
}

fn reachable_nodes(function: &Function, entry: NodeIndex) -> Vec<NodeIndex> {
    let mut seen = FxHashSet::default();
    let mut stack = vec![entry];
    while let Some(node) = stack.pop() {
        if !seen.insert(node) {
            continue;
        }
        stack.extend(function.successor_blocks(node));
    }

    // NodeIndex order is stable for a given CFG and avoids making generated
    // source depend on traversal details of petgraph's adjacency storage.
    let mut nodes = seen.into_iter().collect::<Vec<_>>();
    nodes.sort_by_key(|node| node.index());
    nodes
}

#[derive(Default)]
struct StateFacts {
    /// Locals read before their first write in this state.  The set is
    /// deliberately conservative for complex expressions: `values_read` is
    /// evaluated before the statement's writes, matching parallel assignment
    /// semantics.
    use_before_def: FxHashSet<RcLocal>,
    /// Locals written by the state body.  Edge-copy destinations are not
    /// considered definite here: a conditional predecessor may provide a
    /// value on only one path, so treating them as source-state definitions
    /// would unsafely suppress a required hoist.
    defs: FxHashSet<RcLocal>,
    /// Locals captured by-reference by closures constructed in this state.
    /// Value captures (`Upvalue::Copy`) snapshot their input and do not impose
    /// a cell-lifetime constraint on the dispatcher.
    captured_ref: FxHashSet<RcLocal>,
}

fn analyze_state(statements: &[Statement], edges: &[(NodeIndex, BlockEdge)]) -> StateFacts {
    let mut facts = StateFacts::default();
    for statement in statements {
        for local in statement.values_read() {
            if !facts.defs.contains(local) {
                facts.use_before_def.insert(local.clone());
            }
        }
        facts
            .defs
            .extend(statement.values_written().into_iter().cloned());

        // Traverse all expression positions (including index l-values) while
        // stopping at the child function body. The read-only visitor retains
        // the original AST while collecting captures without a speculative copy.
        statement.traverse_rvalues_ref(&mut |value| {
            if let RValue::Closure(closure) = value {
                for upvalue in &closure.upvalues {
                    if let Upvalue::Ref(local) = upvalue {
                        facts.captured_ref.insert(local.clone());
                    }
                }
            }
        });
    }

    // Edge copies are parallel and execute after the source block.  Reads on
    // their RHS therefore observe the source state's definitions.  Their
    // destinations are intentionally not added to `defs`; with multiple
    // conditional predecessors they are not definitely initialized at target
    // entry, and over-hoisting is safer than allowing a reset local to leak.
    for (_, edge) in edges {
        for (_, value) in &edge.arguments {
            // Closures can be materialized as edge arguments, not only in a
            // source statement.  Their reference captures still need the
            // same dispatcher-cell lifetime proof as statement closures.
            remember_ref_captures_in_rvalue(value, &mut facts.captured_ref);
            for local in value.values_read() {
                if !facts.defs.contains(local) {
                    facts.use_before_def.insert(local.clone());
                }
            }
        }
    }
    facts
}

fn persistent_locals(
    facts: &[StateFacts],
    successors: &[Vec<NodeIndex>],
    states: &FxHashMap<NodeIndex, usize>,
    locals_to_ignore: &FxHashSet<RcLocal>,
) -> Vec<RcLocal> {
    let mut live_in = facts
        .iter()
        .map(|state| state.use_before_def.clone())
        .collect::<Vec<_>>();

    let mut predecessors = vec![Vec::new(); facts.len()];
    for (source, targets) in successors.iter().enumerate() {
        for target in targets {
            if let Some(&state) = states.get(target) {
                predecessors[state].push(source);
            }
        }
    }
    let mut work = std::collections::VecDeque::from_iter((0..facts.len()).rev());
    let mut queued = vec![true; facts.len()];
    let mut live_out = FxHashSet::default();
    while let Some(state) = work.pop_front() {
        queued[state] = false;
        live_out.clear();
        for target in &successors[state] {
            if let Some(&target_state) = states.get(target) {
                live_out.extend(live_in[target_state].iter().cloned());
            }
        }
        let before = live_in[state].len();
        // This transfer is monotone: uses were seeded above, and facts never
        // change. Revisit only predecessors of a state that gains a live local.
        live_in[state].extend(live_out.drain()
            .filter(|local| !facts[state].defs.contains(local)));
        if live_in[state].len() != before {
            for &predecessor in &predecessors[state] {
                if !std::mem::replace(&mut queued[predecessor], true) {
                    work.push_back(predecessor);
                }
            }
        }
    }

    let mut result = live_in
        .into_iter()
        .flatten()
        .filter(|local| !locals_to_ignore.contains(local))
        .collect::<FxHashSet<_>>()
        .into_iter()
        .collect::<Vec<_>>();
    result.sort();
    result
}

#[cfg(test)]
fn contains_ref_capture_reference(
    function: &Function,
    nodes: &[NodeIndex],
    facts: &[StateFacts],
    successors: &[Vec<NodeIndex>],
    states: &FxHashMap<NodeIndex, usize>,
    persistent_locals: &[RcLocal],
    locals_to_ignore: &FxHashSet<RcLocal>,
) -> bool {
    // Build the set of local values carried by each outgoing edge.  The
    // destination (`param`) is a write that does not appear in a source
    // statement, while RHS reads can be hidden by a same-state definition in
    // `StateFacts`; both must participate in the ambiguity check below.
    let edge_values = nodes
        .iter()
        .map(|&node| {
            function
                .edges(node)
                .flat_map(|edge| {
                    edge.weight().arguments.iter().flat_map(|(param, value)| {
                        std::iter::once(param).chain(value.values_read().into_iter())
                    })
                })
                .cloned()
                .collect::<FxHashSet<_>>()
        })
        .collect::<Vec<_>>();

    let persistent = persistent_locals.iter().collect::<FxHashSet<_>>();
    for (capture_state, state) in facts.iter().enumerate() {
        for local in &state.captured_ref {
            // Parameters and already-linked upvalues have function scope, so
            // their cells are not recreated by the synthetic dispatcher.
            if locals_to_ignore.contains(local) {
                continue;
            }
            // Hoisting a reference capture is only safe when its cell is known
            // to live across all dispatcher iterations.  `persistent_locals`
            // is intentionally conservative, but it can miss a capture that
            // is followed solely by a write (the write kills normal liveness).
            // Such a shape is still ambiguous after CLOSEUPVALS was discarded,
            // so fail closed regardless of whether liveness selected it.
            if persistent.contains(local)
                || state_is_cyclic_reference(capture_state, successors, states)
                || edge_values
                    .get(capture_state)
                    .is_some_and(|values| values.contains(local))
                || facts.iter().enumerate().any(|(other_state, other)| {
                    other_state != capture_state
                        && (other.captured_ref.contains(local)
                            || other.use_before_def.contains(local)
                            || other.defs.contains(local)
                            || edge_values
                                .get(other_state)
                                .is_some_and(|values| values.contains(local)))
                })
            {
                return true;
            }
        }
    }
    false
}

/// Return whether re-entering a dispatcher state is possible through one of
/// its outgoing CFG paths.  A reference capture in such a state would create
/// a fresh Lua cell on every dispatcher iteration; without preserved
/// `CLOSEUPVALS` scope metadata the fallback cannot prove that this is the
/// intended lifetime, so the caller must reject it.
#[cfg(test)]
fn state_is_cyclic_reference(
    state: usize,
    successors: &[Vec<NodeIndex>],
    states: &FxHashMap<NodeIndex, usize>,
) -> bool {
    let mut pending = successors
        .get(state)
        .into_iter()
        .flatten()
        .filter_map(|node| states.get(node).copied())
        .collect::<Vec<_>>();
    let mut seen = FxHashSet::default();
    while let Some(candidate) = pending.pop() {
        if candidate == state {
            return true;
        }
        if !seen.insert(candidate) {
            continue;
        }
        pending.extend(
            successors
                .get(candidate)
                .into_iter()
                .flatten()
                .filter_map(|node| states.get(node).copied()),
        );
    }
    false
}

#[cfg(test)]
fn persistent_locals_reference(
    facts: &[StateFacts],
    successors: &[Vec<NodeIndex>],
    states: &FxHashMap<NodeIndex, usize>,
    locals_to_ignore: &FxHashSet<RcLocal>,
) -> Vec<RcLocal> {
    let mut live_in = facts
        .iter()
        .map(|state| state.use_before_def.clone())
        .collect::<Vec<_>>();

    // The graph is finite and each update only adds locals to a set, so this
    // monotone fixed point terminates after at most |states|*|locals| inserts.
    loop {
        let mut changed = false;
        for state in (0..facts.len()).rev() {
            let mut live_out = FxHashSet::default();
            for target in &successors[state] {
                let Some(&target_state) = states.get(target) else {
                    continue;
                };
                live_out.extend(live_in[target_state].iter().cloned());
            }

            let mut next = facts[state].use_before_def.clone();
            next.extend(
                live_out
                    .into_iter()
                    .filter(|local| !facts[state].defs.contains(local)),
            );
            if next != live_in[state] {
                live_in[state] = next;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }

    let mut result = live_in
        .into_iter()
        .flatten()
        .filter(|local| !locals_to_ignore.contains(local))
        .collect::<FxHashSet<_>>()
        .into_iter()
        .collect::<Vec<_>>();
    result.sort();
    result
}

fn lower_block(
    mut statements: Vec<Statement>,
    edges: &[(NodeIndex, BlockEdge)],
    states: &FxHashMap<NodeIndex, usize>,
    state_local: &RcLocal,
) -> Option<Block> {
    // The CFG lifter represents a conditional jump as an empty If terminator;
    // its real branches live on the two outgoing BlockEdges.  Refuse to
    // reinterpret a non-empty If here because doing so could execute a nested
    // branch twice.
    if matches!(statements.last(), Some(Statement::If(_))) {
        if edges.len() != 2 {
            return None;
        }
        let condition = {
            let statement = statements.pop()?.into_if().ok()?;
            if !statement.then_block.lock().is_empty() || !statement.else_block.lock().is_empty() {
                return None;
            }
            statement.condition
        };
        let then_edge = edge_of_type(edges, cfg::block::BranchType::Then)?;
        let else_edge = edge_of_type(edges, cfg::block::BranchType::Else)?;
        statements.push(
            If::new(
                condition,
                transition(then_edge, states, state_local)?,
                transition(else_edge, states, state_local)?,
            )
            .into(),
        );
        return Some(statements.into());
    }

    let mut lowered = Vec::with_capacity(statements.len() + 2);
    for statement in statements {
        match statement {
            // Never print low-level protocol markers into source.  The early
            // reachable-node guard normally handles these; retaining the
            // match here makes the helper fail closed even if it is reused
            // independently in the future.
            Statement::GenericForInit(_)
            | Statement::GenericForNext(_)
            | Statement::NumForInit(_)
            | Statement::NumForNext(_)
            | Statement::Goto(_)
            | Statement::Label(_) => return None,
            other => lowered.push(other),
        }
    }

    match edges {
        [] => {
            if !matches!(lowered.last(), Some(Statement::Return(_))) {
                lowered.push(Statement::Break(ast::Break {}).into());
            }
        }
        [edge] if edge.1.branch_type == cfg::block::BranchType::Unconditional => {
            lowered.extend(transition(edge, states, state_local)?.0)
        }
        _ => return None,
    }
    Some(lowered.into())
}

fn edge_of_type(
    edges: &[(NodeIndex, BlockEdge)],
    kind: cfg::block::BranchType,
) -> Option<&(NodeIndex, BlockEdge)> {
    edges.iter().find(|(_, edge)| edge.branch_type == kind)
}

fn transition(
    edge: &(NodeIndex, BlockEdge),
    states: &FxHashMap<NodeIndex, usize>,
    state_local: &RcLocal,
) -> Option<Block> {
    let (target, edge) = edge;
    let state = *states.get(target)?;
    let mut body = Block::default();

    if !edge.arguments.is_empty() {
        let mut assign = Assign::new(
            edge.arguments
                .iter()
                .map(|(local, _)| LValue::Local(local.clone()))
                .collect(),
            edge.arguments
                .iter()
                .map(|(_, value)| value.clone())
                .collect(),
        );
        assign.parallel = true;
        body.push(assign.into());
    }
    body.push(
        Assign::new(vec![LValue::Local(state_local.clone())], vec![
            Literal::Number(state as f64).into(),
        ])
        .into(),
    );
    body.push(Continue {}.into());
    Some(body)
}

