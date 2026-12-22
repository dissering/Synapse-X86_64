use std::iter;

use ast::{LocalRw, RcLocal, Traverse};
use ast::{FxIndexMap as IndexMap, FxIndexSet as IndexSet};
use itertools::{Either, Itertools};
use petgraph::{
    algo::kosaraju_scc,
    graph::DiGraph,
    stable_graph::NodeIndex,
    visit::{Dfs, EdgeRef, IntoEdgeReferences, Walker},
    Direction,
};
use rustc_hash::{FxHashMap, FxHashSet};

use crate::{function::Function, ssa::param_dependency_graph::ParamDependencyGraph};

use super::upvalues::UpvaluesOpen;

// IndexSet fixes DFS iteration order independently of its hash function.
// Sealing queries ranks for every predecessor, so use the same inexpensive
// hashing as the other block indexes instead of the default keyed hasher.
type DfsOrder = IndexSet<NodeIndex>;

/// Lookup-only SSA availability for one source register. Most straight-line
/// registers never need a per-block hash table. Keep exactly one owned SSA
/// handle per occupied block, and preserve ordinary HashMap insertion once a
/// register reaches more than one block (including duplicate-insert growth).
#[derive(Clone)]
enum CurrentDefinitions {
    Empty,
    One(NodeIndex, RcLocal),
    Many(FxHashMap<NodeIndex, RcLocal>),
}

impl Default for CurrentDefinitions {
    fn default() -> Self {
        #[cfg(test)]
        if tests::REFERENCE_RENAMING.with(std::cell::Cell::get) {
            return Self::Many(FxHashMap::default());
        }
        Self::Empty
    }
}

impl CurrentDefinitions {
    fn get(&self, node: &NodeIndex) -> Option<&RcLocal> {
        match self {
            Self::Empty => None,
            Self::One(block, value) => (block == node).then_some(value),
            Self::Many(values) => values.get(node),
        }
    }

    fn insert(&mut self, node: NodeIndex, value: RcLocal) {
        match self {
            Self::Empty => *self = Self::One(node, value),
            Self::One(block, current) if *block == node => *current = value,
            Self::One(_, _) => {
                let Self::One(block, current) = std::mem::take(self) else { unreachable!() };
                // Repeated writes while singleton cannot grow the legacy
                // table. Replaying its first occupied pair and this second
                // block produces the same table without extra local owners.
                let mut values = FxHashMap::default();
                values.insert(block, current);
                values.insert(node, value);
                *self = Self::Many(values);
            }
            Self::Many(values) => { values.insert(node, value); }
        }
    }

    fn len(&self) -> usize {
        match self {
            Self::Empty => 0,
            Self::One(_, _) => 1,
            Self::Many(values) => values.len(),
        }
    }
}

struct SsaConstructor<'a> {
    function: &'a mut Function,
    dfs: DfsOrder,
    incomplete_params: FxHashMap<NodeIndex, FxHashMap<RcLocal, RcLocal>>,
    sealed_blocks: FxHashSet<NodeIndex>,
    // TODO: combine current/all/old into one map
    /// Dense slots for registers and the versions minted for them.
    index: ast::dense::LocalIndex,
    current_definition: ast::dense::LocalVec<CurrentDefinitions>,
    /// Versions of each register, and whether a version is already recorded.
    all_definitions: ast::dense::LocalVec<Vec<RcLocal>>,
    recorded: ast::dense::LocalVec<bool>,
    old_locals: FxHashMap<RcLocal, RcLocal>,
    local_count: usize,
    local_map: FxHashMap<RcLocal, RcLocal>,
    new_upvalues_in: IndexMap<RcLocal, FxHashSet<RcLocal>>,
    upvalues_passed: FxHashMap<RcLocal, FxHashMap<(NodeIndex, usize), FxHashSet<RcLocal>>>,
    definition_records: usize,
    /// The parameters' register locals, before renaming: a loop-carried cell
    /// reaching the function entry (`UpvaluesOpen::carried`) groups the
    /// parameter at the same position.
    original_parameters: Vec<RcLocal>,
}

/// The CFG topology and DFS order stay fixed throughout construction. A block
/// becomes sealable when both it and its final predecessor have been visited.
/// Bucket those events instead of polling every still-unsealed loop header on
/// every block. Reverse insertion keeps simultaneous events in DFS order, as
/// in the former retain scan, without allocating a Vec for every bucket.
struct SealSchedule {
    heads: Vec<usize>,
    next: Vec<usize>,
}

impl SealSchedule {
    fn new(function: &Function, dfs: &DfsOrder) -> Self {
        let mut schedule = Self {
            heads: vec![usize::MAX; dfs.len()],
            next: vec![usize::MAX; dfs.len()],
        };
        for rank in (1..dfs.len()).rev() {
            let ready_at = function.predecessor_blocks(dfs[rank])
                .map(|predecessor| dfs.get_index_of(&predecessor).unwrap())
                .max().unwrap_or(rank).max(rank);
            schedule.next[rank] = schedule.heads[ready_at];
            schedule.heads[ready_at] = rank;
        }
        schedule
    }
}

// TODO: REFACTOR: move out of construct module
// TODO: support RValues other than Local and use an local -> rvalue map
// https://github.com/fkie-cad/dewolf/blob/7afe5b46e79a7b56e9904e63f29d54bd8f7302d9/decompiler/pipeline/ssa/phi_cleaner.py
/// Remove mutually-recursive block parameters that merely carry one by-reference
/// upvalue cell through nested loops.
///
/// A single loop produces `p = phi(cell, p)`, which the per-block cleanup below
/// handles by ignoring the self edge. Nested loops instead produce an SCC such as
/// `outer = phi(cell, inner); inner = phi(outer, inner)`. Looking at either phi
/// alone makes the other parameter appear to be a second value, so out-of-SSA
/// materializes a stale `local snapshot = cell`.
///
/// Collapse the whole SCC only when every member has already been marked by SSA
/// construction as the same upvalue cell and every external value agrees with
/// that group. Mixed values, non-local arguments, snapshots, and distinct cells
/// reject the SCC; ordinary loop phis remain untouched.
fn remove_upvalue_param_sccs(
    function: &mut Function,
    local_map: &mut FxHashMap<RcLocal, RcLocal>,
    upvalue_to_group: &IndexMap<RcLocal, RcLocal>,
) -> bool {
    if upvalue_to_group.is_empty() {
        return false;
    }
    #[derive(Clone)]
    struct CellLabel {
        group: RcLocal,
        canonical: RcLocal,
    }

    #[inline]
    fn resolve<'a>(mut local: &'a RcLocal, map: &'a FxHashMap<RcLocal, RcLocal>) -> &'a RcLocal {
        while let Some(next) = map.get(local) {
            local = next;
        }
        local
    }

    // The overwhelmingly common captured-local function has no phi carrying a
    // cell. Avoid all graph allocation/sorting in that case.
    let has_cell_phi = function.graph().edge_weights().any(|edge| {
        edge.arguments.iter().any(|(param, argument)| {
            upvalue_to_group.contains_key(resolve(param, local_map))
                || argument.as_local().is_some_and(|argument| {
                    upvalue_to_group.contains_key(resolve(argument, local_map))
                })
        })
    });
    if !has_cell_phi {
        return false;
    }

    // Stable ordering makes graph construction deterministic even though CFG
    // edge storage itself is not an ordering contract.
    let mut params: Vec<RcLocal> = function
        .graph()
        .edge_weights()
        .flat_map(|edge| {
            edge.arguments
                .iter()
                .map(|(param, _)| resolve(param, local_map).clone())
        })
        .collect();
    params.sort();
    params.dedup();
    if params.is_empty() {
        return false;
    }

    let mut graph = DiGraph::<RcLocal, ()>::new();
    let mut nodes = FxHashMap::default();
    for param in params {
        let node = graph.add_node(param.clone());
        nodes.insert(param, node);
    }
    let mut incoming: FxHashMap<RcLocal, Vec<Option<RcLocal>>> = FxHashMap::default();
    let mut param_block = FxHashMap::default();
    for edge in function.graph().edge_references() {
        for (param, argument) in &edge.weight().arguments {
            let param = resolve(param, local_map);
            param_block.insert(param.clone(), edge.target());
            let argument = argument
                .as_local()
                .map(|argument| resolve(argument, local_map).clone());
            incoming
                .entry(param.clone())
                .or_default()
                .push(argument.clone());
            if let Some(argument) = argument {
                if let (Some(&from), Some(&to)) = (nodes.get(param), nodes.get(&argument)) {
                    graph.add_edge(from, to, ());
                }
            }
        }
    }

    let mut components = kosaraju_scc(&graph);
    for component in &mut components {
        component.sort_by(|left, right| graph[*left].cmp(&graph[*right]));
    }
    components.sort_by(|left, right| graph[left[0]].cmp(&graph[right[0]]));

    let mut component_of = FxHashMap::default();
    for (component_index, component) in components.iter().enumerate() {
        for &node in component {
            component_of.insert(graph[node].clone(), component_index);
        }
    }

    // Build the SCC condensation graph once. Kahn-style propagation labels each
    // component exactly once after deterministic O(P log P) graph ordering,
    // instead of repeatedly rescanning every CFG edge for every component.
    let mut direct: Vec<Option<CellLabel>> = vec![None; components.len()];
    // Every version of the cell flowing into a component from outside it.
    let mut candidates: Vec<Vec<RcLocal>> = vec![Vec::new(); components.len()];
    let mut expected_group: Vec<Option<RcLocal>> = vec![None; components.len()];
    let mut dependencies: Vec<Vec<usize>> = vec![Vec::new(); components.len()];
    let mut invalid = vec![false; components.len()];
    let mut has_external = vec![false; components.len()];
    for (component_index, component) in components.iter().enumerate() {
        for &node in component {
            let param = &graph[node];
            let Some(group) = upvalue_to_group.get(param) else {
                // An unmarked phi may be a deliberate snapshot seeded from a
                // live cell. Incoming provenance alone must never promote it.
                invalid[component_index] = true;
                continue;
            };
            if let Some(expected) = &expected_group[component_index] {
                if expected != group {
                    invalid[component_index] = true;
                }
            } else {
                expected_group[component_index] = Some(group.clone());
            }
            for argument in incoming.get(param).into_iter().flatten() {
                let Some(argument) = argument else {
                    invalid[component_index] = true;
                    continue;
                };
                if component_of.get(argument) == Some(&component_index) {
                    continue;
                }
                has_external[component_index] = true;
                if let Some(group) = upvalue_to_group.get(argument) {
                    if expected_group[component_index].as_ref() != Some(group) {
                        invalid[component_index] = true;
                    }
                    candidates[component_index].push(argument.clone());
                    let label = CellLabel {
                        group: group.clone(),
                        canonical: argument.clone(),
                    };
                    if let Some(current) = &mut direct[component_index] {
                        if current.group != label.group {
                            invalid[component_index] = true;
                        } else if label.canonical < current.canonical {
                            current.canonical = label.canonical;
                        }
                    } else {
                        direct[component_index] = Some(label);
                    }
                } else if let Some(&dependency) = component_of.get(argument) {
                    dependencies[component_index].push(dependency);
                } else {
                    invalid[component_index] = true;
                }
            }
        }
        dependencies[component_index].sort_unstable();
        dependencies[component_index].dedup();
    }

    let mut dependents = vec![Vec::new(); components.len()];
    let mut unresolved: Vec<usize> = dependencies.iter().map(Vec::len).collect();
    for (component, deps) in dependencies.iter().enumerate() {
        for &dependency in deps {
            dependents[dependency].push(component);
        }
    }
    // Components and their dependency lists were visited in stable ascending
    // order, so each dependents list is already deterministic and sorted.

    #[derive(Clone)]
    enum LabelState {
        Pending,
        Resolved(CellLabel),
        Rejected,
    }
    let mut states = vec![LabelState::Pending; components.len()];
    let mut ready: std::collections::VecDeque<usize> = unresolved
        .iter()
        .enumerate()
        .filter_map(|(index, &count)| (count == 0).then_some(index))
        .collect();
    let mut dominance = None;
    while let Some(component) = ready.pop_front() {
        let mut label = direct[component].clone();
        let mut rejected = invalid[component] || !has_external[component];
        let mut candidates = std::mem::take(&mut candidates[component]);
        if !rejected {
            for &dependency in &dependencies[component] {
                let LabelState::Resolved(incoming) = &states[dependency] else {
                    rejected = true;
                    break;
                };
                if let Some(current) = &label {
                    if current.group != incoming.group {
                        rejected = true;
                        break;
                    }
                } else {
                    label = Some(incoming.clone());
                }
                candidates.push(incoming.canonical.clone());
            }
        }
        if label
            .as_ref()
            .is_some_and(|label| expected_group[component].as_ref() != Some(&label.group))
        {
            rejected = true;
        }
        // Every version names the one cell variable, but the version standing
        // for the phis must still be defined before their uses: a version a
        // loop body writes (`b = a`) read at the loop's start would tie values
        // that differ at that point, and destruction would merge them.
        if !rejected && let Some(label) = &mut label {
            let dominance = dominance.get_or_insert_with(|| CellDominance::new(function, &param_block));
            let phi_blocks = components[component].iter().map(|&node| param_block[&graph[node]]).collect::<Vec<_>>();
            match candidates.into_iter().filter(|candidate| dominance.dominates_all(candidate, &phi_blocks)).min() {
                Some(canonical) => label.canonical = canonical,
                None => rejected = true,
            }
        }
        states[component] = if rejected {
            LabelState::Rejected
        } else if let Some(label) = label {
            LabelState::Resolved(label)
        } else {
            LabelState::Rejected
        };
        for &dependent in &dependents[component] {
            unresolved[dependent] -= 1;
            if unresolved[dependent] == 0 {
                ready.push_back(dependent);
            }
        }
    }

    let mut removed = FxHashSet::default();
    let mut mappings = Vec::new();
    for (component_index, state) in states.into_iter().enumerate() {
        let LabelState::Resolved(label) = state else {
            continue;
        };
        for &node in &components[component_index] {
            let param = graph[node].clone();
            if param != label.canonical {
                mappings.push((param.clone(), label.canonical.clone()));
            }
            removed.insert(param);
        }
    }
    if removed.is_empty() {
        return false;
    }
    // Retain against the caller's pre-existing map before adding this pass's new
    // replacements; otherwise `P -> Q` input maps could leave raw P destinations
    // behind after Q is removed.
    for edge in function.graph_mut().edge_weights_mut() {
        edge.arguments.retain(|(param, _)| {
            let param = resolve(param, local_map);
            !removed.contains(param)
        });
    }
    for (param, canonical) in mappings {
        local_map.insert(param, canonical);
    }
    true
}

/// Where the versions of a function are defined, for dominance questions.
struct CellDominance<'a> {
    dominators: crate::dominators::Dominators,
    param_block: &'a FxHashMap<RcLocal, NodeIndex>,
    written_in: FxHashMap<RcLocal, NodeIndex>,
}

impl<'a> CellDominance<'a> {
    fn new(function: &Function, param_block: &'a FxHashMap<RcLocal, NodeIndex>) -> Self {
        let dominators = crate::dominators::Dominators::new(function.graph(), function.entry().unwrap());
        Self { dominators, param_block, written_in: statement_definitions(function) }
    }

    /// Whether `local` is defined before the start of each of `blocks`: a
    /// phi of the same block, a value written in a strict dominator, or a
    /// value the function receives (a parameter or an upvalue).
    fn dominates_all(&self, local: &RcLocal, blocks: &[NodeIndex]) -> bool {
        let (definition, is_phi) = match (self.param_block.get(local), self.written_in.get(local)) {
            (Some(&block), _) => (block, true),
            (None, Some(&block)) => (block, false),
            (None, None) => return true,
        };
        blocks.iter().all(|&block| {
            if block == definition {
                return is_phi;
            }
            self.dominators.dominators(block).is_some_and(|mut chain| chain.any(|node| node == definition))
        })
    }
}

/// The block of each local a statement writes.
fn statement_definitions(function: &Function) -> FxHashMap<RcLocal, NodeIndex> {
    let mut written_in = FxHashMap::default();
    for (node, block) in function.blocks() {
        for statement in block.iter() {
            statement.visit_local_writes(&mut |local| { written_in.insert(local.clone(), node); true });
        }
    }
    written_in
}


/// The name the param removal pass uses for `param`: its captured cell for a
/// value renamed into one, the param itself otherwise.
fn cell_param_name(
    cell_renamed: &FxHashSet<RcLocal>,
    local_map: &FxHashMap<RcLocal, RcLocal>,
    param: &RcLocal,
) -> RcLocal {
    let mut name = param;
    if cell_renamed.contains(param) {
        while let Some(renamed) = local_map.get(name) {
            name = renamed;
        }
    }
    name.clone()
}

/// Whether replacing the captured cell version `param` by `arg`, a value
/// outside its cell, would change what the cell is. Another register's value
/// (`a = b` folded into the phi) is another variable: the closures' writes to
/// `a` would reach `b`. A value of the same variable would part the cell from
/// its later writes (`enabled = true` after the loop); versions that only
/// carry the same value onward (phis) follow the replacement.
fn splits_cell(
    function: &Function,
    upvalue_to_group: Option<&IndexMap<RcLocal, RcLocal>>,
    registers: Option<&FxHashMap<RcLocal, usize>>,
    statement_writes: &mut Option<FxHashMap<RcLocal, NodeIndex>>,
    param: &RcLocal,
    arg: &RcLocal,
) -> bool {
    let Some(groups) = upvalue_to_group else { return false };
    let Some(cell) = groups.get(param).filter(|&cell| groups.get(arg) != Some(cell)) else { return false };
    if holds_other_variable(upvalue_to_group, registers, param, arg) {
        return true;
    }
    let written = statement_writes.get_or_insert_with(|| statement_definitions(function));
    groups.iter().any(|(version, root)| root == cell && version != param && written.contains_key(version))
}

/// Whether the captured cell version `param` merges `arg`, a value outside
/// its cell from another register (`a = b` folded into `a`'s phi): neither
/// may stand for the other, or the closures' writes to `a` would reach `b`.
fn holds_other_variable(
    upvalue_to_group: Option<&IndexMap<RcLocal, RcLocal>>,
    registers: Option<&FxHashMap<RcLocal, usize>>,
    param: &RcLocal,
    arg: &RcLocal,
) -> bool {
    upvalue_to_group.is_some_and(|groups| {
        groups.get(param).is_some_and(|cell| groups.get(arg) != Some(cell))
            && !registers.is_some_and(|registers| {
                registers.get(param).is_some_and(|register| registers.get(arg) == Some(register))
            })
    })
}

fn remove_trivial_dependency(
    graph: &mut Option<ParamDependencyGraph>,
    deferred: &mut Vec<RcLocal>,
    local: &RcLocal,
) {
    if let Some(graph) = graph {
        if let Some(&node) = graph.local_to_node.get(local) { graph.remove_node(node); }
    } else {
        deferred.push(local.clone());
    }
}

pub fn remove_unnecessary_params(
    function: &mut Function,
    local_map: &mut FxHashMap<RcLocal, RcLocal>,
    // When provided (the post-construct fixpoint passes), a self-referential
    // back-edge arg is excluded ONLY for a param that is an upvalue-cell version.
    // This removes the trivial loop phi `p = phi(x, p)` of a by-ref upvalue cell —
    // otherwise materialized as a pinned stale snapshot `local v2 = v` (C4) — while
    // leaving every NON-upvalue loop-header phi exactly as before, so the
    // restructurer (which relies on those phis) is unaffected. `None` reproduces
    // the original behavior verbatim.
    upvalue_to_group: Option<&IndexMap<RcLocal, RcLocal>>,
    // The bytecode register of each version, telling which values are one
    // source variable; without it no cell phi takes another cell's value.
    registers: Option<&FxHashMap<RcLocal, usize>>,
) -> bool {
    let mut changed = upvalue_to_group
        .is_some_and(|groups| remove_upvalue_param_sccs(function, local_map, groups));
    // Values renamed into a captured cell below. A later block whose param is
    // one of them keys its dependency graph by the new name.
    let mut cell_renamed = FxHashSet::default();
    // Locals a statement writes, collected once a cell phi asks.
    let mut statement_writes = None;
    let mut graphs_built = 0u64;
    let mut graphs_skipped = 0u64;
    for node in function.blocks().map(|(i, _)| i).collect::<Vec<_>>() {
        if !function.edges_to_block(node).any(|(_, edge)| !edge.arguments.is_empty()) {
            continue;
        }
        let mut removable_params = FxHashMap::default();
        let edges = function
            .graph()
            .edges_directed(node, Direction::Incoming)
            .collect::<Vec<_>>();
        // The existing graph builder can fail on malformed incoming schemas.
        // Retain its eager failure boundary for those public hand-built CFGs.
        // Aligned schemas make construction total, so candidate discovery may
        // precede it without changing a failure or any visible mutation.
        let aligned = edges.first().is_some_and(|first| edges.iter().skip(1).all(|edge| {
            edge.weight().arguments.len() == first.weight().arguments.len()
                && edge.weight().arguments.iter().zip(&first.weight().arguments)
                    .all(|((param, _), (first_param, _))| param == first_param)
        }));
        let mut dependency_graph = (!aligned)
            .then(|| ParamDependencyGraph::with_param_names(function, node, |p| cell_param_name(&cell_renamed, local_map, p)));
        let mut deferred_trivial = Vec::new();
        if !edges.is_empty() {
            let params = edges[0].weight().arguments.iter().map(|(p, _)| p);
            let args_in_by_block = edges
                .iter()
                .map(|edge| edge.weight().arguments.as_slice())
                .collect::<Vec<_>>();
            let mut params_to_remove = FxHashSet::default();
            for (index, mut param) in params.enumerate() {
                if args_in_by_block
                    .iter()
                    .map(|a| &a[index].1)
                    .any(|r| r.as_local().is_none())
                {
                    continue;
                }
                // Is this loop-header param a version of a by-ref upvalue cell? The
                // phi result itself is NOT in `upvalue_to_group` (only the captured
                // versions are), but a cell's loop phi `p = phi(state_0, p)` has an
                // INCOMING ARG that is a grouped cell version. Detecting via the args
                // scopes the C4 self-back-edge exclusion to genuine upvalue-cell loop
                // phis, leaving the non-upvalue loop phis the restructurer needs
                // exactly as before.
                let is_upvalue_cell = upvalue_to_group.is_some_and(|group| {
                    args_in_by_block
                        .iter()
                        .map(|a| &a[index].1)
                        .filter_map(|r| r.as_local())
                        .any(|a| {
                            let mut ra = a;
                            while let Some(t) = local_map.get(ra) {
                                ra = t;
                            }
                            group.contains_key(a) || group.contains_key(ra)
                        })
                });
                if is_upvalue_cell {
                    // C4 path: resolve the param, then collect distinct incoming
                    // locals EXCLUDING the self-referential back-edge arg. The
                    // trivial loop phi `p = phi(x, p)` then reduces to `x` (or, if
                    // all-self, is removed), so a post-loop read binds to the live
                    // cell instead of a pinned pre-loop snapshot.
                    let mut resolved_param = param;
                    while let Some(param_to) = local_map.get(resolved_param) {
                        resolved_param = param_to;
                    }
                    let resolved_param = resolved_param.clone();
                    let mut arguments = args_in_by_block
                        .iter()
                        .map(|a| &a[index].1)
                        .filter_map(|r| r.as_local())
                        .filter(|&argument| {
                            let mut resolved = argument;
                            while let Some(next) = local_map.get(resolved) {
                                resolved = next;
                            }
                            *resolved != resolved_param
                        });
                    let first = arguments.next();
                    // Distinct raw aliases stay distinct, even when they resolve alike.
                    if !arguments.all(|argument| Some(argument) == first) {
                        continue;
                    }
                    if let Some(mut arg) = first {
                        while let Some(arg_to) = local_map.get(arg) {
                            arg = arg_to;
                        }
                        if *arg != resolved_param {
                            // The loop phi of another variable copying a cell's
                            // value (`a, c = c, a`) is that variable's, as any
                            // loop phi is: replaced by the cell, `a` would be
                            // named `c` through the loop.
                            if registers.is_some_and(|registers| registers.get(&resolved_param) != registers.get(arg)) {
                                continue;
                            }
                            // Replacing a cell's phi by a value outside the cell
                            // could tie the cell to another variable or part it
                            // from a later write: keep the phi, a copy into the
                            // cell at loop entry.
                            if splits_cell(&*function, upvalue_to_group, registers, &mut statement_writes, &resolved_param, arg) {
                                continue;
                            }
                            removable_params.insert(resolved_param.clone(), arg.clone());
                        } else {
                            remove_trivial_dependency(&mut dependency_graph, &mut deferred_trivial, &resolved_param);
                        }
                        params_to_remove.insert(resolved_param.clone());
                    } else {
                        // all-self phi `p = phi(p, p)` — the original code removed it
                        // as trivial; reproduce that (preserves byte-identity).
                        remove_trivial_dependency(&mut dependency_graph, &mut deferred_trivial, &resolved_param);
                        params_to_remove.insert(resolved_param.clone());
                    }
                } else {
                    let mut arguments = args_in_by_block
                        .iter()
                        .map(|a| &a[index].1)
                        .filter_map(|r| r.as_local());
                    if let Some(mut arg) = arguments.next()
                        && arguments.all(|argument| argument == arg)
                    {
                        while let Some(param_to) = local_map.get(param) {
                            param = param_to;
                        }
                        while let Some(arg_to) = local_map.get(arg) {
                            arg = arg_to;
                        }
                        if arg != param {
                            if !param.source_bindings_compatible(arg)
                                || holds_other_variable(upvalue_to_group, registers, param, arg)
                            {
                                continue;
                            }
                            // A captured cell's version merging one uncaptured
                            // value (`local conn = nil`, then an unrelated `if`,
                            // then `conn = sig:Connect(function() conn:Disconnect()
                            // end)`): when the cell has other versions (a later
                            // write), keep its identity by renaming the value to
                            // the phi instead. Every use of the value precedes the
                            // merge, so it reads the same content. A cell with no
                            // other version is only read; the value can stand in.
                            let joins_cell = upvalue_to_group.is_some_and(|groups| {
                                groups.get(param).is_some_and(|cell| {
                                    !groups.contains_key(arg)
                                        && groups.iter().any(|(version, root)| root == cell && version != param)
                                })
                            }) && !function.parameters.contains(arg);
                            if joins_cell {
                                let (arg, param) = (arg.clone(), param.clone());
                                cell_renamed.insert(arg.clone());
                                local_map.insert(arg, param.clone());
                                remove_trivial_dependency(&mut dependency_graph, &mut deferred_trivial, &param);
                                params_to_remove.insert(param);
                                continue;
                            }
                            // param is not trivial, replace the param with the arg
                            removable_params.insert(param.clone(), arg.clone());
                        } else {
                            // param is trivial: x = phi(x, x, ..., x)
                            remove_trivial_dependency(&mut dependency_graph, &mut deferred_trivial, param);
                        }
                        params_to_remove.insert(param.clone());
                    }
                }
            }
            if !removable_params.is_empty() && dependency_graph.is_none() {
                // Build from the untouched raw arguments, then replay the
                // trivial removals in their original order.
                let mut graph =
                    ParamDependencyGraph::with_param_names(function, node, |p| cell_param_name(&cell_renamed, local_map, p));
                for local in deferred_trivial {
                    if let Some(&param_node) = graph.local_to_node.get(&local) {
                        graph.remove_node(param_node);
                    }
                }
                dependency_graph = Some(graph);
            }
            if !params_to_remove.is_empty() {
                for edge in edges.into_iter().map(|e| e.id()).collect::<Vec<_>>() {
                    function
                        .graph_mut()
                        .edge_weight_mut(edge)
                        .unwrap()
                        .arguments
                        .retain(|(p, _)| {
                            let mut p = p;
                            while let Some(p_to) = local_map.get(p) {
                                p = p_to;
                            }
                            !params_to_remove.contains(p)
                        });
                }
                changed = true;
            }
        }

        let Some(mut dependency_graph) = dependency_graph else {
            graphs_skipped += 1;
            continue;
        };
        graphs_built += 1;
        let mut removable_params_degree_zero = removable_params
            .iter()
            .map(|(p, a)| (p.clone(), a))
            .filter(|(p, _)| {
                dependency_graph
                    .graph
                    .neighbors(dependency_graph.local_to_node[p])
                    .count()
                    == 0
            })
            .collect::<Vec<_>>();

        while let Some((param, mut arg)) = removable_params_degree_zero.pop() {
            let param_node = dependency_graph.local_to_node[&param];
            for param_pred_node in dependency_graph
                .graph
                .neighbors_directed(param_node, Direction::Incoming)
            {
                if dependency_graph.graph.neighbors(param_pred_node).count() == 1 {
                    let param_pred = dependency_graph
                        .graph
                        .node_weight(param_pred_node)
                        .unwrap()
                        .clone();
                    if let Some(param_pred_arg) = removable_params.get(&param_pred) {
                        removable_params_degree_zero.push((param_pred, param_pred_arg));
                    }
                }
            }
            dependency_graph.remove_node(param_node);

            while let Some(arg_to) = local_map.get(arg) {
                arg = arg_to;
            }
            local_map.insert(param, arg.clone());
            changed = true;
        }
    }
    if graphs_built + graphs_skipped != 0 {
        ast::telemetry::count("ssa_param_dependency_candidates", graphs_built + graphs_skipped);
        ast::telemetry::count("ssa_param_dependency_graphs_skipped", graphs_skipped);
        ast::telemetry::count("ssa_param_dependency_graphs_built", graphs_built);
    }
    changed
}

// TODO: STYLE: rename function
// TODO: STYLE: rename `uses_local`, we need a generic name for ast nodes, maybe `traversible`?
fn apply_local_map_to_values_referenced<T: LocalRw + Traverse>(
    uses_local: &mut T,
    local_map: &FxHashMap<RcLocal, RcLocal>,
) {
    // Preserve the write-then-read order, including repeated references, while
    // walking operands directly instead of building a Vec at every tree node.
    let mut replace = |from: &mut RcLocal| {
        if let Some(mut to) = local_map.get(from) {
            while let Some(to_to) = local_map.get(to) {
                to = to_to;
            }
            *from = to.clone();
        }
        true
    };
    uses_local.visit_local_writes_mut(&mut replace);
    uses_local.visit_local_reads_mut(&mut replace);
    // The `local_map`-keyed map this loop used to build (`from -> to`) fed only
    // the commented-out closure-body replace below; with no consumer it was pure
    // overhead (two RcLocal clones per read-local), so it has been removed.
    // uses_local.traverse_rvalues(&mut |rvalue| {
    //     if let Some(closure) = rvalue.as_closure_mut() {
    //         replace_locals(&mut closure.body, &map)
    //     }
    // });
}

// does not replace locals in child closures
pub fn apply_local_map(function: &mut Function, local_map: FxHashMap<RcLocal, RcLocal>) {
    if local_map.is_empty() {
        return;
    }
    if let Some(trace) = &mut function.provenance {
        let mut entries = local_map.iter().collect::<Vec<_>>();
        entries.sort_by_key(|(from, to)| (from.stable_id(), to.stable_id()));
        for (from, to) in entries { trace.local_map(trace.phase, from, to); }
    }
    super::close_provenance::apply_local_map(function, &local_map);
    // A coalesced local inherits the bytecode-type naming hint of the versions
    // it absorbs (first hint wins; the hints of one source local agree anyway).
    for (old, new) in &local_map {
        let mut target = new;
        for _ in 0..64 {
            match local_map.get(target) {
                Some(next) if next != target => target = next,
                _ => break,
            }
        }
        target.inherit_source_bindings(old);
        let Some(hint) = old.0.lock().type_hint().map(str::to_string) else {
            continue;
        };
        let mut new = new;
        // Bounded so a (malformed) cyclic map can never hang the pass.
        for _ in 0..64 {
            match local_map.get(new) {
                Some(new_to) if new_to != new => new = new_to,
                _ => break,
            }
        }
        let mut target = new.0.lock();
        if target.type_hint().is_none() {
            target.1 = Some(hint);
        }
    }
    for param in &mut function.parameters {
        if let Some(mut new_param) = local_map.get(param) {
            // TODO: make sure this doesnt cycle if theres a li -> li entry
            while let Some(new_to) = local_map.get(new_param) {
                new_param = new_to;
            }
            *param = new_param.clone();
        }
    }
    // The captures of the function literals kept aside (`Function::orphans`).
    for (_, closure) in &mut function.orphans {
        for capture in &mut closure.upvalues {
            let (ast::Upvalue::Copy(local) | ast::Upvalue::Ref(local)) = capture;
            if let Some(mut new) = local_map.get(local) {
                for _ in 0..64 {
                    match local_map.get(new) {
                        Some(next) if next != new => new = next,
                        _ => break,
                    }
                }
                *local = new.clone();
            }
        }
    }
    // TODO: blocks_mut
    for node in function.graph().node_indices().collect::<Vec<_>>() {
        let block = function.block_mut(node).unwrap();
        for stat in block.iter_mut() {
            apply_local_map_to_values_referenced(stat, &local_map);
        }
        for edge in function.edges(node).map(|e| e.id()).collect::<Vec<_>>() {
            // TODO: rename Stat::values, Expr::values to locals() and refer to locals as locals everywhere
            for local in function
                .graph_mut()
                .edge_weight_mut(edge)
                .unwrap()
                .arguments
                .iter_mut()
                .flat_map(|(p, a)| iter::once(Either::Left(p)).chain(iter::once(Either::Right(a))))
            {
                match local {
                    Either::Left(local) => {
                        if let Some(mut new_local) = local_map.get(local) {
                            // TODO: make sure this doesnt cycle if theres a li -> li entry
                            // also see TODO in destruct.rs
                            while let Some(new_to) = local_map.get(new_local) {
                                new_local = new_to;
                            }
                            *local = new_local.clone();
                        }
                    }
                    Either::Right(rvalue) => {
                        apply_local_map_to_values_referenced(rvalue, &local_map);
                    }
                }
            }
        }
    }
}

// based on "Simple and Efficient Construction of Static Single Assignment Form" (https://pp.info.uni-karlsruhe.de/uploads/publikationen/braun13cc.pdf)
impl<'a> SsaConstructor<'a> {
    fn apply_pending_local_map(&mut self) {
        let _timer = ast::prof::Timer::new(&ast::prof::C_APPLY_MAP);
        let _phase = ast::telemetry::Span::new("SSA_CONSTRUCT_APPLY_MAP");
        let map = std::mem::take(&mut self.local_map);
        // Phi elimination can replace the version originally captured by a
        // closure with an entry parameter. Keep capture membership on that
        // exact representative, or destruction writes a new local while the
        // closure keeps observing the old parameter. Close certificates are
        // still remapped/intersected by apply_local_map, never copied by name.
        for group in self.new_upvalues_in.values_mut().chain(
            self.upvalues_passed.values_mut().flat_map(|groups| groups.values_mut())) {
            *group = group.iter().map(|local| {
                let mut current = local;
                while let Some(next) = map.get(current) { current = next; }
                current.clone()
            }).collect();
        }
        apply_local_map(self.function, map);
    }

    fn fresh_phi(&mut self, node: NodeIndex, register: &RcLocal) -> RcLocal {
        let local = RcLocal::default();
        if Some(node) == *self.function.entry() || self.new_upvalues_in.contains_key(register) {
            local.inherit_source_bindings(register);
        }
        if let Some(binding) = self.function.entry_source_bindings.get(&(node, register.clone())) {
            local.0.lock().add_source_binding(binding.clone());
        }
        if let Some(trace) = &mut self.function.provenance {
            trace.definition(&local, register, node, None, Vec::new());
        }
        local
    }
    /// A fresh SSA version for the `local_index`-th local written by statement
    /// `stat_index` of `node`, carrying the lifter's bytecode-type naming hint
    /// for that definition when one was recorded (see
    /// `Function::local_type_hints`).
    fn fresh_local(&mut self, node: NodeIndex, stat_index: usize, local_index: usize, register: &RcLocal) -> RcLocal {
        let local = match self
            .function
            .local_type_hints
            .remove(&(node, stat_index, local_index))
        {
            Some(hint) => RcLocal::new(ast::Local::with_type_hint(hint)),
            None => RcLocal::default(),
        };
        if let Some(bindings) = self.function.local_source_bindings.remove(&(node, stat_index, local_index)) {
            for binding in bindings { local.0.lock().add_source_binding(binding); }
        }
        if let Some(trace) = &mut self.function.provenance {
            trace.definition(&local, register, node, Some((stat_index, local_index)), Vec::new());
        }
        local
    }

    fn write_local(&mut self, node: NodeIndex, local: &RcLocal, new_local: &RcLocal) {
        self.definition_records += 1;
        let register = self.index.slot(local);
        let version = self.index.slot(new_local);
        let recorded = self.recorded.get_mut(version);
        if !*recorded {
            *recorded = true;
            self.all_definitions.get_mut(register).push(new_local.clone());
        }
        self.current_definition.get_mut(register).insert(node, new_local.clone());
    }

    fn add_param_args(
        &mut self,
        node: NodeIndex,
        local: &RcLocal,
        param_local: RcLocal,
    ) -> RcLocal {
        for (source, edge) in self
            .function
            .graph()
            .edges_directed(node, Direction::Incoming)
            .map(|e| (e.source(), e.id()))
            .collect::<Vec<_>>()
        {
            let argument_local = self.find_local(source, local);
            if let Some(trace) = &mut self.function.provenance
                && let Some(record) = trace.definitions.get_mut(&param_local.stable_id()) {
                record.dependencies.push(argument_local.stable_id());
                record.dependencies.sort_unstable();
                record.dependencies.dedup();
            }
            self.function
                .graph_mut()
                .edge_weight_mut(edge)
                .unwrap()
                .arguments
                .push((param_local.clone(), argument_local.into()));
        }
        // TODO: fix lol
        // self.try_remove_trivial_param(node, param_local)
        param_local
    }

    fn try_remove_trivial_param(&mut self, node: NodeIndex, param_local: RcLocal) -> RcLocal {
        let mut same = None;
        let args_in = self.function.edges_to_block(node).map(|(_, e)| {
            &e.arguments
                .iter()
                .find(|(p, _)| p == &param_local)
                .unwrap()
                .1
        });
        for arg in args_in {
            let mut arg = arg.as_local().unwrap();
            while let Some(arg_to) = self.local_map.get(arg) {
                arg = arg_to;
            }

            if Some(&arg) == same.as_ref() || arg == &param_local {
                // unique value or self-reference
                continue;
            }
            if same.is_some() {
                // the param merges at least two values: not trivial
                return param_local;
            }
            same = Some(arg);
        }
        let same = same.unwrap().clone();
        self.local_map.insert(param_local.clone(), same.clone());

        // TODO: optimize
        for node in self.function.graph().node_indices().collect::<Vec<_>>() {
            let mut edges = self
                .function
                .edges_to_block(node)
                .map(|(_, e)| e)
                .peekable();
            if edges
                .peek()
                .map(|e| !e.arguments.is_empty())
                .unwrap_or(false)
            {
                let edges = edges.collect::<Vec<_>>();
                if edges.iter().any(|e| {
                    e.arguments
                        .iter()
                        .any(|(_, a)| a.as_local().unwrap() == &param_local)
                }) {
                    let params_in = edges
                        .into_iter()
                        .map(|e| {
                            e.arguments
                                .iter()
                                .map(|(p, _)| p)
                                .cloned()
                                .collect::<Vec<_>>()
                        })
                        .collect::<Vec<_>>();
                    for mut param in params_in[0].iter() {
                        while let Some(param_to) = self.local_map.get(param) {
                            param = param_to;
                        }

                        if param == &param_local
                            || params_in.iter().any(|e| e.iter().any(|p| p == param))
                        {
                            self.try_remove_trivial_param(node, param.clone());
                        }
                    }
                }
            }
        }

        same
    }

    fn find_local(&mut self, node: NodeIndex, local: &RcLocal) -> RcLocal {
        if let Some(slot) = self.index.find(local)
            && let Some(new_local) = self.current_definition.get(slot).get(&node)
        {
            // This version was already recorded in both definition maps.
            // A read must not pay to reinsert it into both maps on every hit.
            return new_local.clone();
        }
        let res = {
            // search globally
            if !self.sealed_blocks.contains(&node) {
                // TODO: this code is repeated multiple times, create new_local function
                let param_local = self.fresh_phi(node, local);
                self.old_locals.insert(param_local.clone(), local.clone());
                if let Some(upvalues) = self.new_upvalues_in.get_mut(local) {
                    upvalues.insert(param_local.clone());
                }
                self.local_count += 1;
                self.incomplete_params
                    .entry(node)
                    .or_default()
                    .insert(local.clone(), param_local.clone());
                param_local
            } else if let Ok(pred) = self.function.predecessor_blocks(node).exactly_one() {
                self.find_local(pred, local)
            } else {
                let param_local = self.fresh_phi(node, local);
                self.old_locals.insert(param_local.clone(), local.clone());
                if let Some(upvalues) = self.new_upvalues_in.get_mut(local) {
                    upvalues.insert(param_local.clone());
                }
                self.local_count += 1;
                self.write_local(node, local, &param_local);

                self.add_param_args(node, local, param_local)
            }
        };
        // Preserve this insertion even for forwarded or already-seeded
        // definitions. A duplicate HashSet insert may grow its table before
        // checking membership; its iteration order reaches later coalescing.
        self.write_local(node, local, &res);
        res
    }

    fn propagate_copies(&mut self) {
        let _timer = ast::prof::Timer::new(&ast::prof::C_PROPAGATE);
        let _phase = ast::telemetry::Span::new("SSA_PROPAGATE_COPIES");
        // TODO: blocks_mut
        for node in self.function.graph().node_indices().collect::<Vec<_>>() {
            let block = self.function.block_mut(node).unwrap();
            for index in block
                .iter()
                .enumerate()
                .filter_map(|(i, s)| s.as_assign().map(|_| i))
                .collect::<Vec<_>>()
            {
                let block = self.function.block_mut(node).unwrap();
                let assign = block[index].as_assign().unwrap();
                if assign.left.len() == 1
                    && assign.right.len() == 1
                    && let Some(from) = assign.left[0].as_local()
                    && let from_old = &self.old_locals[from]
                    && !self.new_upvalues_in.contains_key(from_old)
                    && !self.upvalues_passed.contains_key(from_old)
                    && let Some(mut to) = assign.right[0].as_local()
                {
                    // TODO: STYLE: this name lol
                    while let Some(to_to) = self.local_map.get(to) {
                        to = to_to;
                    }
                    let to_old = &self.old_locals[to];
                    if !self.new_upvalues_in.contains_key(to_old)
                        && !self.upvalues_passed.contains_key(to_old)
                        && from.source_bindings_compatible(to)
                    {
                        self.local_map.insert(from.clone(), to.clone());
                        block[index] = ast::Empty {}.into();
                    }
                }
            }
            // we check block.ast.len() elsewhere and do `i - ` elsewhere so we need to get rid of empty statements
            // TODO: fix here and elsewhere, see inline.rs
            let block = self.function.block_mut(node).unwrap();
            block.retain(|s| s.as_empty().is_none());
        }
    }

    fn mark_upvalues(&mut self) {
        let _timer = ast::prof::Timer::new(&ast::prof::C_MARK_UPVALUES);
        let _phase = ast::telemetry::Span::new("SSA_MARK_UPVALUES");
        #[cfg(test)]
        if tests::REFERENCE_RENAMING.with(std::cell::Cell::get) {
            self.mark_upvalues_reference();
            return;
        }
        let outgoing_refs = super::close_provenance::record(self.function, &self.old_locals);
        if !outgoing_refs {
            // Incoming cells already contain every version minted by find_local
            // and the definition loop. Open-cell propagation only starts from
            // outgoing Ref captures, so no such site means no passed group.
            // CLOSE removal and certificate clearing still occur on this path.
            ast::telemetry::count("ssa_capture_free_functions", 1);
            ast::telemetry::count("ssa_capture_free_incoming_groups", self.new_upvalues_in.len() as u64);
            for &node in &self.dfs {
                self.function.block_mut(node).unwrap()
                    .retain(|statement| !matches!(statement, ast::Statement::Close(_)));
            }
            return;
        }
        ast::telemetry::count("ssa_open_capture_functions", 1);
        ast::telemetry::count("ssa_open_borrowed_definition_entries", self.old_locals.len() as u64);
        let old_locals = &self.old_locals;
        let incoming = &self.new_upvalues_in;
        let passed = &mut self.upvalues_passed;
        let upvalues_open = UpvaluesOpen::new(self.function, old_locals);
        let mut queries = 0usize;
        let mut inserted = 0usize;
        for &node in &self.dfs {
            if let Some(open) = upvalues_open.open.get(&node).filter(|open| !open.is_empty()) {
                let mut mark = |value: &RcLocal, stat_index: usize| {
                    queries += 1;
                    let old_local = &old_locals[value];
                    let Some(locations) = open.get(old_local).and_then(|ranges| ranges.get(&stat_index)) else {
                        return;
                    };
                    if let Some(group) = incoming.get(old_local) {
                        assert!(group.contains(value));
                    } else {
                        inserted += usize::from(passed.entry(old_local.clone()).or_default()
                            .entry(*locations.first().unwrap()).or_default().insert(value.clone()));
                    }
                };
                // Retain the old sorted/deduplicated parameter order, including
                // hand-built edges, without cloning handles before eligibility.
                let mut params = self.function.edges_to_block(node)
                    .flat_map(|(_, edge)| edge.arguments.iter().map(|(param, _)| param))
                    .collect::<Vec<_>>();
                params.sort();
                params.dedup();
                for param in params { mark(param, 0); }
                for (stat_index, statement) in self.function.block(node).unwrap().iter().enumerate() {
                    statement.visit_local_reads(&mut |value| { mark(value, stat_index); true });
                    statement.visit_local_writes(&mut |value| { mark(value, stat_index); true });
                }
            }
            self.function.block_mut(node).unwrap()
                .retain(|statement| !matches!(statement, ast::Statement::Close(_)));
        }
        // The definitions reaching a loop a cell stays open around belong to
        // that cell; with none before the loop, the parameter starts it.
        for (old_local, locations, version) in &upvalues_open.carried {
            if incoming.contains_key(old_local) {
                continue;
            }
            let version = match version {
                Some(version) => version.clone(),
                None => {
                    let Some(position) = self.original_parameters.iter().position(|param| param == old_local) else {
                        continue;
                    };
                    self.function.parameters[position].clone()
                }
            };
            inserted += usize::from(passed.entry(old_local.clone()).or_default()
                .entry(*locations.first().unwrap()).or_default().insert(version));
        }
        ast::telemetry::count("ssa_open_version_queries", queries as u64);
        ast::telemetry::count("ssa_passed_versions_inserted", inserted as u64);
    }

    #[cfg(test)]
    fn mark_upvalue_version_reference(
        &mut self,
        upvalues_open: &UpvaluesOpen<'_>,
        node: NodeIndex,
        stat_index: usize,
        value: RcLocal,
    ) {
        let old_local = &self.old_locals[&value];
        let Some(open_locations) = upvalues_open
            .open
            .get(&node)
            .and_then(|locals| locals.get(old_local))
            .and_then(|ranges| ranges.get(&stat_index))
        else {
            return;
        };
        if let Some(new_upvalues_in) = self.new_upvalues_in.get_mut(old_local) {
            assert!(new_upvalues_in.contains(&value));
        } else {
            self.upvalues_passed
                .entry(old_local.clone())
                .or_default()
                .entry(*open_locations.first().unwrap())
                .or_default()
                .insert(value);
        }
    }

    #[cfg(test)]
    fn mark_upvalues_reference(&mut self) {
        super::close_provenance::record(self.function, &self.old_locals);
        let old_locals = self.old_locals.clone();
        let upvalues_open = UpvaluesOpen::new(self.function, &old_locals);
        let nodes: Vec<NodeIndex> = self.dfs.iter().copied().collect();
        for node in nodes {
            let has_open = upvalues_open.open.get(&node).is_some_and(|locals| !locals.is_empty());
            #[cfg(test)]
            let has_open = has_open || tests::REFERENCE_RENAMING.with(std::cell::Cell::get);
            if !has_open {
                // No cell can be marked in this block. Most blocks have no
                // reference capture, so avoid cloning every statement's locals
                // solely to perform guaranteed-negative range lookups.
                self.function.block_mut(node).unwrap()
                    .retain(|statement| !matches!(statement, ast::Statement::Close(_)));
                continue;
            }
            // Block parameters are SSA definitions too. If the original local is
            // already an open by-reference cell at block entry, the phi result is
            // another version of that exact cell. Previously only statement values
            // were marked, so nested-loop params lost this provenance and later
            // looked like ordinary snapshots. Collect once from incoming edges
            // (all predecessors carry the same destination params).
            let mut params: Vec<RcLocal> = self
                .function
                .edges_to_block(node)
                .flat_map(|(_, edge)| edge.arguments.iter().map(|(param, _)| param.clone()))
                .collect();
            params.sort();
            params.dedup();
            for param in params {
                self.mark_upvalue_version_reference(&upvalues_open, node, 0, param);
            }

            for stat_index in 0..self.function.block(node).unwrap().len() {
                let statement = self.function.block(node).unwrap().get(stat_index).unwrap();
                let values = statement.values().into_iter().cloned().collect::<Vec<_>>();
                for value in values {
                    self.mark_upvalue_version_reference(&upvalues_open, node, stat_index, value);
                }
            }
            self.function
                .block_mut(node)
                .unwrap()
                .retain(|statement| !matches!(statement, ast::Statement::Close(_)))
        }
    }

    fn read(&mut self, node: NodeIndex, stat_index: usize, read: &mut Vec<RcLocal>) -> usize {
        let _timer = ast::prof::Timer::new(&ast::prof::C_READ);
        #[cfg(test)]
        if tests::REFERENCE_RENAMING.with(std::cell::Cell::get) {
            return self.read_reference(node, stat_index);
        }
        debug_assert!(read.is_empty());
        let statement = self
            .function
            .block_mut(node)
            .unwrap()
            .get_mut(stat_index)
            .unwrap();
        statement.visit_local_reads(&mut |local| {
            read.push(local.clone());
            true
        });
        if read.is_empty() {
            return 0;
        }
        let count = read.len();
        // Preserve lookup/local-creation order, including repeated reads, then
        // rewrite in one traversal. Rebuilding all mutable reads for each slot
        // made wide calls, tables and returns quadratic and allocated per read.
        for local in read.iter_mut() {
            *local = self.find_local(node, local);
        }
        // Drain moves the renamed handles into their slots while retaining the
        // allocation for the next statement in this function.
        let mut renamed = read.drain(..);
        self.function.block_mut(node).unwrap()[stat_index]
            .visit_local_reads_mut(&mut |local| {
                *local = renamed.next().unwrap();
                true
            });
        debug_assert!(renamed.next().is_none());
        count
    }

    #[cfg(test)]
    fn read_reference(&mut self, node: NodeIndex, stat_index: usize) -> usize {
        let read = self.function.block(node).unwrap()[stat_index]
            .values_read().into_iter().cloned().collect::<Vec<_>>();
        let count = read.len();
        let mut map = FxHashMap::default();
        map.reserve(read.len());
        for local in &read {
            let new_local = self.find_local(node, local);
            map.insert(local.clone(), new_local);
        }
        for (local_index, local) in read.into_iter().enumerate() {
            *self.function.block_mut(node).unwrap()[stat_index]
                .values_read_mut()[local_index] = map[&local].clone();
        }
        count
    }

    fn construct(
        mut self,
    ) -> (
        usize,
        Vec<Vec<RcLocal>>,
        Vec<(RcLocal, FxHashSet<RcLocal>)>,
        Vec<FxHashSet<RcLocal>>,
    ) {
        let entry = self.function.entry().unwrap();
        let rename_timer = ast::prof::Timer::new(&ast::prof::C_RENAME);
        let phase = ast::telemetry::Span::new("SSA_RENAME");
        let seals = SealSchedule::new(self.function, &self.dfs);
        let mut read = Vec::new();
        let mut written = Vec::new();
        let mut read_operands = 0usize;
        let mut written_operands = 0usize;
        for i in 0..self.dfs.len() {
            let node = self.dfs[i];
            for stat_index in 0..self.function.block(node).unwrap().len() {
                let statement = self
                    .function
                    .block_mut(node)
                    .unwrap()
                    .get_mut(stat_index)
                    .unwrap();
                if let Some(assign) = statement.as_assign()
                    && assign.left.len() == 1
                    && assign.right.len() == 1
                    && let Some(local) = assign.left[0].as_local().cloned()
                    && assign.right[0].as_closure().is_some()
                {
                    written_operands += 1;
                    let new_local = self.fresh_local(node, stat_index, 0, &local);
                    self.old_locals.insert(new_local.clone(), local.clone());
                    if let Some(upvalues) = self.new_upvalues_in.get_mut(&local) {
                        upvalues.insert(new_local.clone());
                    }
                    self.local_count += 1;
                    self.write_local(node, &local, &new_local);
                    let statement = self
                        .function
                        .block_mut(node)
                        .unwrap()
                        .get_mut(stat_index)
                        .unwrap();
                    let assign = statement.as_assign_mut().unwrap();
                    *assign.left[0].as_local_mut().unwrap() = new_local.clone();
                    // we do read after bc of recursive closures
                    read_operands += self.read(node, stat_index, &mut read);
                } else {
                    #[cfg(not(test))]
                    let reference_writes = false;
                    #[cfg(test)]
                    let reference_writes = tests::REFERENCE_RENAMING.with(std::cell::Cell::get);
                    debug_assert!(written.is_empty());
                    if reference_writes {
                        written = statement.values_written().into_iter().cloned().collect();
                    } else {
                        statement.visit_local_writes(&mut |local| {
                            written.push(local.clone());
                            true
                        });
                    }
                    written_operands += written.len();
                    read_operands += self.read(node, stat_index, &mut read);
                    // write
                    let _write_timer = ast::prof::Timer::new(&ast::prof::C_WRITE);
                    for (local_index, local) in written.iter_mut().enumerate() {
                        let new_local = self.fresh_local(node, stat_index, local_index, local);
                        self.old_locals.insert(new_local.clone(), local.clone());
                        if let Some(upvalues) = self.new_upvalues_in.get_mut(local) {
                            upvalues.insert(new_local.clone());
                        }
                        self.local_count += 1;
                        self.write_local(node, local, &new_local);
                        if reference_writes {
                            *self.function.block_mut(node).unwrap()[stat_index]
                                .values_written_mut()[local_index] = new_local.clone();
                        }
                        *local = new_local;
                    }
                    if !reference_writes && !written.is_empty() {
                        // All source slots were saved before read renaming.
                        // Publish writes once, after creating SSA definitions in
                        // the same order (including duplicate destinations).
                        let mut renamed = written.drain(..);
                        self.function.block_mut(node).unwrap()[stat_index]
                            .visit_local_writes_mut(&mut |destination| {
                                *destination = renamed.next().unwrap();
                                true
                            });
                        debug_assert!(renamed.next().is_none());
                    }
                    written.clear();
                }

                // if !map.is_empty() {
                //     let statement = self
                //         .function
                //         .block_mut(node)
                //         .unwrap()
                //         .get_mut(stat_index)
                //         .unwrap();
                //     statement.traverse_rvalues(&mut |rvalue| {
                //         if let Some(closure) = rvalue.as_closure_mut() {
                //             replace_locals(&mut closure.body, &map)
                //         }
                //     });
                // }
            }
            let _seal_timer = ast::prof::Timer::new(&ast::prof::C_SEAL);
            let mut seal = seals.heads[i];
            while seal != usize::MAX {
                let node = self.dfs[seal];
                if let Some(incomplete_params) = self.incomplete_params.remove(&node) {
                    // Seal in phi creation order: argument order must not depend
                    // on how the locals hash.
                    let mut incomplete_params = incomplete_params.into_iter().collect::<Vec<_>>();
                    incomplete_params.sort_unstable_by_key(|(_, param_local)| param_local.stable_id());
                    for (local, param_local) in incomplete_params {
                        // TODO: this is a bit weird, maybe we should have a upvalue rvalue
                        if !self.new_upvalues_in.contains_key(&local) {
                            self.add_param_args(node, &local, param_local);
                        }
                    }
                }
                self.sealed_blocks.insert(node);
                seal = seals.next[seal];
            }
        }

        // TODO: this is a bit meh, maybe we should have an argument rvalue
        if let Some(mut incomplete_params) = self.incomplete_params.remove(&entry) {
            for param in &mut self.function.parameters {
                let new = incomplete_params.remove(param).unwrap_or_default();
                new.inherit_source_bindings(param);
                *param = new;
            }
        }
        assert!(self.incomplete_params.is_empty());
        if ast::telemetry::enabled() {
            let mut single_block = 0u64;
            let mut multiple_blocks = 0u64;
            let mut retained_versions = 0u64;
            for definitions in self.current_definition.values().filter(|definitions| definitions.len() != 0) {
                single_block += u64::from(matches!(definitions, CurrentDefinitions::One(_, _)));
                multiple_blocks += u64::from(matches!(definitions, CurrentDefinitions::Many(_)));
                retained_versions += definitions.len() as u64;
            }
            ast::telemetry::count("ssa_current_definition_single_block", single_block);
            ast::telemetry::count("ssa_current_definition_multi_block", multiple_blocks);
            ast::telemetry::count("ssa_current_definition_retained_versions", retained_versions);
            // Entries are only inserted or replaced, never removed, so this
            // is also the peak number of version owners in this lookup cache.
            ast::telemetry::count("ssa_current_definition_peak_version_owners", retained_versions);
            // Slot payloads exclude control bytes/allocator rounding. These
            // counters expose the enum's cost as well as avoided inner tables.
            let capacity = self.current_definition.values().count() as u64;
            ast::telemetry::count("ssa_current_definition_outer_slot_bytes", capacity
                * std::mem::size_of::<(RcLocal, CurrentDefinitions)>() as u64);
            ast::telemetry::count("ssa_current_definition_legacy_outer_slot_bytes", capacity
                * std::mem::size_of::<(RcLocal, FxHashMap<NodeIndex, RcLocal>)>() as u64);
        }
        ast::telemetry::count("ssa_read_operands", read_operands as u64);
        ast::telemetry::count("ssa_written_operands", written_operands as u64);
        ast::telemetry::count("ssa_read_scratch_capacity", read.capacity() as u64);
        ast::telemetry::count("ssa_write_scratch_capacity", written.capacity() as u64);
        ast::telemetry::count("ssa_definition_records", self.definition_records as u64);
        drop(read);
        drop(written);
        drop(phase);
        drop(rename_timer);

        // Record original SSA dependencies while lifted statement positions
        // are still valid, before copy propagation removes statements.
        if self.function.provenance.is_some() {
            let dependencies = self.function.blocks().flat_map(|(_, block)| block.iter().flat_map(|statement| {
                let reads = statement.values_read().into_iter().map(RcLocal::stable_id).collect::<Vec<_>>();
                statement.values_written().into_iter().map(move |local| (local.stable_id(), reads.clone()))
            })).collect::<Vec<_>>();
            let trace = self.function.provenance.as_mut().unwrap();
            for (id, dependencies) in dependencies {
                if let Some(definition) = trace.definitions.get_mut(&id) { definition.dependencies = dependencies; }
            }
            crate::provenance::record_selects(self.function, "constructed_ssa");
            crate::provenance::record_values(self.function);
        }

        // TODO: irreducible control flow (see the paper this algorithm is from)
        // TODO: apply_local_map unnecessary number of calls
        self.apply_pending_local_map();

        self.mark_upvalues();
        self.propagate_copies();
        self.apply_pending_local_map();

        // TODO: loop until returns false?
        // During construction the upvalue cell groups are not built yet, so the
        // C4 self-exclusion is disabled here (None) — verbatim original behavior.
        {
            let _timer = ast::prof::Timer::new(&ast::prof::C_REMOVE_PARAMS);
            let _phase = ast::telemetry::Span::new("SSA_CONSTRUCT_REMOVE_PARAMS");
            remove_unnecessary_params(self.function, &mut self.local_map, None, None);
        }
        self.apply_pending_local_map();

        (
            self.local_count,
            self.all_definitions.values().filter(|group| !group.is_empty()).cloned().collect(),
            self.new_upvalues_in.into_iter().collect(),
            self.upvalues_passed
                .into_values()
                .flat_map(|m| m.into_values())
                .collect(),
        )
    }
}

pub fn construct(
    function: &mut Function,
    upvalues_in: &Vec<RcLocal>,
) -> (
    usize,
    Vec<Vec<RcLocal>>,
    Vec<(RcLocal, FxHashSet<RcLocal>)>,
    Vec<FxHashSet<RcLocal>>,
) {
    let setup_timer = ast::prof::Timer::new(&ast::prof::C_SETUP);
    if let Some(trace) = &mut function.provenance { trace.phase = "ssa_construction"; }
    for parameter in &function.parameters { parameter.0.lock().4.parameter = true; }
    // if entry has predecessors, this might risk it never being incomplete
    // resulting in broken params
    // TODO: verify ^ and insert temporary entry that's removed if there is no block params (if its an issue)
    assert!(function
        .predecessor_blocks(function.entry().unwrap())
        .next()
        .is_none());
    let mut new_upvalues_in = IndexMap::with_capacity_and_hasher(upvalues_in.len(), Default::default());
    for upvalue in upvalues_in {
        new_upvalues_in.insert(upvalue.clone(), FxHashSet::default());
    }

    let dfs = Dfs::new(function.graph(), function.entry().unwrap())
        .iter(function.graph())
        .collect::<DfsOrder>();

    // remove all nodes that will never execute
    for node in function.blocks().map(|(n, _)| n).collect::<Vec<_>>() {
        if !dfs.contains(&node) {
            function.remove_block(node);
        }
    }
    let node_count = function.graph().node_count();
    drop(setup_timer);
    // Lookup-only tables (never iterated for output): size them for about
    // one definition per statement instead of growing through rehashes.
    let statements = function.blocks().map(|(_, block)| block.len()).sum::<usize>();
    let index = function.local_index();
    let original_parameters = function.parameters.clone();
    SsaConstructor {
        function,
        dfs,
        incomplete_params: FxHashMap::with_capacity_and_hasher(node_count, Default::default()),
        sealed_blocks: FxHashSet::with_capacity_and_hasher(node_count, Default::default()),
        index,
        current_definition: ast::dense::LocalVec::new(CurrentDefinitions::default()),
        all_definitions: ast::dense::LocalVec::new(Vec::new()),
        recorded: ast::dense::LocalVec::new(false),
        old_locals: FxHashMap::with_capacity_and_hasher(statements, Default::default()),
        local_count: 0,
        local_map: FxHashMap::default(),
        new_upvalues_in,
        upvalues_passed: FxHashMap::default(),
        definition_records: 0,
        original_parameters,
    }
    .construct()
}

