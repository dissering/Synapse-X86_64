//! A conservative, source-shaped CFG structurer.
//!
//! The regular matcher is intentionally permissive because it is useful for
//! partially reduced graphs.  This pass is the opposite: it never mutates the
//! CFG and only returns an AST after proving that all reachable blocks have a
//! unique source-level owner.  Any uncertainty returns `None`, leaving the
//! existing structurer and its semantics-preserving dispatcher as fallbacks.

use ast::{
    Assign, Binary, Block, GenericFor, If, LValue, Literal, LocalRw, RValue, RcLocal, Reduce,
    Statement, Traverse, Unary, UnaryOperation,
};
use cfg::block::{BlockEdge, BranchType};
use cfg::function::Function;
use itertools::Itertools;
use petgraph::{
    algo::dominators::simple_fast,
    stable_graph::{EdgeIndex, NodeIndex},
    visit::{EdgeRef, NodeIndexable},
};
use rustc_hash::{FxHashMap, FxHashSet};
use std::{cell::OnceCell, fmt};

/// A proof obligation whose failure makes it unsafe to try a weaker
/// source-shaping matcher on the same CFG.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum UnsafeStructureReason {
    CapturedCellReorder,
    CapturedLoopResultRef,
    LiveBranchRewrite,
    ForInitSuffixOrder,
    ForOriginMissing,
    ForOriginMismatch,
    ForOriginDuplicate,
    ForOriginPrepKindUnsupported,
    ForProtocolEdgeTransfer,
    ForInitEdgeTransferOrder,
    UnmodeledClose,
    UnmodeledControl,
}

impl fmt::Display for UnsafeStructureReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            Self::CapturedCellReorder => "captured-cell reorder across iterator preparation",
            Self::CapturedLoopResultRef => {
                "loop result is captured by reference without a proven iteration cell"
            }
            Self::LiveBranchRewrite => "live branch rewrite across a conditional join",
            Self::ForInitSuffixOrder => "observable FORGPREP suffix reorder",
            Self::ForOriginMissing => "generic-for provenance is missing",
            Self::ForOriginMismatch => "generic-for prep/step provenance mismatch",
            Self::ForOriginDuplicate => "duplicate generic-for provenance identity",
            Self::ForOriginPrepKindUnsupported => {
                "generic-for fast-path prep kind is not source-proven"
            }
            Self::ForProtocolEdgeTransfer => {
                "generic-for edge transfer touches hidden iterator protocol"
            }
            Self::ForInitEdgeTransferOrder => {
                "generic-for init edge transfer cannot preserve iterator evaluation order"
            }
            Self::UnmodeledClose => "explicit close event has no source-level representation",
            Self::UnmodeledControl => "VM loop marker has no source-level representation",
        };
        f.write_str(name)
    }
}

/// Result of the proof-driven source-like structurer.  `Unsupported` means
/// this pass has no representation for the graph; `Unsafe` means it found a
/// concrete semantic obstruction that weaker matchers must not bypass.
#[derive(Debug)]
pub enum StructureAttempt {
    Structured(Block),
    Unsupported,
    Unsafe(UnsafeStructureReason),
}

#[derive(Clone)]
struct LoopInfo {
    header: NodeIndex,
    init: NodeIndex,
    body_entry: NodeIndex,
    normal_exit: NodeIndex,
    join: NodeIndex,
    nodes: FxHashSet<NodeIndex>,
    res_locals: Vec<RcLocal>,
    right: Vec<RValue>,
    origin: Option<ast::ForOrigin>,
    while_condition: Option<RValue>,
    /// A natural cycle without a separate header test. The complete header
    /// belongs inside `while true`; a join equal to the header means no exit.
    whole_header: bool,
    /// Numeric-for loops do not carry the generic iterator provenance or
    /// result tuple.  Keep their semantic operands alongside the common
    /// region ownership so nested numeric loops can use the same path/exit
    /// machinery as generic-for loops.
    numeric: Option<NumericLoopInfo>,
}

#[derive(Clone)]
struct NumericLoopInfo {
    initial_counter: RcLocal,
    counter: RcLocal,
    initial: RValue,
    limit: RValue,
    step: RValue,
}

/// Live-in/live-out sets of the reachable blocks, per local on its first
/// query: a block × local matrix is quadratic in a long function.
///
/// * LiveIn(B) = uses(B) ⋃ [LiveOut(B) ∖ defs(B)], with `uses` the reads
///   before any write in the block;
/// * LiveOut(B) = ⋃ over each edge B → T of [LiveIn(T) ∖ dests(edge)] ⋃
///   sources(edge), the edge's arguments being one parallel copy.
struct Liveness {
    ids: FxHashMap<u64, u32>,
    slot: FxHashMap<NodeIndex, usize>,
    /// Per slot, its reachable incoming edges: (source slot, edge).
    incoming: Vec<Vec<(usize, usize)>>,
    /// `(local, slot)` facts sorted by local: upward-exposed reads, writes and
    /// the reads of the arguments a block passes on; `(local, edge)` for the
    /// locals an edge assigns.
    uses: Vec<(u32, u32)>,
    defs: Vec<(u32, u32)>,
    sources: Vec<(u32, u32)>,
    destinations: Vec<(u32, u32)>,
    /// Per local, the ascending slots it is live into and out of.
    rows: Vec<OnceCell<(Box<[u32]>, Box<[u32]>)>>,
    scratch: std::cell::RefCell<LivenessScratch>,
}

/// Per slot (or edge), the last local (plus one) found there: no clearing
/// between locals.
struct LivenessScratch {
    defined: Vec<u32>,
    assigned: Vec<u32>,
    entered: Vec<u32>,
    exited: Vec<u32>,
    work: Vec<usize>,
}

/// The slots (or edges) of `local`'s facts.
fn local_facts(facts: &[(u32, u32)], local: u32) -> impl Iterator<Item = usize> + '_ {
    facts[facts.partition_point(|&(id, _)| id < local)..].iter()
        .take_while(move |&&(id, _)| id == local)
        .map(|&(_, at)| at as usize)
}

impl Liveness {
    fn contains(&self, node: NodeIndex, local: &RcLocal, out: bool) -> bool {
        let (Some(&slot), Some(&id)) = (self.slot.get(&node), self.ids.get(&local.stable_id())) else {
            return false;
        };
        let (live_in, live_out) = self.rows[id as usize].get_or_init(|| self.walk(id));
        if out { live_out } else { live_in }.binary_search(&(slot as u32)).is_ok()
    }

    fn live_in(&self, node: NodeIndex, local: &RcLocal) -> bool {
        self.contains(node, local, false)
    }

    #[cfg(test)]
    fn live_out(&self, node: NodeIndex, local: &RcLocal) -> bool {
        self.contains(node, local, true)
    }

    /// The blocks `local` is live into and out of: back from its reads to its
    /// writes, not across an edge assigning it.
    fn walk(&self, local: u32) -> (Box<[u32]>, Box<[u32]>) {
        let mut scratch = self.scratch.borrow_mut();
        let LivenessScratch { defined, assigned, entered, exited, work } = &mut *scratch;
        let mark = local + 1;
        for slot in local_facts(&self.defs, local) {
            defined[slot] = mark;
        }
        for edge in local_facts(&self.destinations, local) {
            assigned[edge] = mark;
        }
        let (mut live_in, mut live_out) = (Vec::new(), Vec::new());
        let mut exit = |slot: usize, work: &mut Vec<usize>| {
            if exited[slot] != mark {
                exited[slot] = mark;
                live_out.push(slot as u32);
                if defined[slot] != mark {
                    work.push(slot);
                }
            }
        };
        for slot in local_facts(&self.sources, local) {
            exit(slot, work);
        }
        work.extend(local_facts(&self.uses, local));
        while let Some(slot) = work.pop() {
            if entered[slot] == mark {
                continue;
            }
            entered[slot] = mark;
            live_in.push(slot as u32);
            for &(source, edge) in &self.incoming[slot] {
                if assigned[edge] != mark {
                    exit(source, work);
                }
            }
        }
        live_in.sort_unstable();
        live_out.sort_unstable();
        (live_in.into(), live_out.into())
    }
}

struct Analysis {
    reachable: FxHashSet<NodeIndex>,
    nodes: Vec<NodeIndex>,
    post_dominators: PostDominators,
    // Whole-CFG fixed point is needed only for differing loop-export maps.
    liveness: OnceCell<Liveness>,
    loops_by_init: FxHashMap<NodeIndex, LoopInfo>,
    loops_by_header: FxHashMap<NodeIndex, LoopInfo>,
    numeric_loops_by_init: FxHashMap<NodeIndex, LoopInfo>,
    numeric_loops_by_header: FxHashMap<NodeIndex, LoopInfo>,
    while_loops_by_header: FxHashMap<NodeIndex, LoopInfo>,
    // Built only if exhaustion-path proof asks about a copied nil value.
    nil_definitions: OnceCell<FxHashMap<RcLocal, Option<NodeIndex>>>,
    proof_census: OnceCell<ProofCensus>,
    dominators: DominanceIndex,
}

const PROOF_READ: u8 = 1;
const PROOF_WRITE: u8 = 2;
const PROOF_CAPTURE: u8 = 4;
const PROOF_REF_CAPTURE: u8 = 8;

#[derive(Clone, Copy)]
enum ProofSite {
    Statement(NodeIndex, usize),
    Edge(NodeIndex, EdgeIndex, usize),
}

impl ProofSite {
    fn node(self) -> NodeIndex {
        match self { Self::Statement(node, _) | Self::Edge(node, _, _) => node }
    }
}

/// Only the outer CFG's owned values are immutable. Descendant closure and
/// structured-block bodies may be published through Arc<Mutex<_>> by another
/// function worker, so their capture answers are deliberately never cached.
#[derive(Default)]
struct ProofCensus {
    reads: FxHashMap<u64, Vec<NodeIndex>>,
    writes: FxHashMap<u64, Vec<NodeIndex>>,
    captures: FxHashMap<u64, Vec<NodeIndex>>,
    ref_captures: FxHashMap<u64, Vec<NodeIndex>>,
    dynamic_captures: Vec<ProofSite>,
    dynamic_nodes: Vec<NodeIndex>,
}

impl ProofCensus {
    fn record_node(index: &mut FxHashMap<u64, Vec<NodeIndex>>, local: u64, node: NodeIndex) {
        let nodes = index.entry(local).or_default();
        // Analysis visits nodes in index order; repeated reads within a block
        // need only one node for these boolean membership queries.
        if nodes.last() != Some(&node) { nodes.push(node); }
    }

    fn record_dynamic(&mut self, site: ProofSite) {
        self.dynamic_captures.push(site);
        if self.dynamic_nodes.last() != Some(&site.node()) { self.dynamic_nodes.push(site.node()); }
    }

    fn record_closure(&mut self, site: ProofSite, closure: &ast::Closure) {
        for upvalue in &closure.upvalues {
            let (local, by_ref) = match upvalue {
                ast::Upvalue::Copy(local) => (local, false),
                ast::Upvalue::Ref(local) => (local, true),
            };
            Self::record_node(&mut self.captures, local.stable_id(), site.node());
            if by_ref {
                Self::record_node(&mut self.ref_captures, local.stable_id(), site.node());
            }
        }
    }

    fn new(function: &Function, nodes: &[NodeIndex]) -> Self {
        let mut census = Self::default();
        for &node in nodes {
            if let Some(block) = function.block(node) {
                for (index, statement) in block.iter().enumerate() {
                    let site = ProofSite::Statement(node, index);
                    statement.visit_local_reads(&mut |local| {
                        Self::record_node(&mut census.reads, local.stable_id(), node);
                        true
                    });
                    for local in statement.values_written() {
                        Self::record_node(&mut census.writes, local.stable_id(), node);
                    }
                    let mut dynamic = matches!(statement, Statement::If(_) | Statement::While(_)
                        | Statement::Repeat(_) | Statement::NumericFor(_) | Statement::GenericFor(_));
                    statement.traverse_rvalues_ref(&mut |value| {
                        if let RValue::Closure(closure) = value {
                            census.record_closure(site, closure);
                            dynamic = true;
                        }
                    });
                    if dynamic { census.record_dynamic(site); }
                }
            }
            for edge in function.edges(node) {
                for (index, (destination, value)) in edge.weight().arguments.iter().enumerate() {
                    let site = ProofSite::Edge(node, edge.id(), index);
                    Self::record_node(&mut census.writes, destination.stable_id(), node);
                    value.visit_local_reads(&mut |local| {
                        Self::record_node(&mut census.reads, local.stable_id(), node);
                        true
                    });
                    let mut dynamic = false;
                    let mut visit = |value: &RValue| {
                        if let RValue::Closure(closure) = value {
                            census.record_closure(site, closure);
                            dynamic = true;
                        }
                    };
                    visit(value);
                    value.traverse_rvalues_ref(&mut visit);
                    if dynamic { census.record_dynamic(site); }
                }
            }
        }
        census
    }

    fn nodes(&self, locals: impl IntoIterator<Item = u64>, access: u8) -> Vec<NodeIndex> {
        let mut nodes = Vec::new();
        let mut queried = false;
        for local in locals {
            queried = true;
            for (bit, index) in [(PROOF_READ, &self.reads), (PROOF_WRITE, &self.writes),
                (PROOF_CAPTURE, &self.captures), (PROOF_REF_CAPTURE, &self.ref_captures)] {
                if access & bit != 0 {
                    if let Some(sites) = index.get(&local) {
                        nodes.extend(sites.iter().copied());
                    }
                }
            }
        }
        if queried && access & (PROOF_CAPTURE | PROOF_REF_CAPTURE) != 0 {
            nodes.extend(self.dynamic_nodes.iter().copied());
        }
        // Used only to narrow boolean membership searches, never to allocate
        // exports or select an owner. Preserve Analysis's original node order.
        nodes.sort_unstable_by_key(|node| node.index());
        nodes.dedup();
        nodes
    }
}


/// Dominance is an ancestor query in the immediate-dominator tree. Walking
/// the parents for every CFG edge is quadratic even on an acyclic chain.
/// Half-open DFS intervals answer the same query in constant time. Missing
/// nodes (unreachable nodes and holes in StableDiGraph) never dominate a node.
struct DominanceIndex {
    intervals: Vec<Option<(usize, usize)>>,
}

impl DominanceIndex {
    fn new(function: &Function, entry: NodeIndex) -> Self {
        let tree = cfg::dominators::Dominators::new(function.graph(), entry);
        let mut children = vec![Vec::new(); function.graph().node_bound()];
        for node in function.graph().node_indices() {
            if let Some(parent) = tree.immediate_dominator(node) {
                children[parent.index()].push(node);
            }
        }
        let mut intervals: Vec<Option<(usize, usize)>> = vec![None; children.len()];
        let mut stack = vec![(entry, false)];
        let mut clock = 0;
        while let Some((node, exiting)) = stack.pop() {
            if exiting {
                intervals[node.index()].as_mut().unwrap().1 = clock;
            } else {
                intervals[node.index()] = Some((clock, 0));
                clock += 1;
                stack.push((node, true));
                stack.extend(children[node.index()].iter().map(|&child| (child, false)));
            }
        }
        Self { intervals }
    }

    fn dominates(&self, ancestor: NodeIndex, node: NodeIndex) -> bool {
        match (
            self.intervals.get(ancestor.index()).copied().flatten(),
            self.intervals.get(node.index()).copied().flatten(),
        ) {
            (Some((start, end)), Some((point, _))) => start <= point && point < end,
            _ => false,
        }
    }
}


/// Immediate post-dominators of nodes whose paths cannot enter a closed,
/// non-terminating component. A virtual exit joins the real terminal blocks.
/// This preserves the previous fail-closed semantics without V squared sets.
struct PostDominators {
    parent: FxHashMap<NodeIndex, Option<NodeIndex>>,
    depth: FxHashMap<NodeIndex, usize>,
}

impl PostDominators {
    fn new(function: &Function, nodes: &[NodeIndex], reachable: &FxHashSet<NodeIndex>) -> Self {
        let terminals = nodes.iter().copied().filter(|node|
            !function.successor_blocks(*node).any(|next| reachable.contains(&next))).collect_vec();
        let mut reaches_exit = FxHashSet::default();
        let mut work = terminals.clone();
        while let Some(node) = work.pop() {
            if reaches_exit.insert(node) {
                work.extend(function.predecessor_blocks(node).filter(|prev| reachable.contains(prev)));
            }
        }
        // The old dataflow solution propagates an empty set through any edge
        // to a node that cannot reach an exit. Do that once before computing
        // the tree, rather than silently ignoring divergent successor paths.
        let mut divergent = FxHashSet::default();
        work.extend(nodes.iter().copied().filter(|node| !reaches_exit.contains(node)));
        while let Some(node) = work.pop() {
            if divergent.insert(node) {
                work.extend(function.predecessor_blocks(node).filter(|prev| reachable.contains(prev)));
            }
        }
        // Immediate dominators are unique, so a dense graph with a virtual
        // exit (`None`) yields exactly the tree of the former hashed graph.
        let mut reverse = petgraph::Graph::<Option<NodeIndex>, ()>::new();
        let mut index = FxHashMap::<Option<NodeIndex>, petgraph::graph::NodeIndex>::default();
        let mut vertex = |graph: &mut petgraph::Graph<Option<NodeIndex>, ()>, node: Option<NodeIndex>| {
            *index.entry(node).or_insert_with(|| graph.add_node(node))
        };
        let exit = vertex(&mut reverse, None);
        for &node in nodes.iter().filter(|node| !divergent.contains(node)) {
            let target = vertex(&mut reverse, Some(node));
            for next in function.successor_blocks(node).filter(|next| reachable.contains(next)) {
                let source = vertex(&mut reverse, Some(next));
                reverse.add_edge(source, target, ());
            }
        }
        for node in terminals {
            let target = vertex(&mut reverse, Some(node));
            reverse.add_edge(exit, target, ());
        }
        let tree = simple_fast(&reverse, exit);
        let mut parent = FxHashMap::default();
        let mut children = FxHashMap::<Option<NodeIndex>, Vec<NodeIndex>>::default();
        for &node in nodes {
            if let Some(above) = index.get(&Some(node)).and_then(|&vertex| tree.immediate_dominator(vertex)) {
                let above = reverse[above];
                parent.insert(node, above);
                children.entry(above).or_default().push(node);
            }
        }
        let mut depth = FxHashMap::default();
        let mut stack = vec![(None, 0)];
        while let Some((node, level)) = stack.pop() {
            if let Some(node) = node { depth.insert(node, level); }
            if let Some(below) = children.get(&node) {
                stack.extend(below.iter().map(|&child| (Some(child), level + 1)));
            }
        }
        Self { parent, depth }
    }

    fn common(&self, mut a: NodeIndex, mut b: NodeIndex) -> Option<NodeIndex> {
        let mut da = *self.depth.get(&a)?;
        let mut db = *self.depth.get(&b)?;
        while a != b {
            if da >= db { a = self.parent[&a]?; da -= 1; }
            else { b = self.parent[&b]?; db -= 1; }
        }
        Some(a)
    }
}


fn collect_closure_captures(
    closure: &ast::Closure,
    captured: &mut FxHashSet<RcLocal>,
    seen_closures: &mut FxHashSet<usize>,
) {
    // The same function body may be shared by multiple closure sites while
    // each site carries a distinct upvalue vector.  Account for this
    // occurrence's captures before using the body identity as a recursion
    // guard.
    captured.extend(closure.upvalues.iter().map(|upvalue| match upvalue {
        ast::Upvalue::Copy(local) | ast::Upvalue::Ref(local) => local.clone(),
    }));
    let identity = closure.function.0.as_ptr() as usize;
    if !seen_closures.insert(identity) {
        return;
    }
    let function = closure.function.lock();
    let body = &function.body;
    collect_block_captures_with_seen(&body, captured, seen_closures);
}

fn collect_block_captures_with_seen(
    block: &Block,
    captured: &mut FxHashSet<RcLocal>,
    seen_closures: &mut FxHashSet<usize>,
) {
    for statement in block.iter() {
        collect_statement_captures_with_seen(statement, captured, seen_closures);
    }
}

fn collect_rvalue_captures(value: &RValue, captured: &mut FxHashSet<RcLocal>) {
    let mut seen_closures = FxHashSet::default();
    collect_rvalue_captures_with_seen(value, captured, &mut seen_closures);
}

fn collect_rvalue_captures_with_seen(
    value: &RValue,
    captured: &mut FxHashSet<RcLocal>,
    seen_closures: &mut FxHashSet<usize>,
) {
    // The traversal visits nested expressions but not the root value.
    if let RValue::Closure(closure) = value {
        collect_closure_captures(closure, captured, seen_closures);
    }
    value.traverse_rvalues_ref(&mut |nested| {
        if let RValue::Closure(closure) = nested {
            collect_closure_captures(closure, captured, seen_closures);
        }
    });
}

fn collect_statement_captures(statement: &Statement, captured: &mut FxHashSet<RcLocal>) {
    let mut seen_closures = FxHashSet::default();
    collect_statement_captures_with_seen(statement, captured, &mut seen_closures);
}

fn collect_statement_captures_with_seen(
    statement: &Statement,
    captured: &mut FxHashSet<RcLocal>,
    seen_closures: &mut FxHashSet<usize>,
) {
    statement.traverse_rvalues_ref(&mut |value| {
        if let RValue::Closure(closure) = value {
            collect_closure_captures(closure, captured, seen_closures);
        }
    });
    match statement {
        // `Traverse` intentionally stops at structured statement bodies, so
        // inspect those blocks explicitly to find closures hidden behind an
        // `If`, loop, or already-structured generic-for node.
        Statement::If(node) => {
            collect_block_captures_with_seen(&node.then_block.lock(), captured, seen_closures);
            collect_block_captures_with_seen(&node.else_block.lock(), captured, seen_closures);
        }
        Statement::While(node) => {
            collect_block_captures_with_seen(&node.block.lock(), captured, seen_closures);
        }
        Statement::Repeat(node) => {
            collect_block_captures_with_seen(&node.block.lock(), captured, seen_closures);
        }
        Statement::NumericFor(node) => {
            collect_block_captures_with_seen(&node.block.lock(), captured, seen_closures);
        }
        Statement::GenericFor(node) => {
            collect_block_captures_with_seen(&node.block.lock(), captured, seen_closures);
        }
        _ => {}
    }
}

fn block_has_rewritten_closure(block: &Block, rewrite: &FxHashMap<RcLocal, RcLocal>) -> bool {
    !rewrite.is_empty() && block.iter().any(|statement|
        CaptureQuery::new(false, &|local| rewrite.contains_key(local)).statement(statement))
}

fn statement_captures_any(statement: &Statement, locals: &[RcLocal]) -> bool {
    !locals.is_empty() && CaptureQuery::new(false, &|local| locals.contains(local)).statement(statement)
}

fn rvalue_captures_any(value: &RValue, locals: &[RcLocal]) -> bool {
    !locals.is_empty() && CaptureQuery::new(false, &|local| locals.contains(local)).expression(value)
}

fn collect_closure_ref_captures(
    closure: &ast::Closure,
    captured: &mut FxHashSet<RcLocal>,
    seen_closures: &mut FxHashSet<usize>,
) {
    captured.extend(closure.upvalues.iter().filter_map(|upvalue| match upvalue {
        ast::Upvalue::Ref(local) => Some(local.clone()),
        ast::Upvalue::Copy(_) => None,
    }));
    let identity = closure.function.0.as_ptr() as usize;
    if !seen_closures.insert(identity) {
        return;
    }
    let function = closure.function.lock();
    let body = &function.body;
    collect_block_ref_captures_with_seen(&body, captured, seen_closures);
}

fn collect_block_ref_captures_with_seen(
    block: &Block,
    captured: &mut FxHashSet<RcLocal>,
    seen_closures: &mut FxHashSet<usize>,
) {
    for statement in block.iter() {
        collect_statement_ref_captures_with_seen(statement, captured, seen_closures);
    }
}

fn collect_statement_ref_captures_with_seen(
    statement: &Statement,
    captured: &mut FxHashSet<RcLocal>,
    seen_closures: &mut FxHashSet<usize>,
) {
    statement.traverse_rvalues_ref(&mut |value| {
        if let RValue::Closure(closure) = value {
            collect_closure_ref_captures(closure, captured, seen_closures);
        }
    });
    match statement {
        Statement::If(node) => {
            collect_block_ref_captures_with_seen(&node.then_block.lock(), captured, seen_closures);
            collect_block_ref_captures_with_seen(&node.else_block.lock(), captured, seen_closures);
        }
        Statement::While(node) => {
            collect_block_ref_captures_with_seen(&node.block.lock(), captured, seen_closures);
        }
        Statement::Repeat(node) => {
            collect_block_ref_captures_with_seen(&node.block.lock(), captured, seen_closures);
        }
        Statement::NumericFor(node) => {
            collect_block_ref_captures_with_seen(&node.block.lock(), captured, seen_closures);
        }
        Statement::GenericFor(node) => {
            collect_block_ref_captures_with_seen(&node.block.lock(), captured, seen_closures);
        }
        _ => {}
    }
}

fn collect_rvalue_ref_captures(value: &RValue, captured: &mut FxHashSet<RcLocal>) {
    let mut seen_closures = FxHashSet::default();
    if let RValue::Closure(closure) = value {
        collect_closure_ref_captures(closure, captured, &mut seen_closures);
    }
    value.traverse_rvalues_ref(&mut |nested| {
        if let RValue::Closure(closure) = nested {
            collect_closure_ref_captures(closure, captured, &mut seen_closures);
        }
    });
}

fn statement_has_ref_capture_of(statement: &Statement, locals: &[RcLocal]) -> bool {
    !locals.is_empty() && CaptureQuery::new(true, &|local| locals.contains(local)).statement(statement)
}

fn rvalue_has_ref_capture_of(value: &RValue, locals: &[RcLocal]) -> bool {
    !locals.is_empty() && CaptureQuery::new(true, &|local| locals.contains(local)).expression(value)
}

/// Boolean queries do not need an owning set of every captured local. Keep body
/// observations scoped to this call: another worker may publish a descendant
/// between calls. In particular, check every site's upvalues before deduplicating
/// its shared body, exactly like the collectors above.
struct CaptureQuery<'a> {
    ref_only: bool,
    matches: &'a dyn Fn(&RcLocal) -> bool,
    seen_closures: FxHashSet<usize>,
}

impl<'a> CaptureQuery<'a> {
    fn new(ref_only: bool, matches: &'a dyn Fn(&RcLocal) -> bool) -> Self {
        Self { ref_only, matches, seen_closures: FxHashSet::default() }
    }

    fn closure(&mut self, closure: &ast::Closure) -> bool {
        if closure.upvalues.iter().any(|upvalue| match upvalue {
            ast::Upvalue::Ref(local) => (self.matches)(local),
            ast::Upvalue::Copy(local) => !self.ref_only && (self.matches)(local),
        }) { return true; }
        if !self.seen_closures.insert(closure.function.0.as_ptr() as usize) { return false; }
        self.block(&closure.function.lock().body)
    }

    fn nested(&mut self, owner: &impl Traverse) -> bool {
        !owner.visit_lvalues(&mut |value| !self.nested(value))
            || !owner.visit_rvalues(&mut |value| !self.expression(value))
    }

    fn expression(&mut self, value: &RValue) -> bool {
        if let RValue::Closure(closure) = value && self.closure(closure) { return true; }
        self.nested(value)
    }

    fn block(&mut self, block: &Block) -> bool {
        block.iter().any(|statement| self.statement(statement))
    }

    fn statement(&mut self, statement: &Statement) -> bool {
        if self.nested(statement) { return true; }
        match statement {
            Statement::If(node) => self.block(&node.then_block.lock()) || self.block(&node.else_block.lock()),
            Statement::While(node) => self.block(&node.block.lock()),
            Statement::Repeat(node) => self.block(&node.block.lock()),
            Statement::NumericFor(node) => self.block(&node.block.lock()),
            Statement::GenericFor(node) => self.block(&node.block.lock()),
            _ => false,
        }
    }
}


fn closure_contains_close(closure: &ast::Closure, seen_closures: &mut FxHashSet<usize>) -> bool {
    let identity = closure.function.0.as_ptr() as usize;
    if !seen_closures.insert(identity) {
        return false;
    }
    let function = closure.function.lock();
    let body = &function.body;
    block_contains_close_with_seen(&body, seen_closures)
}

fn block_contains_close(block: &Block) -> bool {
    block_contains_close_with_seen(block, &mut FxHashSet::default())
}

fn rvalue_contains_close(value: &RValue) -> bool {
    let mut seen_closures = FxHashSet::default();
    rvalue_contains_close_with_seen(value, &mut seen_closures)
}

fn rvalue_contains_close_with_seen(value: &RValue, seen_closures: &mut FxHashSet<usize>) -> bool {
    if let RValue::Closure(closure) = value {
        if closure_contains_close(closure, seen_closures) {
            return true;
        }
    }
    let mut nested_close = false;
    value.traverse_rvalues_ref(&mut |nested| {
        if !nested_close {
            if let RValue::Closure(closure) = nested {
                nested_close = closure_contains_close(closure, seen_closures);
            }
        }
    });
    nested_close
}

fn block_contains_close_with_seen(block: &Block, seen_closures: &mut FxHashSet<usize>) -> bool {
    block
        .iter()
        .any(|statement| statement_contains_close_with_seen(statement, seen_closures))
}

fn statement_contains_close_with_seen(
    statement: &Statement,
    seen_closures: &mut FxHashSet<usize>,
) -> bool {
    if matches!(statement, Statement::Close(_)) {
        return true;
    }
    let mut nested_close = false;
    statement.traverse_rvalues_ref(&mut |value| {
        if !nested_close {
            if let RValue::Closure(closure) = value {
                nested_close = closure_contains_close(closure, seen_closures);
            }
        }
    });
    if nested_close {
        return true;
    }
    match statement {
        Statement::If(node) => {
            block_contains_close_with_seen(&node.then_block.lock(), seen_closures)
                || block_contains_close_with_seen(&node.else_block.lock(), seen_closures)
        }
        Statement::While(node) => block_contains_close_with_seen(&node.block.lock(), seen_closures),
        Statement::Repeat(node) => {
            block_contains_close_with_seen(&node.block.lock(), seen_closures)
        }
        Statement::NumericFor(node) => {
            block_contains_close_with_seen(&node.block.lock(), seen_closures)
        }
        Statement::GenericFor(node) => {
            block_contains_close_with_seen(&node.block.lock(), seen_closures)
        }
        _ => false,
    }
}

fn closure_contains_unlowered_control(
    closure: &ast::Closure,
    seen_closures: &mut FxHashSet<usize>,
) -> bool {
    let identity = closure.function.0.as_ptr() as usize;
    if !seen_closures.insert(identity) {
        return false;
    }
    let function = closure.function.lock();
    let body = &function.body;
    block_contains_unlowered_control_with_seen(&body, seen_closures)
}

pub(crate) fn rvalue_contains_unlowered_control(value: &RValue) -> bool {
    let mut seen_closures = FxHashSet::default();
    rvalue_contains_unlowered_control_with_seen(value, &mut seen_closures)
}

fn rvalue_contains_unlowered_control_with_seen(
    value: &RValue,
    seen_closures: &mut FxHashSet<usize>,
) -> bool {
    if let RValue::Closure(closure) = value {
        if closure_contains_unlowered_control(closure, seen_closures) {
            return true;
        }
    }
    let mut nested_control = false;
    value.traverse_rvalues_ref(&mut |nested| {
        if !nested_control {
            if let RValue::Closure(closure) = nested {
                nested_control = closure_contains_unlowered_control(closure, seen_closures);
            }
        }
    });
    nested_control
}

fn block_contains_unlowered_control_with_seen(
    block: &Block,
    seen_closures: &mut FxHashSet<usize>,
) -> bool {
    block
        .iter()
        .any(|statement| statement_contains_unlowered_control_with_seen(statement, seen_closures))
}

/// Recursively detect VM loop markers in an arbitrary AST block.  This is
/// shared with the certified fallback, which must reject markers hidden in
/// closure bodies and edge expressions just as the source-like preflight does.
pub(crate) fn block_contains_unlowered_control(block: &Block) -> bool {
    let mut seen_closures = FxHashSet::default();
    block_contains_unlowered_control_with_seen(block, &mut seen_closures)
}

fn statement_contains_unlowered_control_with_seen(
    statement: &Statement,
    seen_closures: &mut FxHashSet<usize>,
) -> bool {
    statement_contains_unlowered_control_with_seen_mode(statement, seen_closures, true)
}

fn statement_contains_unlowered_control_with_seen_mode(
    statement: &Statement,
    seen_closures: &mut FxHashSet<usize>,
    include_root_marker: bool,
) -> bool {
    let is_root_marker = matches!(
        statement,
        Statement::NumForInit(_)
            | Statement::NumForNext(_)
            | Statement::GenericForInit(_)
            | Statement::GenericForNext(_)
    );
    // Even when the marker itself is consumed by the outer CFG pass, its RHS
    // may contain a closure.  Scan nested values before applying the
    // root-marker exception so hidden protocol markers cannot bypass the
    // preflight.
    let mut nested_control = false;
    statement.traverse_rvalues_ref(&mut |value| {
        if !nested_control {
            if let RValue::Closure(closure) = value {
                nested_control = closure_contains_unlowered_control(closure, seen_closures);
            }
        }
    });
    if nested_control || (include_root_marker && is_root_marker) {
        return true;
    }
    match statement {
        Statement::If(node) => {
            block_contains_unlowered_control_with_seen(&node.then_block.lock(), seen_closures)
                || block_contains_unlowered_control_with_seen(
                    &node.else_block.lock(),
                    seen_closures,
                )
        }
        Statement::While(node) => {
            block_contains_unlowered_control_with_seen(&node.block.lock(), seen_closures)
        }
        Statement::Repeat(node) => {
            block_contains_unlowered_control_with_seen(&node.block.lock(), seen_closures)
        }
        Statement::NumericFor(node) => {
            block_contains_unlowered_control_with_seen(&node.block.lock(), seen_closures)
        }
        Statement::GenericFor(node) => {
            block_contains_unlowered_control_with_seen(&node.block.lock(), seen_closures)
        }
        _ => false,
    }
}

fn block_contains_hidden_unlowered_control(block: &Block) -> bool {
    let mut seen_closures = FxHashSet::default();
    block.iter().any(|statement| {
        // The top-level CFG markers are consumed by this pass; only markers
        // hidden in an already-structured child block or closure body make the
        // resulting source-like AST incomplete.
        let is_root_marker = matches!(
            statement,
            Statement::NumForInit(_)
                | Statement::NumForNext(_)
                | Statement::GenericForInit(_)
                | Statement::GenericForNext(_)
        );
        statement_contains_unlowered_control_with_seen_mode(
            statement,
            &mut seen_closures,
            !is_root_marker,
        )
    })
}

impl Analysis {
    fn new(function: &Function) -> Option<Self> {
        Self::build(function, false)
    }

    /// With `preparation_headers`, a `while` header may end with a nested
    /// loop's preparation (see `find_while_loops`).
    fn build(function: &Function, preparation_headers: bool) -> Option<Self> {
        let entry = function.entry().as_ref().copied()?;
        let mut reachable = FxHashSet::default();
        let mut work = vec![entry];
        while let Some(node) = work.pop() {
            if !reachable.insert(node) {
                continue;
            }
            work.extend(function.successor_blocks(node));
        }
        let mut nodes = reachable.iter().copied().collect_vec();
        nodes.sort_by_key(|node| node.index());
        if nodes.is_empty() {
            return None;
        }

        // Edge arguments are SSA phi copies.  They are sourceable when the
        // destination is a local and the source block actually branches; a
        // parallel assignment is emitted on the edge below.  Reject malformed
        // transfers (duplicate destinations or a transfer after a terminal
        // statement) instead of silently dropping a value.
        for node in &nodes {
            let has_terminal = function.block(*node).is_some_and(|block| {
                block.last().is_some_and(|statement| {
                    matches!(
                        statement,
                        Statement::Return(_)
                            | Statement::Break(_)
                            | Statement::Continue(_)
                            | Statement::Goto(_)
                    )
                })
            });
            for edge in function.edges(*node) {
                if edge.weight().arguments.is_empty() {
                    continue;
                }
                if has_terminal {
                    return None;
                }
                let mut destinations = FxHashSet::default();
                if edge
                    .weight()
                    .arguments
                    .iter()
                    .any(|(destination, _)| !destinations.insert(destination.clone()))
                {
                    return None;
                }
            }
        }

        let dominators = DominanceIndex::new(function, entry);
        let post_dominators = Self::post_dominators(function, &nodes, &reachable);
        let (loops_by_init, loops_by_header) =
            Self::find_generic_loops(function, &nodes, &reachable, &dominators, &post_dominators)?;
        let (numeric_loops_by_init, numeric_loops_by_header) =
            Self::find_numeric_loops(function, &nodes, &reachable, &dominators, &post_dominators);
        let while_loops_by_header = Self::find_while_loops(
            function, &nodes, &reachable, &dominators, &post_dominators, preparation_headers,
        );
        Some(Self {
            reachable,
            nodes,
            post_dominators,
            liveness: OnceCell::new(),
            loops_by_init,
            loops_by_header,
            numeric_loops_by_init,
            numeric_loops_by_header,
            while_loops_by_header,
            nil_definitions: OnceCell::new(),
            proof_census: OnceCell::new(),
            dominators,
        })
    }

    fn liveness(&self, function: &Function) -> &Liveness {
        // Only the immutable outer CFG's reads and writes are examined; nested
        // block/closure bodies are deliberately opaque to LocalRw.
        self.liveness.get_or_init(|| Self::compute_liveness(function, &self.nodes, &self.reachable))
    }

    fn proof_census(&self, function: &Function) -> &ProofCensus {
        self.proof_census.get_or_init(|| ProofCensus::new(function, &self.nodes))
    }

    fn proof_nodes(&self, function: &Function, locals: impl IntoIterator<Item = u64>, access: u8) -> Vec<NodeIndex> {
        #[cfg(test)]
        if REFERENCE_VISITED.with(std::cell::Cell::get) { return self.nodes.clone(); }
        #[cfg(test)]
        let locals = locals.into_iter().collect_vec();
        #[cfg(test)]
        let nodes = self.proof_census(function).nodes(locals.iter().copied(), access);
        #[cfg(not(test))]
        let nodes = self.proof_census(function).nodes(locals, access);
        #[cfg(test)]
        self.assert_proof_nodes_cover_queries(function, &locals, access, &nodes);
        nodes
    }

    #[cfg(test)]
    fn assert_proof_nodes_cover_queries(&self, function: &Function, locals: &[u64], access: u8, candidates: &[NodeIndex]) {
        let contains = |local: &RcLocal| locals.contains(&local.stable_id());
        for &node in &self.nodes {
            if candidates.contains(&node) { continue; }
            let block_match = function.block(node).is_some_and(|block| block.iter().any(|statement| {
                (access & PROOF_READ != 0 && statement.values_read().into_iter().any(contains))
                    || (access & PROOF_WRITE != 0 && statement.values_written().into_iter().any(contains))
                    || {
                        let mut captures = FxHashSet::default();
                        if access & PROOF_CAPTURE != 0 { collect_statement_captures(statement, &mut captures); }
                        if access & PROOF_REF_CAPTURE != 0 {
                            collect_statement_ref_captures_with_seen(statement, &mut captures, &mut FxHashSet::default());
                        }
                        captures.iter().any(contains)
                    }
            }));
            let edge_match = function.edges(node).any(|edge| edge.weight().arguments.iter().any(|(destination, value)| {
                (access & PROOF_WRITE != 0 && contains(destination))
                    || (access & PROOF_READ != 0 && value.values_read().into_iter().any(contains))
                    || {
                        let mut captures = FxHashSet::default();
                        if access & PROOF_CAPTURE != 0 { collect_rvalue_captures(value, &mut captures); }
                        if access & PROOF_REF_CAPTURE != 0 { collect_rvalue_ref_captures(value, &mut captures); }
                        captures.iter().any(contains)
                    }
            }));
            assert!(!block_match && !edge_match, "proof census omitted node {node:?}, access={access}");
        }
    }

    fn nil_definition_index(
        function: &Function,
        nodes: &[NodeIndex],
    ) -> FxHashMap<RcLocal, Option<NodeIndex>> {
        let mut definitions = FxHashMap::default();
        for &node in nodes {
            if let Some(block) = function.block(node) {
                for candidate in block.iter() {
                    for written in candidate.values_written() {
                        let definition = Builder::is_nil_assignment(candidate, written).then_some(node);
                        definitions.entry(written.clone())
                            .and_modify(|previous| {
                                if *previous != definition { *previous = None; }
                            })
                            .or_insert(definition);
                    }
                }
            }
            for edge in function.edges(node) {
                for (destination, _) in &edge.weight().arguments {
                    definitions.insert(destination.clone(), None);
                }
            }
        }
        definitions
    }

    /// Standard backwards liveness over the complete reachable CFG.  Unlike
    /// the old `visited` heuristic, this fixed point follows loop backedges.
    /// Edge arguments are parallel transfers: their destinations are defined
    /// on the edge and their right-hand sides are read after branch selection.
    /// The least fixed point is unique, so dense bit rows give exactly the
    /// sets of the former hashed worklist.
    fn compute_liveness(function: &Function, nodes: &[NodeIndex], reachable: &FxHashSet<NodeIndex>) -> Liveness {
        let mut ids = FxHashMap::<u64, u32>::default();
        let mut id = |local: &RcLocal| {
            let next = ids.len() as u32;
            *ids.entry(local.stable_id()).or_insert(next)
        };
        let slot = nodes.iter().enumerate().map(|(index, &node)| (node, index)).collect::<FxHashMap<_, _>>();
        let (mut uses, mut defs, mut sources, mut destinations) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        let mut incoming = vec![Vec::new(); nodes.len()];
        let mut edges = 0;
        for (index, &node) in nodes.iter().enumerate() {
            let at = index as u32;
            if let Some(block) = function.block(node) {
                let mut written = FxHashSet::default();
                for statement in block.iter() {
                    statement.visit_local_reads(&mut |read| {
                        let read = id(read);
                        if !written.contains(&read) {
                            uses.push((read, at));
                        }
                        true
                    });
                    statement.visit_local_writes(&mut |local| {
                        let local = id(local);
                        written.insert(local);
                        defs.push((local, at));
                        true
                    });
                }
            }
            for edge in function.edges(node).filter(|edge| reachable.contains(&edge.target())) {
                for (destination, value) in &edge.weight().arguments {
                    destinations.push((id(destination), edges as u32));
                    value.visit_local_reads(&mut |read| {
                        sources.push((id(read), at));
                        true
                    });
                }
                incoming[slot[&edge.target()]].push((index, edges));
                edges += 1;
            }
        }
        for facts in [&mut uses, &mut defs, &mut sources, &mut destinations] {
            facts.sort_unstable();
            facts.dedup();
        }
        let scratch = LivenessScratch {
            defined: vec![0; nodes.len()],
            assigned: vec![0; edges],
            entered: vec![0; nodes.len()],
            exited: vec![0; nodes.len()],
            work: Vec::new(),
        };
        Liveness {
            rows: (0..ids.len()).map(|_| OnceCell::new()).collect(),
            ids,
            slot,
            incoming,
            uses,
            defs,
            sources,
            destinations,
            scratch: std::cell::RefCell::new(scratch),
        }
    }

    #[cfg(test)]
    fn liveness_reference(
        function: &Function,
        nodes: &[NodeIndex],
        reachable: &FxHashSet<NodeIndex>,
    ) -> (
        FxHashMap<NodeIndex, FxHashSet<RcLocal>>,
        FxHashMap<NodeIndex, FxHashSet<RcLocal>>,
    ) {
        let mut uses = FxHashMap::default();
        let mut defs = FxHashMap::default();
        for node in nodes {
            let mut node_uses = FxHashSet::default();
            let mut node_defs = FxHashSet::default();
            if let Some(block) = function.block(*node) {
                for statement in block.iter() {
                    for read in statement.values_read() {
                        if !node_defs.contains(read) {
                            node_uses.insert(read.clone());
                        }
                    }
                    node_defs.extend(statement.values_written().into_iter().cloned());
                }
            }
            uses.insert(*node, node_uses);
            defs.insert(*node, node_defs);
        }

        let mut live_in = nodes
            .iter()
            .copied()
            .map(|node| (node, FxHashSet::default()))
            .collect::<FxHashMap<_, _>>();
        let mut live_out = live_in.clone();
        let mut work = std::collections::VecDeque::from(nodes.iter().rev().copied().collect_vec());
        let mut queued = nodes.iter().copied().collect::<FxHashSet<_>>();
        while let Some(node) = work.pop_front() {
            queued.remove(&node);
            let mut next_out = FxHashSet::default();
            for edge in function
                .edges(node)
                .filter(|edge| reachable.contains(&edge.target()))
            {
                let mut edge_live = live_in[&edge.target()].clone();
                // Edge arguments are simultaneous parallel copies.  Remove
                // every destination before adding any source, otherwise a
                // swap (`a <- b, b <- a`) would erase `b` while processing
                // the second pair and under-approximate edge liveness.
                for (destination, _) in &edge.weight().arguments {
                    edge_live.remove(destination);
                }
                for (_, value) in &edge.weight().arguments {
                    edge_live.extend(value.values_read().into_iter().cloned());
                }
                next_out.extend(edge_live);
            }
            let mut next_in = uses[&node].clone();
            next_in.extend(
                next_out
                    .iter()
                    .filter(|local| !defs[&node].contains(*local))
                    .cloned(),
            );
            if next_out != live_out[&node] || next_in != live_in[&node] {
                live_out.insert(node, next_out);
                live_in.insert(node, next_in);
                for predecessor in function
                    .predecessor_blocks(node)
                    .filter(|predecessor| reachable.contains(predecessor))
                {
                    if queued.insert(predecessor) {
                        work.push_back(predecessor);
                    }
                }
            }
        }
        (live_in, live_out)
    }

    /// Collect closure captures that can be established before a particular
    /// generic-for preparation executes.  A whole-function capture set is too
    /// broad: a closure created only in the loop body or after the loop cannot
    /// observe the iterator preparation.  Reverse reachability from the init
    /// block keeps the guard precise while still covering an indirect local
    /// callable initialized on any predecessor path.
    fn ref_captured_locals_before_init(
        &self,
        function: &Function,
        init: NodeIndex,
    ) -> FxHashSet<RcLocal> {
        #[cfg(test)]
        if REFERENCE_VISITED.with(std::cell::Cell::get) {
            return self.ref_captured_locals_before_init_reference(function, init);
        }
        let candidates = &self.proof_census(function).dynamic_captures;
        if candidates.is_empty() { return FxHashSet::default(); }
        // A dominating site certainly reaches init. Only ambiguous candidates
        // require the old reverse walk; retain at most one temporary set per
        // query, not a growing set for every loop preparation.
        let pre_nodes = OnceCell::new();
        let can_reach_init = |candidate| {
            self.dominators.dominates(candidate, init) || pre_nodes.get_or_init(|| {
                let mut nodes = FxHashSet::default();
                let mut work = vec![init];
                while let Some(node) = work.pop() {
                    if !self.reachable.contains(&node) || !nodes.insert(node) { continue; }
                    work.extend(function.predecessor_blocks(node)
                        .filter(|predecessor| self.reachable.contains(predecessor)));
                }
                nodes
            }).contains(&candidate)
        };
        let marker = function.block(init).map(|block| block.iter()
            .position(|statement| statement.as_generic_for_init().is_some()).unwrap_or(block.len()));
        let mut captured = FxHashSet::default();
        for &site in candidates {
            if !can_reach_init(site.node()) { continue; }
            match site {
                ProofSite::Statement(node, index) => {
                    if node == init && marker.is_some_and(|marker| index >= marker) { continue; }
                    collect_statement_ref_captures_with_seen(&function.block(node).unwrap()[index],
                        &mut captured, &mut FxHashSet::default());
                }
                ProofSite::Edge(_, edge, index) => {
                    let (_, target) = function.graph().edge_endpoints(edge).unwrap();
                    if can_reach_init(target) {
                        collect_rvalue_ref_captures(&function.graph().edge_weight(edge).unwrap()
                            .arguments[index].1, &mut captured);
                    }
                }
            }
        }
        #[cfg(test)]
        assert_eq!(captured, self.ref_captured_locals_before_init_reference(function, init));
        captured
    }

    #[cfg(test)]
    fn ref_captured_locals_before_init_reference(
        &self,
        function: &Function,
        init: NodeIndex,
    ) -> FxHashSet<RcLocal> {
        let mut pre_nodes = FxHashSet::default();
        let mut work = vec![init];
        while let Some(node) = work.pop() {
            if !self.reachable.contains(&node) || !pre_nodes.insert(node) {
                continue;
            }
            work.extend(
                function
                    .predecessor_blocks(node)
                    .filter(|predecessor| self.reachable.contains(predecessor)),
            );
        }

        let mut captured = FxHashSet::default();
        for node in &pre_nodes {
            let Some(block) = function.block(*node) else {
                continue;
            };
            let statements = if *node == init {
                let marker = block
                    .iter()
                    .position(|statement| statement.as_generic_for_init().is_some())
                    .unwrap_or(block.len());
                block.iter().take(marker).collect_vec()
            } else {
                block.iter().collect_vec()
            };
            for statement in statements {
                collect_statement_ref_captures_with_seen(
                    statement,
                    &mut captured,
                    &mut FxHashSet::default(),
                );
            }
            for edge in function.edges(*node) {
                if pre_nodes.contains(&edge.target()) {
                    for (_, value) in &edge.weight().arguments {
                        collect_rvalue_ref_captures(value, &mut captured);
                    }
                }
            }
        }
        captured
    }

    fn post_dominators(
        function: &Function,
        nodes: &[NodeIndex],
        reachable: &FxHashSet<NodeIndex>,
    ) -> PostDominators {
        PostDominators::new(function, nodes, reachable)
    }

    fn find_generic_loops(
        function: &Function,
        nodes: &[NodeIndex],
        reachable: &FxHashSet<NodeIndex>,
        dominators: &DominanceIndex,
        post_dominators: &PostDominators,
    ) -> Option<(
        FxHashMap<NodeIndex, LoopInfo>,
        FxHashMap<NodeIndex, LoopInfo>,
    )> {
        let mut natural = FxHashMap::<NodeIndex, FxHashSet<NodeIndex>>::default();
        for source in nodes {
            for edge in function.edges(*source) {
                let header = edge.target();
                if !reachable.contains(&header)
                    || !dominators.dominates(header, *source)
                {
                    continue;
                }
                let set = natural.entry(header).or_default();
                set.insert(header);
                set.insert(*source);
                // An empty generic-for body is represented by a self-looping
                // FORGLOOP header.  There is no natural-loop predecessor to
                // walk in that case; walking the header's ordinary
                // predecessors would incorrectly absorb the init/tail chain
                // into the loop and make the candidate appear multi-entry.
                if *source == header {
                    continue;
                }
                let mut reverse = vec![*source];
                while let Some(node) = reverse.pop() {
                    for predecessor in function.predecessor_blocks(node) {
                        if !reachable.contains(&predecessor) || !set.insert(predecessor) {
                            continue;
                        }
                        if predecessor != header {
                            reverse.push(predecessor);
                        }
                    }
                }
            }
        }

        // A compiler-emitted generic-for is a semantic loop even when every
        // body path exits before reaching FORGLOOP again (for example an
        // always-break or always-return body).  Such a loop has no dominance
        // backedge and therefore does not occur in `natural`.  Seed those
        // candidates from the identity-bearing provenance as well.  The
        // ownership walk is deliberately conservative: every body node must
        // be dominated by the body entry, and traversal stops at the
        // exhaustion/follow edge or at an outer target.  This prevents a
        // straight-line tail after the loop from being swallowed by the body.
        let pc_index = OnceCell::new();
        let block_at_pc = |pc| pc_index.get_or_init(|| function.block_start_pc_index()).get(&pc).copied();
        // Whether the FORGLOOP body edge enters the block the compiler placed
        // at `body_pc`. An empty body (`body_pc == step_pc`) has none. When a
        // nested loop's back edge also targets `body_pc` (a `repeat` opening
        // the body), the lifter splits the FORGLOOP edge with an empty,
        // PC-less block that only forwards to it. A body that only breaks
        // (the backedge threaded to the instruction after FORGLOOP's AUX)
        // gets such a block too, forwarding where exhaustion goes: the AUX
        // word's block at `follow_pc`.
        let enters_body_at = |body_entry: NodeIndex, origin: &ast::ForOrigin, node: NodeIndex| {
            let forwarding = |block: &ast::Block| block.is_empty();
            let threaded_break = origin.body_pc == origin.step_pc + 2;
            node == body_entry
                || (origin.body_pc == origin.step_pc
                    && function.block(body_entry).is_some_and(forwarding))
                || (function.block(body_entry).is_some_and(forwarding)
                    && function.block_pc_range(body_entry).is_none()
                    && function.successor_blocks(body_entry).exactly_one().ok().is_some_and(|successor| {
                        successor == node || (threaded_break && Some(successor) == block_at_pc(origin.follow_pc))
                    }))
        };
        let mut candidates = natural;
        let semantic_headers = nodes
            .iter()
            .copied()
            .filter_map(|header| {
                let next = function
                    .block(header)
                    .and_then(|block| block.last())
                    .and_then(|statement| statement.as_generic_for_next())?;
                let origin = next.origin()?;
                let (then_edge, else_edge) = function.conditional_edges(header)?;
                let body_entry = then_edge.target();
                let normal_exit = else_edge.target();
                let direct_break = body_entry == normal_exit;
                if !reachable.contains(&body_entry) {
                    return None;
                }
                // Luau can compile an unconditional `break` without a
                // separate body block: both FORGLOOP arms target the follow
                // block, so the provenance body target aliases follow.  This
                // is still a source-level loop whose body is exactly
                // `break`; only accept the alias when the PC envelope agrees.
                if direct_break && origin.body_pc != origin.follow_pc {
                    return None;
                }
                // Production lifter output carries exact PC ranges.  Require
                // the CFG branch targets to agree with the provenance envelope
                // whenever ranges are available; this is what distinguishes a
                // direct outer exit from the source loop's own follow block.
                if block_at_pc(origin.step_pc)
                    .is_some_and(|node| node != header)
                    || block_at_pc(origin.body_pc)
                        .is_some_and(|node| !enters_body_at(body_entry, &origin, node))
                    || block_at_pc(origin.follow_pc)
                        .is_some_and(|node| node != normal_exit)
                {
                    return None;
                }
                let mut owned = FxHashSet::default();
                owned.insert(header);
                if direct_break {
                    return Some((header, owned, origin));
                }
                let mut work = vec![body_entry];
                while let Some(node) = work.pop() {
                    if node == header || node == normal_exit {
                        continue;
                    }
                    if !reachable.contains(&node) || !owned.insert(node) {
                        continue;
                    }
                    // A body node with an incoming path that bypasses the
                    // FORGLOOP header is a shared/multi-entry region, not a
                    // single source-level loop body.
                    if !dominators.dominates(body_entry, node)
                    {
                        return None;
                    }
                    if let Some(range) = function.block_pc_range(node)
                        && (range.start < origin.body_pc || range.start >= origin.follow_pc)
                    {
                        // A block outside the compiler-emitted body envelope
                        // belongs to an ancestor/tail region even when the
                        // whole-function dominator tree says it is reachable
                        // only through this body path.
                        return None;
                    }
                    for edge in function.edges(node) {
                        let target = edge.target();
                        if !reachable.contains(&target) || target == header || target == normal_exit
                        {
                            continue;
                        }
                        if dominators.dominates(body_entry, target)
                        {
                            work.push(target);
                        }
                        // Otherwise this is an outer/terminal target.  It is
                        // intentionally left outside the owned set so the
                        // normal path builder can classify it as break/return.
                    }
                }
                owned
                    .contains(&body_entry)
                    .then_some((header, owned, origin))
            })
            .collect_vec();
        for (header, owned, _origin) in semantic_headers {
            // Natural-loop discovery sees only paths that return to the
            // FORGLOOP header.  A body arm that terminates with `return` (or
            // another terminal transfer) is still owned by the source-level
            // loop, but is absent from that reverse backedge walk.  Merge the
            // provenance-seeded ownership into an existing natural candidate
            // so those terminal arms are represented instead of becoming
            // spurious external exits with no common post-dominator.
            candidates
                .entry(header)
                .and_modify(|existing| existing.extend(owned.iter().copied()))
                .or_insert(owned);
        }

        let mut infos = Vec::new();
        let mut seen_origins = FxHashSet::default();
        for (header, mut nodes_in_loop) in candidates {
            let Some(next) = function
                .block(header)
                .and_then(|block| block.last())
                .and_then(|statement| statement.as_generic_for_next())
            else {
                // Unmodelled numeric/irreducible cycles are handled by the
                // existing path and dispatcher structurers.
                continue;
            };
            // The provenance envelope identifies the bytecode interval owned
            // by this FORGLOOP body.  Natural-loop reverse walks can cross an
            // enclosing loop when a body branch exits early and later
            // re-enters the iterator preparation (the common `for` inside a
            // retry/while shape).  Trim only nodes whose concrete PC range is
            // outside that interval; unknown-range adapter blocks are kept
            // for the structural checks below.  This turns the compiler's
            // exact body/follow metadata into an ownership boundary instead
            // of rejecting an otherwise reducible nested loop.
            if let Some(origin) = next.origin() {
                nodes_in_loop.retain(|node| {
                    *node == header
                        || function.block_pc_range(*node).is_none_or(|range| {
                            range.start >= origin.body_pc && range.start < origin.follow_pc
                        })
                });
            }
            let (then_edge, else_edge) = function.conditional_edges(header)?;
            let body_entry = then_edge.target();
            let normal_exit = else_edge.target();
            let direct_break = body_entry == normal_exit;
            if direct_break {
                // The direct-break form has no body node: the follow block is
                // shared by both FORGLOOP arms and must remain outside the
                // loop so the surrounding path can consume it once.
                if nodes_in_loop.len() != 1 {
                    continue;
                }
            } else if !nodes_in_loop.contains(&body_entry) || nodes_in_loop.contains(&normal_exit) {
                continue;
            }
            // A natural loop with an entry other than its header cannot be
            // represented by a single source `for`.  Reject the candidate as
            // a whole; a `continue` inside this inner iterator would merely
            // advance to the next node and accidentally accept the region.
            if nodes_in_loop.iter().any(|node| {
                *node != header
                    && function
                        .predecessor_blocks(*node)
                        .any(|predecessor| !nodes_in_loop.contains(&predecessor))
            }) {
                continue;
            }
            let inits = function
                .predecessor_blocks(header)
                .filter(|predecessor| !nodes_in_loop.contains(predecessor))
                .filter(|predecessor| {
                    function.block(*predecessor).is_some_and(|block| {
                        block
                            .iter()
                            .any(|statement| statement.as_generic_for_init().is_some())
                    })
                })
                .collect_vec();
            if inits.len() != 1
                || function.predecessor_blocks(header).any(|predecessor| {
                    !nodes_in_loop.contains(&predecessor) && predecessor != inits[0]
                })
            {
                continue;
            }
            let init = inits[0];
            let init_statement = function
                .block(init)
                .and_then(|block| block.iter().find_map(|s| s.as_generic_for_init()))?;
            let init_locals = init_statement
                .0
                .left
                .iter()
                .map(LValue::as_local)
                .collect::<Option<Vec<_>>>()?;
            if init_locals.len() != 3
                || init_locals.iter().enumerate().any(|(index, local)| {
                    init_locals
                        .iter()
                        .skip(index + 1)
                        .any(|other| other == local)
                })
                || next.generator != RValue::Local(init_locals[0].clone())
                || next.state != RValue::Local(init_locals[1].clone())
                || next.control != init_locals[2].clone()
            {
                continue;
            }
            let res_locals = next
                .res_locals
                .iter()
                .map(|lvalue| lvalue.as_local().cloned())
                .collect::<Option<Vec<_>>>()?;
            if res_locals.is_empty() || init_statement.0.right.is_empty() {
                continue;
            }
            // Every production generic-for marker must carry an exact
            // prep/step pair.  A missing pair is indistinguishable from an
            // older/custom protocol encoding and is therefore fail-closed;
            // tests that construct markers by hand attach an explicit test
            // origin before entering this proof.
            let Some(origin) = (match (init_statement.origin(), next.origin()) {
                (Some(init_origin), Some(next_origin))
                    if init_origin == next_origin
                        && init_origin.result_count as usize == res_locals.len()
                        && (direct_break == (init_origin.body_pc == init_origin.follow_pc))
                        && init_origin.step_pc != init_origin.prep_pc =>
                {
                    if !seen_origins.insert(init_origin) {
                        continue;
                    }
                    Some(init_origin)
                }
                _ => None,
            }) else {
                continue;
            };
            // When the lifter supplied PC envelopes, every non-header node
            // owned by this candidate must lie between the compiler's body
            // target and the instruction after FORGLOOP.  Apply this check to
            // natural candidates too: otherwise a malformed/transformed CFG
            // whose semantic ownership proof failed could still be accepted
            // by the older backedge-only set and swallow an outer tail.
            if block_at_pc(origin.step_pc)
                .is_some_and(|node| node != header)
                || block_at_pc(origin.body_pc)
                    .is_some_and(|node| !enters_body_at(body_entry, &origin, node))
                || block_at_pc(origin.follow_pc)
                    .is_some_and(|node| node != normal_exit)
                || nodes_in_loop.iter().any(|node| {
                    *node != header
                        && function.block_pc_range(*node).is_some_and(|range| {
                            range.start < origin.body_pc || range.start >= origin.follow_pc
                        })
                })
            {
                continue;
            }
            let external_targets = nodes_in_loop
                .iter()
                .flat_map(|node| function.successor_blocks(*node))
                .filter(|target| !nodes_in_loop.contains(target))
                .unique()
                .collect_vec();
            let join = loop_continuation(function, &external_targets, normal_exit, post_dominators)?;
            if nodes_in_loop.contains(&join) {
                continue;
            }
            infos.push(LoopInfo {
                header,
                init,
                body_entry,
                normal_exit,
                join,
                nodes: nodes_in_loop,
                res_locals,
                right: init_statement.0.right.clone(),
                origin: Some(origin),
                while_condition: None,
                whole_header: false,
                numeric: None,
            });
        }
        if !loop_regions_are_nested(infos.iter().map(|info| &info.nodes)) {
            return None;
        }
        let mut by_init = FxHashMap::default();
        let mut by_header = FxHashMap::default();
        for info in infos {
            if by_init.insert(info.init, info.clone()).is_some()
                || by_header.insert(info.header, info).is_some()
            {
                continue;
            }
        }
        Some((by_init, by_header))
    }

    /// Discover reducible `while` regions from a conditional header and a
    /// natural backedge.  Luau's jump structuring may leave a source `while`
    /// as a plain `If` block whose body eventually reaches the header through
    /// a nested iterator; recovering that shape here prevents a harmless
    /// loop-carried condition from becoming a cross-loop goto.
    ///
    /// A header ending with a nested loop's preparation (the lifter keeps the
    /// code opening the body and a nested `for` prep in one block) is only a
    /// candidate with `preparation_headers`: the generic-for re-entry lowering
    /// handles the simple `while true do for ... end end` shapes more
    /// compactly, so these headers are a fallback when it cannot.
    fn find_while_loops(
        function: &Function,
        nodes: &[NodeIndex],
        reachable: &FxHashSet<NodeIndex>,
        dominators: &DominanceIndex,
        post_dominators: &PostDominators,
        preparation_headers: bool,
    ) -> FxHashMap<NodeIndex, LoopInfo> {
        let mut candidates = FxHashMap::<NodeIndex, FxHashSet<NodeIndex>>::default();
        for source in nodes {
            for edge in function.edges(*source) {
                let header = edge.target();
                if !reachable.contains(&header)
                    || !dominators.dominates(header, *source)
                {
                    continue;
                }
                let Some(block) = function.block(header) else {
                    continue;
                };
                // A FORGLOOP/FORNLOOP block heads its own `for`.
                if block.iter().any(|statement| match statement {
                    Statement::GenericForNext(_) | Statement::NumForNext(_) => true,
                    Statement::GenericForInit(_) | Statement::NumForInit(_) => !preparation_headers,
                    _ => false,
                }) {
                    continue;
                }
                let owned = candidates.entry(header).or_default();
                owned.insert(header);
                owned.insert(*source);
                if *source == header {
                    continue;
                }
                let mut work = vec![*source];
                while let Some(node) = work.pop() {
                    for predecessor in function.predecessor_blocks(node) {
                        if reachable.contains(&predecessor)
                            && predecessor != header
                            && owned.insert(predecessor)
                        {
                            work.push(predecessor);
                        }
                    }
                }
            }
        }

        let mut result = FxHashMap::default();
        for (&header, natural) in &candidates {
            let read = |whole: bool| {
                Self::read_while_candidate(function, header, natural, whole, dominators, post_dominators)
            };
            // A header choosing between the body and code that only it enters
            // and that only ends the function (`repeat if c then return end
            // ... until d`) may fail as a conditional loop whose exit is that
            // code (`while not c`): read it again as `while true`, the
            // `return` then the body of an `if` inside the loop.
            let terminal_outside_arm = || {
                function.conditional_edges(header).is_some_and(|(then_edge, else_edge)| {
                    let (then_target, else_target) = (then_edge.target(), else_edge.target());
                    let outside = match (natural.contains(&then_target), natural.contains(&else_target)) {
                        (true, false) => else_target,
                        (false, true) => then_target,
                        _ => return false,
                    };
                    function.predecessor_blocks(outside).all(|predecessor| predecessor == header)
                        && Self::exit_region_is_terminal(function, outside, header, dominators)
                })
            };
            if let Some(info) = read(false).or_else(|| terminal_outside_arm().then(|| read(true)).flatten()) {
                result.insert(header, info);
            }
        }
        result
    }

    /// Whether the code a loop exit opens belongs to the loop alone: every
    /// block reachable from `exit` is dominated by `header`, so the region
    /// can only end the function (a `return` inside the body). An exit
    /// reaching a block other paths enter too (an enclosing loop's back
    /// edge, a shared tail) is code after the loop.
    fn exit_region_is_terminal(
        function: &Function,
        exit: NodeIndex,
        header: NodeIndex,
        dominators: &DominanceIndex,
    ) -> bool {
        let mut work = vec![exit];
        let mut seen = FxHashSet::default();
        while let Some(node) = work.pop() {
            if !seen.insert(node) {
                continue;
            }
            if node == header || !dominators.dominates(header, node) {
                return false;
            }
            work.extend(function.successor_blocks(node));
        }
        true
    }

    /// Reads one natural cycle (`natural`, from [`Self::find_while_loops`])
    /// as a `while` loop: conditional on its header's `if` when exactly one
    /// arm stays inside the cycle, else (or with `whole`) as `while true`.
    fn read_while_candidate(
        function: &Function,
        header: NodeIndex,
        natural: &FxHashSet<NodeIndex>,
        whole: bool,
        dominators: &DominanceIndex,
        post_dominators: &PostDominators,
    ) -> Option<LoopInfo> {
        let mut owned = natural.clone();
        let conditional = if whole {
            None
        } else {
            function
                .conditional_edges(header)
                .and_then(|(then_edge, else_edge)| {
                    let then_inside = owned.contains(&then_edge.target());
                    let else_inside = owned.contains(&else_edge.target());
                    (then_inside != else_inside).then_some((
                        then_edge.target(),
                        else_edge.target(),
                        then_inside,
                    ))
                })
        };
        let whole_header = conditional.is_none();
        let (body_entry, normal_exit, then_inside) = match conditional {
            Some((then_target, else_target, true)) => (then_target, else_target, true),
            Some((then_target, else_target, false)) => (else_target, then_target, false),
            None => (header, header, true),
        };
        {
            // Whole-header cycles can have several terminal fringes
            // (for example two cleanup loops ending in different
            // returns). Own every header-dominated path until an entry
            // shared with code outside this cycle. Such a shared entry
            // remains the source loop's exit port.
            //
            // So does the join of the cycle's own exits, even where only
            // the cycle reaches it. `repeat ... continue ... break ...
            // until c` puts both arms of the header's `if` inside the cycle
            // (a whole-header loop), and the block after the loop, entered
            // from the `break` and from the `until` exit alone, is
            // dominated by the header: owned, it would sit in the body
            // twice. In a nested loop that join is the enclosing loop's code
            // after this one (its `until` test and back edge), which this
            // header dominates too. Exits that end the function (`return`)
            // may have no common join. The port is then the join of the
            // exits the body cannot own: one opening code that is not the
            // loop's alone (see `exit_region_is_terminal`), or, in a `while
            // true` reading, one entered by more than one edge (a `break`
            // and the `until` exit). The others are `return`s inside the
            // body, as before. (A conditional reading owns a shared
            // terminal exit as before: the walk may copy a small one.)
            let exit_port = {
                let exits = owned
                    .iter()
                    .flat_map(|node| function.successor_blocks(*node))
                    .filter(|target| !owned.contains(target))
                    .unique()
                    .collect_vec();
                loop_exit_join(function, &exits, post_dominators).or_else(|| {
                    let ports = exits
                        .iter()
                        .copied()
                        .filter(|&exit| {
                            (whole_header
                                && function
                                    .predecessor_blocks(exit)
                                    .filter(|predecessor| owned.contains(predecessor))
                                    .count()
                                    > 1)
                                || !Self::exit_region_is_terminal(function, exit, header, dominators)
                        })
                        .collect_vec();
                    (!ports.is_empty()).then(|| loop_exit_join(function, &ports, post_dominators)).flatten()
                })
            };
            let owner = if whole_header { header } else { body_entry };
            let mut work = if whole_header {
                function.successor_blocks(header).collect_vec()
            } else {
                vec![body_entry]
            };
            let mut seen = FxHashSet::default();
            while let Some(node) = work.pop() {
                if node == header
                    || node == normal_exit
                    || Some(node) == exit_port
                    || !seen.insert(node)
                    || !dominators.dominates(owner, node)
                {
                    continue;
                }
                owned.insert(node);
                work.extend(function.successor_blocks(node));
            }
        }
        // A body node with an incoming edge bypassing the header is a
        // multi-entry region and cannot be represented by one `while`.
        if owned.iter().any(|node| {
            *node != header
                && function
                    .predecessor_blocks(*node)
                    .any(|predecessor| !owned.contains(&predecessor))
        }) {
            return None;
        }
        // Keep ownership inside this candidate's natural interval.  A
        // nested source loop may contribute its own nodes, but a sibling
        // tail reached only after the loop must not be absorbed.
        owned.insert(body_entry);
        let external_targets = owned
            .iter()
            .flat_map(|node| function.successor_blocks(*node))
            .filter(|target| !owned.contains(target))
            .unique()
            .collect_vec();
        let join = if whole_header && external_targets.is_empty() {
            header
        } else {
            loop_continuation(function, &external_targets, normal_exit, post_dominators)?
        };
        if join != header && owned.contains(&join) {
            return None;
        }
        let mut condition = if whole_header {
            Literal::Boolean(true).into()
        } else {
            function
                .block(header)
                .and_then(|block| block.last())
                .and_then(|statement| statement.as_if())
                .map(|if_statement| if_statement.condition.clone())?
        };
        if !then_inside {
            condition = Unary::new(condition, UnaryOperation::Not).reduce_condition();
        }
        Some(LoopInfo {
            header,
            init: header,
            body_entry,
            normal_exit,
            join,
            nodes: owned,
            res_locals: Vec::new(),
            right: Vec::new(),
            origin: None,
            while_condition: Some(condition),
            whole_header,
            numeric: None,
        })
    }

    /// Discover numeric-for regions from the explicit FORNPREP/FORNLOOP
    /// markers.  Numeric loops have no generic iterator protocol or
    /// provenance payload, but their marker pair still carries the complete
    /// source operands and a reducible CFG gives us an exact source-level
    /// representation.  Keep this analysis separate from generic-for
    /// discovery so a malformed numeric candidate cannot weaken the latter's
    /// provenance checks.
    fn find_numeric_loops(
        function: &Function,
        nodes: &[NodeIndex],
        reachable: &FxHashSet<NodeIndex>,
        dominators: &DominanceIndex,
        post_dominators: &PostDominators,
    ) -> (
        FxHashMap<NodeIndex, LoopInfo>,
        FxHashMap<NodeIndex, LoopInfo>,
    ) {
        let mut candidates = FxHashMap::<NodeIndex, FxHashSet<NodeIndex>>::default();
        for source in nodes {
            for edge in function.edges(*source) {
                let header = edge.target();
                if !reachable.contains(&header)
                    || function
                        .block(header)
                        .and_then(|block| block.last())
                        .and_then(|statement| statement.as_num_for_next())
                        .is_none()
                    || !dominators.dominates(header, *source)
                {
                    continue;
                }
                let set = candidates.entry(header).or_default();
                set.insert(header);
                set.insert(*source);
                if *source == header {
                    continue;
                }
                let mut reverse = vec![*source];
                while let Some(node) = reverse.pop() {
                    for predecessor in function.predecessor_blocks(node) {
                        if !reachable.contains(&predecessor) || !set.insert(predecessor) {
                            continue;
                        }
                        if predecessor != header {
                            reverse.push(predecessor);
                        }
                    }
                }
            }
        }

        let mut by_init = FxHashMap::default();
        let mut by_header = FxHashMap::default();
        // A numeric-for body can return on every path, so it need not have a
        // natural backedge. The explicit marker still identifies its header.
        for header in nodes {
            if function
                .block(*header)
                .and_then(|block| block.last())
                .is_some_and(|statement| statement.as_num_for_next().is_some())
            {
                candidates.entry(*header).or_default().insert(*header);
            }
        }
        for (header, mut nodes_in_loop) in candidates {
            let Some(next) = function
                .block(header)
                .and_then(|block| block.last())
                .and_then(|statement| statement.as_num_for_next())
            else {
                continue;
            };
            let Some((then_edge, else_edge)) = function.conditional_edges(header) else {
                continue;
            };
            let body_entry = then_edge.target();
            let normal_exit = else_edge.target();
            // A header whose body and exhaustion arms alias the same CFG node
            // has no source-level representation: emitting `break` would
            // execute one iteration, while an aliased branch can also denote
            // an empty/infinite protocol shape.  Keep this ambiguous marker
            // pair fail-closed rather than guessing a body.
            if body_entry == normal_exit {
                continue;
            }
            // Natural loops contain only paths returning to the header. Add
            // body-owned terminal arms before finding the external join;
            // otherwise an early return looks like a second post-loop exit.
            // Stop at normal exhaustion and at any node whose entry bypasses
            // the body. This cannot absorb an enclosing loop's continuation.
            let mut work = vec![body_entry];
            let mut seen = FxHashSet::default();
            while let Some(node) = work.pop() {
                if node == header
                    || node == normal_exit
                    || !seen.insert(node)
                    || !dominators.dominates(body_entry, node)
                {
                    continue;
                }
                nodes_in_loop.insert(node);
                work.extend(function.successor_blocks(node));
            }
            if !nodes_in_loop.contains(&body_entry) || nodes_in_loop.contains(&normal_exit) {
                continue;
            }

            // Every body node must be owned solely by this loop.  A shared
            // entry/tail would require a path-sensitive region split that the
            // source-like builder does not yet model.
            if nodes_in_loop.iter().any(|node| {
                *node != header
                    && function
                        .predecessor_blocks(*node)
                        .any(|predecessor| !nodes_in_loop.contains(&predecessor))
            }) {
                continue;
            }
            let inits = function
                .predecessor_blocks(header)
                .filter(|predecessor| !nodes_in_loop.contains(predecessor))
                .filter(|predecessor| {
                    function.block(*predecessor).is_some_and(|block| {
                        block
                            .iter()
                            .any(|statement| statement.as_num_for_init().is_some())
                    })
                })
                .collect_vec();
            if inits.len() != 1
                || function.predecessor_blocks(header).any(|predecessor| {
                    !nodes_in_loop.contains(&predecessor) && predecessor != inits[0]
                })
            {
                continue;
            }
            let init = inits[0];
            let Some(init_statement) = function
                .block(init)
                .and_then(|block| block.iter().find_map(|s| s.as_num_for_init()))
            else {
                continue;
            };
            let (Some(counter), Some(limit_local), Some(step_local)) = (
                init_statement.counter.0.as_local().cloned(),
                init_statement.limit.0.as_local().cloned(),
                init_statement.step.0.as_local().cloned(),
            ) else {
                continue;
            };
            let Some(next_counter) = next.counter.0.as_local() else {
                continue;
            };
            if next.counter.1 != RValue::Local(counter.clone())
                || next.limit != RValue::Local(limit_local)
                || next.step != RValue::Local(step_local)
            {
                continue;
            }
            if next_counter != &counter {
                // A body with no backedge can retain distinct SSA versions
                // for FORNPREP's hidden counter and the first FORNLOOP result.
                // With another step, a fixed input would repeat the same
                // value, so only the one-step shape can use source `for`.
                if function.predecessor_blocks(header).any(|node| node != init)
                    || nodes.iter().any(|node| {
                        if *node == init || *node == header {
                            return false;
                        }
                        let forbidden = |local: &RcLocal| {
                            local == &counter
                                || (local == next_counter && !nodes_in_loop.contains(node))
                        };
                        function.block(*node).is_some_and(|block| {
                            block
                                .iter()
                                .any(|statement| statement.values().into_iter().any(forbidden))
                        }) || function.edges(*node).any(|edge| {
                            edge.weight().arguments.iter().any(|(local, value)| {
                                forbidden(local) || value.values_read().into_iter().any(forbidden)
                            })
                        })
                    })
                {
                    continue;
                }
            }
            let external_targets = nodes_in_loop
                .iter()
                .flat_map(|node| function.successor_blocks(*node))
                .filter(|target| !nodes_in_loop.contains(target))
                .unique()
                .collect_vec();
            let Some(join) = loop_continuation(function, &external_targets, normal_exit, post_dominators) else {
                continue;
            };
            if nodes_in_loop.contains(&join) {
                continue;
            }
            let info = LoopInfo {
                header,
                init,
                body_entry,
                normal_exit,
                join,
                nodes: nodes_in_loop,
                res_locals: Vec::new(),
                right: Vec::new(),
                origin: None,
                while_condition: None,
                whole_header: false,
                numeric: Some(NumericLoopInfo {
                    initial_counter: counter,
                    counter: next_counter.clone(),
                    initial: init_statement.counter.1.clone(),
                    limit: init_statement.limit.1.clone(),
                    step: init_statement.step.1.clone(),
                }),
            };
            if by_init.insert(init, info.clone()).is_some()
                || by_header.insert(header, info).is_some()
            {
                // Ambiguous marker identity is unsupported; discard both
                // maps rather than selecting one candidate nondeterministically.
                return (FxHashMap::default(), FxHashMap::default());
            }
        }
        // Natural loops may be nested, but two partially-overlapping numeric
        // regions cannot each be represented by one source `for`.  Reject the
        // whole analysis rather than allowing hash-map iteration order to pick
        // one candidate and silently consume the other's body.
        if !loop_regions_are_nested(by_header.values().map(|info| &info.nodes)) {
            return (FxHashMap::default(), FxHashMap::default());
        }
        (by_init, by_header)
    }
}

/// Every overlapping pair of source loop regions must be nested. Indexing
/// membership avoids comparing all pairs of disjoint sibling loops. A pair
/// is checked once, on its first shared node; the same subset proof decides
/// acceptance, independent of the hash iteration order.
fn loop_regions_are_nested<'a>(regions: impl IntoIterator<Item = &'a FxHashSet<NodeIndex>>) -> bool {
    let regions = regions.into_iter().collect_vec();
    // A small number of loops needs no membership index, especially when one
    // outer region is large and the inner regions have only a few nodes.
    if regions.len() <= 8 {
        return regions.iter().enumerate().all(|(index, left)| {
            regions[index + 1..].iter().all(|right| {
                left.is_disjoint(right) || left.is_subset(right) || right.is_subset(left)
            })
        });
    }
    let mut owners = FxHashMap::<NodeIndex, Vec<usize>>::default();
    let mut checked_at = vec![usize::MAX; regions.len()];
    for (index, nodes) in regions.iter().enumerate() {
        for &node in *nodes {
            #[cfg(test)]
            LOOP_REGION_NODE_VISITS.with(|count| count.set(count.get() + 1));
            let previous = owners.entry(node).or_default();
            for &other in previous.iter() {
                if checked_at[other] == index {
                    continue;
                }
                checked_at[other] = index;
                #[cfg(test)]
                LOOP_REGION_PAIR_CHECKS.with(|count| count.set(count.get() + 1));
                if !(nodes.is_subset(regions[other]) || regions[other].is_subset(nodes)) {
                    return false;
                }
            }
            previous.push(index);
        }
    }
    true
}

#[cfg(test)]
thread_local! {
    static LOOP_REGION_NODE_VISITS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static LOOP_REGION_PAIR_CHECKS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}


#[cfg(test)]
thread_local! {
    static REFERENCE_SHARED_TAIL: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static SHARED_TAIL_REACH_CALLS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static SHARED_TAIL_NODE_POPS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}


/// Where control continues after a loop whose exits leave for `targets`.
/// Exit-based post-dominance has no answer for a node that can reach a
/// non-terminating region (every node of a `while true` main loop), so fall
/// back to a local proof: the chain of single-successor blocks from a target
/// is taken on every path from it, and the first block that every chain
/// contains is passed through by all exits.
/// Visit `statement` and every statement nested in its blocks (`if`, loops),
/// not the bodies of closures, which are separate functions.
fn visit_nested_statements(statement: &Statement, visit: &mut dyn FnMut(&Statement)) {
    visit(statement);
    let blocks = match statement {
        Statement::If(node) => vec![node.then_block.clone(), node.else_block.clone()],
        Statement::While(node) => vec![node.block.clone()],
        Statement::Repeat(node) => vec![node.block.clone()],
        Statement::NumericFor(node) => vec![node.block.clone()],
        Statement::GenericFor(node) => vec![node.block.clone()],
        _ => return,
    };
    for block in blocks {
        for statement in block.lock().iter() {
            visit_nested_statements(statement, visit);
        }
    }
}

/// The blocks each local is read or written in, nested statements and edge
/// transfers included.
fn local_blocks(function: &Function) -> FxHashMap<RcLocal, FxHashSet<NodeIndex>> {
    let mut blocks: FxHashMap<RcLocal, FxHashSet<NodeIndex>> = FxHashMap::default();
    for (node, block) in function.blocks() {
        let mut record = |local: &RcLocal| {
            blocks.entry(local.clone()).or_default().insert(node);
            true
        };
        for statement in block.iter() {
            visit_nested_statements(statement, &mut |statement| {
                statement.visit_local_reads(&mut record);
                statement.visit_local_writes(&mut record);
            });
        }
        for edge in function.edges(node) {
            for (destination, value) in &edge.weight().arguments {
                record(destination);
                value.visit_local_reads(&mut record);
            }
        }
    }
    blocks
}

/// Give a conditional's else arm the fresh cells of `copied_cell_renames`:
/// its reads and writes and the captures of its closures, in every nested
/// block (unshared first: a statement cloned from the CFG may share its
/// nested blocks with the then arm's copy).
fn rename_copied_cells(block: &mut Block, renames: &FxHashMap<RcLocal, RcLocal>) {
    if renames.is_empty() {
        return;
    }
    for statement in block.iter_mut() {
        statement.visit_local_reads_mut(&mut |local| {
            if let Some(fresh) = renames.get(local) {
                *local = fresh.clone();
            }
            true
        });
        for local in statement.values_written_mut() {
            if let Some(fresh) = renames.get(local) {
                *local = fresh.clone();
            }
        }
        let nested = match statement {
            Statement::If(node) => vec![&mut node.then_block, &mut node.else_block],
            Statement::While(node) => vec![&mut node.block],
            Statement::Repeat(node) => vec![&mut node.block],
            Statement::NumericFor(node) => vec![&mut node.block],
            Statement::GenericFor(node) => vec![&mut node.block],
            _ => Vec::new(),
        };
        for shared in nested {
            let mut private = shared.lock().clone();
            rename_copied_cells(&mut private, renames);
            *shared = triomphe::Arc::new(parking_lot::Mutex::new(private));
        }
    }
}

fn loop_continuation(
    function: &Function,
    targets: &[NodeIndex],
    normal_exit: NodeIndex,
    post_dominators: &PostDominators,
) -> Option<NodeIndex> {
    if let Some(join) = loop_exit_join(function, targets, post_dominators) {
        return Some(join);
    }
    // A return shared with an outer branch is not owned by the loop, but it
    // terminates the function instead of joining its continuation. Keep the
    // normal exit even when it is itself a return: exhaustion still needs a
    // continuation, and a body edge to that same exit remains a break.
    let continuing = targets.iter().copied()
        .filter(|&node| node == normal_exit || !is_return_block(function, node))
        .collect_vec();
    (continuing.len() != targets.len())
        .then(|| loop_exit_join(function, &continuing, post_dominators))
        .flatten()
}

fn loop_exit_join(
    function: &Function,
    targets: &[NodeIndex],
    post_dominators: &PostDominators,
) -> Option<NodeIndex> {
    common_postdominator(targets, post_dominators).or_else(|| {
        let forced_chain = |start: NodeIndex| {
            let mut chain = vec![start];
            let mut seen = FxHashSet::from_iter([start]);
            while let Ok(next) = function.successor_blocks(*chain.last().unwrap()).exactly_one() {
                if !seen.insert(next) {
                    break;
                }
                chain.push(next);
            }
            (chain, seen)
        };
        let (first, rest) = targets.split_first()?;
        let rest = rest.iter().map(|&target| forced_chain(target).1).collect_vec();
        forced_chain(*first).0.into_iter().find(|node| rest.iter().all(|seen| seen.contains(node)))
    })
}

/// A return can be emitted on each incoming path without giving that path
/// ownership of a shared tail. Restrict this to one explicit return; neither
/// a break (whose loop owner matters) nor arbitrary statements qualify.
fn is_return_block(function: &Function, node: NodeIndex) -> bool {
    if function.successor_blocks(node).next().is_some() {
        return false;
    }
    let Some(block) = function.block(node) else { return false };
    let mut statements = block.iter().filter(|statement| !is_ignorable(statement));
    matches!((statements.next(), statements.next()), (Some(Statement::Return(_)), None))
}

/// A block that stores one value and jumps on (`r = -1`): an inlined
/// helper's `return -1`. Like a shared return, every path reaching it may run
/// its own copy, so a loop exit that lands in it beside an outside branch can
/// `r = -1; break` instead of failing the function.
fn is_copyable_store_block(function: &Function, node: NodeIndex) -> bool {
    let Some(block) = function.block(node) else { return false };
    let mut statements = block.iter().filter(|statement| !is_ignorable(statement));
    let (Some(statement @ Statement::Assign(store)), None) = (statements.next(), statements.next()) else {
        return false;
    };
    // Copies of a closure would share one body (see the v0.5 scope bug).
    let mut has_closure = false;
    statement.traverse_rvalues_ref(&mut |value| has_closure |= matches!(value, RValue::Closure(_)));
    let mut edges = function.edges(node);
    !store.prefix
        && !has_closure
        && matches!((edges.next(), edges.next()), (Some(edge), None)
            if edge.weight().branch_type == BranchType::Unconditional && edge.weight().arguments.is_empty())
}

fn common_postdominator(
    targets: &[NodeIndex],
    post_dominators: &PostDominators,
) -> Option<NodeIndex> {
    let first = *targets.first()?;
    // A single exit port is its own join, including in a non-terminating
    // enclosing cycle where exit-based post-dominator sets are empty.
    if targets.iter().all(|target| *target == first) {
        return Some(first);
    }
    targets.iter().skip(1).try_fold(first, |join, target| post_dominators.common(join, *target))
}

struct LoopContext<'a> {
    info: &'a LoopInfo,
    exports: &'a [(RcLocal, RcLocal)],
    /// Set to `false` on a body-side `break` when the loop has an
    /// exhaustion-only adapter.  The adapter must not run for an explicit
    /// break: doing so can overwrite a value selected by the break path.
    exhaustion_flag: Option<RcLocal>,
    /// The loop's exhaustion adapter chain. A body `break` that lands in it
    /// (a helper's own `break` before its tail, inlined beside a `return`
    /// from the loop: `if x == nil then break end; if x == v then return i
    /// end ... return 0`) runs a copy of it before leaving: both the copy and
    /// the post-loop adapter run only on their own path, so it runs once.
    shared_adapters: &'a [NodeIndex],
    /// The loop-scoped locals the adapter stores (`res_locals`, a numeric
    /// counter): a shared adapter may store them but not read them, since a
    /// read would see the iteration's value on a `break` and the export's
    /// on exhaustion.
    results: &'a [RcLocal],
    /// The entry of an adapter that runs after the loop under
    /// `exhaustion_flag` ([`Builder::build_flagged_while_loop`]): a body exit
    /// to it is a bare `break`, which leaves the flag set.
    adapter_entry: Option<NodeIndex>,
}

struct PathResult {
    block: Block,
    next: Option<NodeIndex>,
}

/// A post-loop tail that deterministically either re-enters a loop
/// preparation or terminates.  This narrow shape is how Luau represents a
/// source `while true` wrapped around a generic iterator.
struct ReentryTail {
    nodes: FxHashSet<NodeIndex>,
}

struct ReentryTailResult {
    block: Block,
    reenters: bool,
    terminates: bool,
}

/// A branch checkpoint needs only the length of the insertion trail. Coverage
/// queries never iterate the visited set, so restoring/merging arm-local deltas
/// preserves the ownership proof without copying the already-emitted prefix.
struct Visited {
    present: Vec<bool>,
    inserted: Vec<NodeIndex>,
    #[cfg(test)]
    reference: Option<FxHashSet<NodeIndex>>,
}

struct VisitCheckpoint {
    inserted: usize,
    #[cfg(test)]
    reference: Option<FxHashSet<NodeIndex>>,
}

enum VisitedBranch {
    Empty,
    One(NodeIndex),
    Many(Vec<NodeIndex>),
    #[cfg(test)]
    Reference(FxHashSet<NodeIndex>),
}

impl VisitedBranch {
    fn nodes(&self) -> Vec<NodeIndex> {
        match self {
            Self::Empty => Vec::new(),
            Self::One(node) => vec![*node],
            Self::Many(nodes) => nodes.clone(),
            #[cfg(test)]
            Self::Reference(nodes) => nodes.iter().copied().collect(),
        }
    }
}

#[cfg(test)]
thread_local! {
    static REFERENCE_VISITED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static VISITED_SNAPSHOT_ITEMS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
fn record_visited_snapshot_items(count: usize) {
    VISITED_SNAPSHOT_ITEMS.with(|items| items.set(items.get() + count));
}

impl Visited {
    fn new(bound: usize, capacity: usize) -> Self {
        #[cfg(test)]
        if REFERENCE_VISITED.with(std::cell::Cell::get) {
            return Self { present: Vec::new(), inserted: Vec::new(), reference: Some(FxHashSet::default()) };
        }
        Self {
            present: vec![false; bound],
            inserted: Vec::with_capacity(capacity),
            #[cfg(test)]
            reference: None,
        }
    }

    fn insert(&mut self, node: NodeIndex) -> bool {
        #[cfg(test)]
        if let Some(reference) = &mut self.reference { return reference.insert(node); }
        if std::mem::replace(&mut self.present[node.index()], true) { return false; }
        self.inserted.push(node);
        true
    }

    fn contains(&self, node: &NodeIndex) -> bool {
        #[cfg(test)]
        if let Some(reference) = &self.reference { return reference.contains(node); }
        self.present.get(node.index()).copied().unwrap_or(false)
    }

    fn extend(&mut self, nodes: impl IntoIterator<Item = NodeIndex>) {
        for node in nodes { self.insert(node); }
    }

    /// The path walker tentatively owns a node, then delegates a just-found
    /// loop to its loop builder. No visit/checkpoint occurs between that insert
    /// and this undo; arbitrary removal is deliberately not exposed.
    fn undo_insert(&mut self, node: NodeIndex) {
        #[cfg(test)]
        if let Some(reference) = &mut self.reference {
            assert!(reference.remove(&node));
            return;
        }
        assert_eq!(self.inserted.pop(), Some(node));
        self.present[node.index()] = false;
    }

    fn checkpoint(&self) -> VisitCheckpoint {
        #[cfg(test)]
        if let Some(reference) = &self.reference {
            record_visited_snapshot_items(reference.len());
            return VisitCheckpoint { inserted: 0, reference: Some(reference.clone()) };
        }
        VisitCheckpoint {
            inserted: self.inserted.len(),
            #[cfg(test)]
            reference: None,
        }
    }

    fn restore(&mut self, checkpoint: &VisitCheckpoint) {
        #[cfg(test)]
        if let Some(reference) = &mut self.reference {
            let saved = checkpoint.reference.as_ref().unwrap();
            record_visited_snapshot_items(saved.len());
            *reference = saved.clone();
            return;
        }
        assert!(checkpoint.inserted <= self.inserted.len());
        #[cfg(test)]
        record_visited_snapshot_items(self.inserted.len() - checkpoint.inserted);
        for node in self.inserted.drain(checkpoint.inserted..) {
            self.present[node.index()] = false;
        }
    }

    /// Save this arm and restore the shared branch entry. Empty and single-node
    /// arms need no allocation, including each arm of a sequential diamond.
    fn take_branch(&mut self, checkpoint: &VisitCheckpoint) -> VisitedBranch {
        #[cfg(test)]
        if let Some(reference) = &mut self.reference {
            let saved = checkpoint.reference.as_ref().unwrap();
            record_visited_snapshot_items(reference.len() + saved.len());
            let branch = reference.clone();
            *reference = saved.clone();
            return VisitedBranch::Reference(branch);
        }
        let count = self.inserted.len().checked_sub(checkpoint.inserted).unwrap();
        #[cfg(test)]
        record_visited_snapshot_items(count);
        match count {
            0 => VisitedBranch::Empty,
            1 => {
                let node = self.inserted.pop().unwrap();
                self.present[node.index()] = false;
                VisitedBranch::One(node)
            }
            _ => {
                let nodes = self.inserted.split_off(checkpoint.inserted);
                for node in &nodes { self.present[node.index()] = false; }
                VisitedBranch::Many(nodes)
            }
        }
    }

    fn merge(&mut self, branch: VisitedBranch) {
        #[cfg(test)]
        if let Some(reference) = &mut self.reference {
            let VisitedBranch::Reference(branch) = branch else { unreachable!() };
            record_visited_snapshot_items(branch.len());
            reference.extend(branch);
            return;
        }
        match branch {
            VisitedBranch::Empty => {}
            VisitedBranch::One(node) => {
                #[cfg(test)]
                record_visited_snapshot_items(1);
                self.insert(node);
            }
            VisitedBranch::Many(nodes) => {
                #[cfg(test)]
                record_visited_snapshot_items(nodes.len());
                self.extend(nodes);
            }
            #[cfg(test)]
            VisitedBranch::Reference(_) => unreachable!(),
        }
    }

    fn matches(&self, reachable: &FxHashSet<NodeIndex>) -> bool {
        #[cfg(test)]
        if let Some(reference) = &self.reference { return reference == reachable; }
        self.inserted.len() == reachable.len() && reachable.iter().all(|node| self.contains(node))
    }
}


#[cfg(test)]
thread_local! {
    static REFERENCE_TERMINATOR_COPY: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Copy the condition once while keeping nested block/closure identities
/// shallow, as required by the normal AST Clone contract. Copying a whole
/// Statement first and then its If payload only duplicated the same tree.
fn copy_if_terminator(statement: &Statement) -> Option<If> {
    #[cfg(test)]
    if REFERENCE_TERMINATOR_COPY.with(std::cell::Cell::get) {
        let statement = statement.clone();
        return statement.as_if().cloned();
    }
    statement.as_if().cloned()
}

struct Builder<'a> {
    function: &'a Function,
    analysis: &'a Analysis,
    visited: Visited,
    rewrite: FxHashMap<RcLocal, RcLocal>,
    protected_locals: FxHashSet<RcLocal>,
    unsafe_reason: Option<UnsafeStructureReason>,
    /// Structure a tail shared by both arms of a conditional once, after the
    /// `if`, instead of once per arm.  Disabled on the retry pass so the
    /// readability optimization can never turn a structurable function into
    /// an unsupported one.
    allow_shared_tail: bool,
    /// Joins of the shared-tail conditionals being built, innermost last.
    /// Such a join is emitted once after its `if`, so a nested conditional
    /// may target it as a guard even when it is a small terminal.
    shared_joins: Vec<NodeIndex>,
    /// The blocks each local occurs in (nested statements included), for
    /// `copied_cell_renames`; built on first use.
    local_blocks: OnceCell<FxHashMap<RcLocal, FxHashSet<NodeIndex>>>,
}

impl<'a> Builder<'a> {
    fn new(
        function: &'a Function,
        analysis: &'a Analysis,
        protected_locals: FxHashSet<RcLocal>,
    ) -> Self {
        let suffix_unsafe_reason = analysis
            .loops_by_init
            .values()
            .filter(|info| info.numeric.is_none())
            .find_map(|info| {
                let block = function.block(info.init)?;
                let marker = block
                    .iter()
                    .position(|statement| statement.as_generic_for_init().is_some())?;
                let suffix = block
                    .iter()
                    .skip(marker + 1)
                    .filter(|statement| !is_ignorable(statement));
                if suffix
                    .clone()
                    .any(|statement| !is_reorderable_for_init_suffix(statement))
                {
                    return Some(UnsafeStructureReason::ForInitSuffixOrder);
                }
                // A callable local on the iterator RHS may invoke any closure
                // reachable from this function.  Without a value-flow summary,
                // writes to a captured cell established before this preparation
                // must remain fail-closed even when the RHS contains no inline
                // closure node.  Captures created only after the loop are outside
                // the iterator's observation window.
                let pre_init_captures =
                    analysis.ref_captured_locals_before_init(function, info.init);
                if suffix.clone().any(|statement| {
                    statement
                        .values_written()
                        .into_iter()
                        .any(|written| pre_init_captures.contains(written))
                }) {
                    return Some(UnsafeStructureReason::CapturedCellReorder);
                }
                let right_captures =
                    info.right
                        .iter()
                        .fold(FxHashSet::default(), |mut captures, value| {
                            collect_rvalue_ref_captures(value, &mut captures);
                            captures
                        });
                if suffix.clone().any(|statement| {
                    statement
                        .values_written()
                        .into_iter()
                        .any(|written| right_captures.contains(written))
                }) {
                    return Some(UnsafeStructureReason::CapturedCellReorder);
                }
                None
            });
        let unsafe_reason = suffix_unsafe_reason
            .or_else(|| {
                analysis
                    .nodes
                    .iter()
                    .any(|node| {
                        function
                            .block(*node)
                            .is_some_and(block_contains_hidden_unlowered_control)
                            || function.edges(*node).any(|edge| {
                                edge.weight()
                                    .arguments
                                    .iter()
                                    .any(|(_, value)| rvalue_contains_unlowered_control(value))
                            })
                    })
                    .then_some(UnsafeStructureReason::UnmodeledControl)
            })
            .or_else(|| {
                analysis
                    .nodes
                    .iter()
                    .any(|node| {
                        function.block(*node).is_some_and(block_contains_close)
                            || function.edges(*node).any(|edge| {
                                edge.weight()
                                    .arguments
                                    .iter()
                                    .any(|(_, value)| rvalue_contains_close(value))
                            })
                    })
                    .then_some(UnsafeStructureReason::UnmodeledClose)
            });
        Self {
            function,
            analysis,
            visited: Visited::new(function.graph().node_bound(), analysis.nodes.len()),
            rewrite: FxHashMap::default(),
            protected_locals,
            unsafe_reason,
            allow_shared_tail: true,
            shared_joins: Vec::new(),
            local_blocks: OnceCell::new(),
        }
    }

    /// Both arms of a conditional walked the nodes `then_visited` holds that
    /// the else arm visited too: with no join, code both arms reach is
    /// copied into each. A cell defined in that copied code and used nowhere
    /// else is one variable per copy, as it is in a single copy. Sharing one
    /// identity, the copies got one declaration hoisted above them all, out
    /// of the loop each copy's cell was fresh in every iteration of: three
    /// copies of `for k in pairs(t) do k = f(k); sink[#sink + 1] = function()
    /// return k end end` printed one `local v2` before them, so every
    /// closure shared the last value (fr-core F4). Returns fresh cells for
    /// the else arm's copy (`rename_copied_cells`).
    fn copied_cell_renames(&self, then_visited: &VisitedBranch) -> FxHashMap<RcLocal, RcLocal> {
        let cells = &self.function.local_capture_bindings;
        if cells.is_empty() {
            return FxHashMap::default();
        }
        let copied = then_visited
            .nodes()
            .into_iter()
            .filter(|node| self.visited.contains(node))
            .collect::<FxHashSet<_>>();
        if copied.is_empty() {
            return FxHashMap::default();
        }
        let mut captured = Vec::new();
        for &node in copied.iter().sorted_by_key(|node| node.index()) {
            for statement in self.function.block(node).into_iter().flat_map(|block| block.iter()) {
                visit_nested_statements(statement, &mut |statement| {
                    statement.visit_local_reads(&mut |local| {
                        if cells.contains(local) && !self.function.parameters.contains(local) {
                            captured.push(local.clone());
                        }
                        true
                    });
                });
            }
        }
        if captured.is_empty() {
            return FxHashMap::default();
        }
        let local_blocks = self.local_blocks.get_or_init(|| local_blocks(self.function));
        captured
            .into_iter()
            .unique()
            .filter(|cell| local_blocks.get(cell).is_some_and(|blocks| blocks.is_subset(&copied)))
            .map(|cell| {
                let fresh = RcLocal::new(cell.0.lock().clone());
                (cell, fresh)
            })
            .collect()
    }

    fn reject_unsafe<T>(&mut self, reason: UnsafeStructureReason) -> Option<T> {
        self.unsafe_reason.get_or_insert(reason);
        None
    }

    fn rewrite_statement(&self, mut statement: Statement) -> Statement {
        for local in statement.values_read_mut() {
            if let Some(replacement) = self.rewrite.get(local) {
                *local = replacement.clone();
            }
        }
        for local in statement.values_written_mut() {
            if let Some(replacement) = self.rewrite.get(local) {
                *local = replacement.clone();
            }
        }
        statement
    }

    fn rewrite_rvalue(&self, mut value: RValue) -> RValue {
        for local in value.values_read_mut() {
            if let Some(replacement) = self.rewrite.get(local) {
                *local = replacement.clone();
            }
        }
        value
    }

    /// Reconcile rewrite maps after two conditional arms.  A nested loop may
    /// introduce an export only on one arm; that mapping is branch-local unless
    /// the continuation actually reads the exported SSA local.  The previous
    /// implementation rejected every such difference, which sent otherwise
    /// structured optimizer diamonds (including Pet's refresh path) to the
    /// synthetic dispatcher.  Keep common mappings, retain the incoming map
    /// for branch-local differences, and fail closed when a differing mapping
    /// is live at the actual continuation.  `Analysis::liveness` is a complete
    /// CFG fixed point, so enclosing-loop backedges are included even when the
    /// corresponding block was already emitted by this recursive traversal.
    fn reconcile_rewrite(
        &mut self,
        base: &FxHashMap<RcLocal, RcLocal>,
        then_map: &FxHashMap<RcLocal, RcLocal>,
        else_map: &FxHashMap<RcLocal, RcLocal>,
        continuation: Option<NodeIndex>,
    ) -> Option<FxHashMap<RcLocal, RcLocal>> {
        let mut keys = base.keys().cloned().collect::<FxHashSet<_>>();
        keys.extend(then_map.keys().cloned());
        keys.extend(else_map.keys().cloned());
        let mut merged = base.clone();
        for key in keys {
            let then_value = then_map.get(&key);
            let else_value = else_map.get(&key);
            if then_value == else_value {
                match then_value {
                    Some(value) => {
                        merged.insert(key, value.clone());
                    }
                    None => {
                        merged.remove(&key);
                    }
                }
                continue;
            }
            let used_after = continuation.is_some_and(|node| {
                self.analysis.liveness(self.function).live_in(node, &key)
            });
            if used_after {
                return self.reject_unsafe(UnsafeStructureReason::LiveBranchRewrite);
            }
            // No continuation observes this branch-local export.  Restore the
            // incoming mapping (if any), never leaking a child-only rewrite.
            match base.get(&key) {
                Some(value) => {
                    merged.insert(key, value.clone());
                }
                None => {
                    merged.remove(&key);
                }
            }
        }
        Some(merged)
    }

    /// A loop that is conditionally entered can introduce an export mapping
    /// on only one arm.  The loop arm initializes its fresh export to nil;
    /// materialize the bypass arm's incoming SSA value before the common
    /// continuation.  This preserves both the loop-result exhaustion value
    /// and the pre-existing value when the loop is skipped, without requiring
    /// the loop init block to dominate the join.  Existing mappings are
    /// intentionally left fail-closed: copying an outer mapping into the
    /// bypass arm would conflate two lexical loop-result cells.
    fn materialize_optional_export_gaps(
        &self,
        base: &FxHashMap<RcLocal, RcLocal>,
        then_map: &mut FxHashMap<RcLocal, RcLocal>,
        else_map: &mut FxHashMap<RcLocal, RcLocal>,
        continuation: Option<NodeIndex>,
        both_arms_reach_continuation: bool,
        then_block: &mut Block,
        else_block: &mut Block,
    ) -> Option<()> {
        let Some(join) = continuation else {
            return Some(());
        };
        let mut keys = base.keys().cloned().collect::<FxHashSet<_>>();
        keys.extend(then_map.keys().cloned());
        keys.extend(else_map.keys().cloned());
        for key in keys {
            let then_value = then_map.get(&key).cloned();
            let else_value = else_map.get(&key).cloned();
            if then_value == else_value {
                continue;
            }
            // A single `PathResult` successor cannot represent a conditional
            // whose arms leave through different ports (for example,
            // `continue` versus `break`).  Never synthesize a copy into the
            // non-reaching arm: doing so would publish a rewrite for a path
            // that cannot execute the assignment, and could append it after a
            // terminal statement.  The caller rejects this mixed-port rewrite
            // before constructing the conditional.
            if !both_arms_reach_continuation {
                return None;
            }
            let used_after = self.analysis.liveness(self.function).live_in(join, &key);
            if !used_after {
                continue;
            }
            match (then_value, else_value) {
                (Some(export), None) if !base.contains_key(&key) => {
                    if !then_block
                        .iter()
                        .any(|statement| Self::is_nil_assignment(statement, &export))
                    {
                        return None;
                    }
                    insert_before_terminal(
                        else_block,
                        Assign::new(
                            vec![LValue::Local(export.clone())],
                            vec![RValue::Local(key.clone())],
                        )
                        .into(),
                    );
                    else_map.insert(key, export);
                }
                (None, Some(export)) if !base.contains_key(&key) => {
                    if !else_block
                        .iter()
                        .any(|statement| Self::is_nil_assignment(statement, &export))
                    {
                        return None;
                    }
                    insert_before_terminal(
                        then_block,
                        Assign::new(
                            vec![LValue::Local(export.clone())],
                            vec![RValue::Local(key.clone())],
                        )
                        .into(),
                    );
                    then_map.insert(key, export);
                }
                _ => return None,
            }
        }
        Some(())
    }

    fn exports_for(&self, info: &LoopInfo) -> Vec<(RcLocal, RcLocal)> {
        self.result_exports(info, &info.res_locals)
    }

    /// The loop-scoped `results` read (or captured) outside the loop, each
    /// paired with the fresh local that carries it past the loop.
    fn result_exports(&self, info: &LoopInfo, results: &[RcLocal]) -> Vec<(RcLocal, RcLocal)> {
        results
            .iter()
            .filter(|local| {
                self.analysis.proof_nodes(self.function, [local.stable_id()], PROOF_READ | PROOF_CAPTURE).iter().any(|node| {
                    if info.nodes.contains(node) {
                        return false;
                    }
                    let read_in_block = self.function.block(*node).is_some_and(|block| {
                        block.iter().any(|statement| {
                            statement
                                .values_read()
                                .into_iter()
                                .any(|read| read == *local)
                                || statement_captures_any(statement, std::slice::from_ref(*local))
                        })
                    });
                    let read_on_edge = self.function.edges(*node).any(|edge| {
                        edge.weight().arguments.iter().any(|(_, value)| {
                            value.values_read().into_iter().any(|read| read == *local)
                                || rvalue_captures_any(value, std::slice::from_ref(*local))
                        })
                    });
                    read_in_block || read_on_edge
                })
            })
            .cloned()
            .map(|local| (local, RcLocal::default()))
            .collect()
    }

    fn is_nil_assignment(statement: &Statement, local: &RcLocal) -> bool {
        matches!(
            statement,
            Statement::Assign(assign)
                if assign.left.len() == 1
                    && assign.right.len() == 1
                    && assign.left[0].as_local() == Some(local)
                    && matches!(assign.right[0], RValue::Literal(Literal::Nil))
        )
    }

    /// Prove the value copied into a loop result on the exhaustion path is
    /// nil.  Luau commonly lowers a loop-scoped result that is reused by an
    /// outer register as `result = saved_nil` rather than an explicit literal
    /// nil store.  Treating every local copy as nil would be unsound, so the
    /// source local must have one explicit nil definition and no other writes
    /// (including edge-local SSA transfers).
    fn is_proven_nil_copy(&self, info: &LoopInfo, statement: &Statement, result: &RcLocal) -> bool {
        let Statement::Assign(assign) = statement else {
            return false;
        };
        if assign.left.len() != 1
            || assign.right.len() != 1
            || assign.left[0].as_local() != Some(result)
        {
            return false;
        }
        let RValue::Local(source) = &assign.right[0] else {
            return false;
        };
        let definitions = self.analysis.nil_definitions.get_or_init(|| {
            Analysis::nil_definition_index(self.function, &self.analysis.nodes)
        });
        definitions.get(source) == Some(&Some(info.init))
    }

    /// Whether `local` still holds nil when the loop is exhausted, the value
    /// it had on entering it: it is no parameter, and no store into it (but
    /// an exhaustion adapter's) and no closure capturing it can reach the
    /// loop's start or loop around inside the body. A store a `break` made
    /// reaches the start again only when an enclosing loop comes around.
    fn nil_on_loop_entry(&self, info: &LoopInfo, local: &RcLocal, adapters: &[NodeIndex]) -> bool {
        if self.function.parameters.contains(local) {
            return false;
        }
        // The nodes from which `target` can be reached, staying `within`.
        let reaching = |target: NodeIndex, within: Option<&FxHashSet<NodeIndex>>| {
            let mut found = FxHashSet::default();
            let mut pending = vec![target];
            while let Some(node) = pending.pop() {
                if within.is_none_or(|within| within.contains(&node)) && found.insert(node) {
                    pending.extend(self.function.predecessor_blocks(node));
                }
            }
            found
        };
        let reaches_start = reaching(info.init, None);
        let loops_around = reaching(info.header, Some(&info.nodes));
        let id = [local.stable_id()];
        let local = std::slice::from_ref(local);
        let captures_at = |node: NodeIndex| {
            self.function.block(node).is_some_and(|block| block.iter().any(|statement| statement_captures_any(statement, local)))
                || self.function.edges(node).any(|edge| {
                    edge.weight().arguments.iter().any(|(_, value)| rvalue_captures_any(value, local))
                })
        };
        let captured = self.analysis.proof_nodes(self.function, id, PROOF_CAPTURE).into_iter()
            .any(|node| (reaches_start.contains(&node) || info.nodes.contains(&node)) && captures_at(node));
        let stored = self.analysis.proof_nodes(self.function, id, PROOF_WRITE).into_iter().any(|node| {
            !adapters.contains(&node)
                && (reaches_start.contains(&node) || (node != info.header && loops_around.contains(&node)))
        });
        !captured && !stored
    }

    fn normal_adapter_nodes(
        &self,
        info: &LoopInfo,
        results: &[RcLocal],
        exports: &[(RcLocal, RcLocal)],
    ) -> Option<Vec<NodeIndex>> {
        let mut nil_writes = FxHashSet::default();
        let mut adapter_writes = FxHashSet::default();
        let mut nodes = Vec::new();
        let mut current = info.normal_exit;
        let mut seen = FxHashSet::default();
        while current != info.join {
            if !seen.insert(current) || info.nodes.contains(&current) {
                return None;
            }
            // The exhaustion adapter is emitted exactly once after the source
            // `for`.  Its only reachable entries must therefore be the
            // FORGLOOP exhaustion edge, a body-side break, or the preceding
            // adapter in this linear chain.  If an unrelated path shares the
            // adapter, emitting it unconditionally after the loop would move
            // its side effects across that path (and marking it visited would
            // make the other path disappear from the source-like walk).
            let predecessors = self
                .function
                .predecessor_blocks(current)
                .filter(|predecessor| self.analysis.reachable.contains(predecessor));
            if predecessors.into_iter().any(|predecessor| {
                !info.nodes.contains(&predecessor)
                    && !seen.contains(&predecessor)
                    && !(current == info.normal_exit && predecessor == info.header)
            }) {
                return None;
            }
            let block = self.function.block(current)?;
            for statement in block.iter() {
                for local in results {
                    if matches!(
                        statement,
                        Statement::Assign(assign)
                            if assign.left.len() == 1
                                && assign.right.len() == 1
                                && assign.left[0].as_local() == Some(local)
                    ) {
                        adapter_writes.insert(local.clone());
                    }
                    if Self::is_nil_assignment(statement, local)
                        || self.is_proven_nil_copy(info, statement, local)
                    {
                        nil_writes.insert(local.clone());
                    }
                }
                if !is_ignorable(statement)
                    && !results
                        .iter()
                        .any(|local| Self::is_nil_assignment(statement, local))
                    && !is_linear_statement(statement)
                {
                    return None;
                }
            }
            nodes.push(current);
            let edges = self.function.edges(current).collect_vec();
            if edges.len() != 1 || edges[0].weight().branch_type != BranchType::Unconditional {
                return None;
            }
            // This path represents the implicit exhaustion edge of the
            // source-level `for`.  Its outgoing edge is currently consumed
            // by the loop as a boundary, so there is no emitted statement
            // slot for an SSA transfer before the post-loop join.  Dropping
            // such a transfer would lose observable writes (for example
            // `sink = 42` on exhaustion); reject until the exhaustion port
            // models edge effects explicitly.
            if !edges[0].weight().arguments.is_empty() {
                return None;
            }
            current = edges[0].target();
        }
        // Every live result must receive the VM's exhaustion value before the
        // post-loop join.  A direct exhaustion edge has no separate adapter
        // block, so account for an explicit nil write in the normal-exit/join
        // block because the traversal above stops at the join boundary.
        // Otherwise a live result would be exported from the source-level
        // loop's nil-initialized outer binding even though FORGLOOP may retain
        // its last value.  Adapter paths are held to the same requirement;
        // the VM does not guarantee that even the first result slot is cleared
        // when iteration exhausts.
        let direct_exit_nil_writes = nodes.is_empty().then(|| {
            let mut writes = FxHashSet::default();
            if let Some(block) = self.function.block(info.normal_exit) {
                for statement in block.iter() {
                    if is_ignorable(statement) {
                        continue;
                    }
                    let Some(local) = results
                        .iter()
                        .find(|local| Self::is_nil_assignment(statement, local))
                    else {
                        // A later nil store cannot prove what an earlier read,
                        // call, or other observable statement saw.  Require a
                        // contiguous exhaustion-write prefix before exposing
                        // the rewritten export to the rest of the join.
                        break;
                    };
                    writes.insert(local.clone());
                }
            }
            writes
        });
        if exports.iter().any(|(local, _)| {
            let proven = if nodes.is_empty() {
                direct_exit_nil_writes
                    .as_ref()
                    .is_some_and(|writes| writes.contains(local))
            } else {
                nil_writes.contains(local)
            };
            !proven && !adapter_writes.contains(local)
        }) {
            return None;
        }
        Some(nodes)
    }

    fn has_unsafe_export_write(
        &self,
        info: &LoopInfo,
        exports: &[(RcLocal, RcLocal)],
        adapters: &[NodeIndex],
    ) -> bool {
        if exports.is_empty() { return false; }
        let adapters = adapters.iter().copied().collect::<FxHashSet<_>>();
        let direct_normal_exit = adapters.is_empty() && info.normal_exit == info.join;
        let mut pre_init_nodes = FxHashSet::default();
        let mut work = vec![info.init];
        while let Some(node) = work.pop() {
            if !self.analysis.reachable.contains(&node)
                || info.nodes.contains(&node)
                || !pre_init_nodes.insert(node)
            {
                continue;
            }
            work.extend(
                self.function
                    .predecessor_blocks(node)
                    .filter(|predecessor| self.analysis.reachable.contains(predecessor)),
            );
        }
        exports.iter().any(|(local, _)| {
            self.analysis.proof_nodes(self.function, [local.stable_id()], PROOF_WRITE).iter().any(|node| {
                // A value written before the preparation is the incoming
                // value that a bypass arm must preserve.  Writes after the
                // loop (other than the proven nil exhaustion adapter) remain
                // unsafe because they would alter the exported iteration
                // result before the common continuation.
                if pre_init_nodes.contains(node) {
                    return false;
                }
                self.function.block(*node).is_some_and(|block| {
                    block.iter().any(|statement| {
                        if !statement
                            .values_written()
                            .into_iter()
                            .any(|written| written == local)
                        {
                            return false;
                        }
                        // The header marker is the VM write that creates the
                        // iterator result.  A normal-exhaustion adapter may
                        // write nil, and a body break can share that adapter;
                        // every other write would change the value observed
                        // by the post-loop export and is therefore rejected.
                        (*node != info.header || !matches!(statement, Statement::GenericForNext(_)))
                            && !((adapters.contains(node)
                                || (direct_normal_exit && *node == info.normal_exit))
                                && is_linear_statement(statement))
                    })
                })
            })
        })
    }

    fn has_unsafe_captured_result_write(&self, info: &LoopInfo) -> bool {
        let mut captures = FxHashSet::default();
        let mut seen = FxHashSet::default();
        for node in self.analysis.proof_nodes(self.function, info.res_locals.iter().map(RcLocal::stable_id),
            PROOF_CAPTURE).iter().filter(|node| info.nodes.contains(node)) {
            if let Some(block) = self.function.block(*node) {
                collect_block_captures_with_seen(block, &mut captures, &mut seen);
            }
            for edge in self.function.edges(*node) {
                for (_, value) in &edge.weight().arguments {
                    collect_rvalue_captures_with_seen(value, &mut captures, &mut seen);
                }
            }
        }
        info.res_locals.iter().any(|result| {
            let captured_in_loop = captures.contains(result);
            captured_in_loop
                && self.analysis.proof_nodes(self.function, [result.stable_id()], PROOF_WRITE).iter().any(|node| {
                    if info.nodes.contains(node) {
                        return false;
                    }
                    let block_write = self.function.block(*node).is_some_and(|block| {
                        block.iter().any(|statement| {
                            statement
                                .values_written()
                                .into_iter()
                                .any(|written| written == result)
                        })
                    });
                    let edge_write = self.function.edges(*node).any(|edge| {
                        edge.weight()
                            .arguments
                            .iter()
                            .any(|(destination, _)| destination == result)
                    });
                    block_write || edge_write
                })
        })
    }

    /// Reference-capturing a generic-for result requires a per-iteration cell.
    fn has_ref_captured_result(&self, info: &LoopInfo) -> bool {
        self.analysis.proof_nodes(self.function, info.res_locals.iter().map(RcLocal::stable_id), PROOF_REF_CAPTURE)
            .iter().filter(|node| info.nodes.contains(node)).any(|node| {
            self.function.block(*node).is_some_and(|block| {
                block
                    .iter()
                    .any(|statement| statement_has_ref_capture_of(statement, &info.res_locals))
            }) || self.function.edges(*node).any(|edge| {
                edge.weight()
                    .arguments
                    .iter()
                    .any(|(_, value)| rvalue_has_ref_capture_of(value, &info.res_locals))
            })
        })
    }

    /// A generic-for result captured by reference is exact as a plain source
    /// `for` body capture when the result local stays owned by the loop: it
    /// is declared by the emitted `for`, is not renamed or exported, and no
    /// statement or transfer outside the loop's own nodes reads, writes, or
    /// captures it. SSA must also carry a close-path certificate for every
    /// capture of this exact binding: loop ownership alone says nothing about
    /// whether custom bytecode closes its cell before the next iteration.
    fn captured_result_is_loop_owned(
        &self,
        info: &LoopInfo,
        exports: &[(RcLocal, RcLocal)],
    ) -> bool {
        info.res_locals.iter().all(|result| {
            let captured = self.analysis.proof_nodes(self.function, [result.stable_id()], PROOF_REF_CAPTURE)
            .iter().filter(|node| info.nodes.contains(node)).any(|node| {
                self.function.block(*node).is_some_and(|block| {
                    block.iter().any(|statement| {
                        statement_has_ref_capture_of(statement, std::slice::from_ref(result))
                    })
                })
            });
            if !captured {
                return true;
            }
            if self.function.parameters.contains(result)
                || !info.origin.is_some_and(|origin| {
                    self.function
                        .iteration_capture_proofs
                        .get(result)
                        .is_some_and(|proofs| proofs.contains(&origin.id()))
                })
            {
                return false;
            }
            // A ref-captured result is itself an upvalue cell, so it is always
            // in the protected set; that is expected here and is not an escape.
            if self.rewrite.contains_key(result) || exports.iter().any(|(local, _)| local == result)
            {
                return false;
            }
            !self.analysis.proof_nodes(self.function, [result.stable_id()], PROOF_READ | PROOF_WRITE | PROOF_CAPTURE).iter().any(|node| {
                if info.nodes.contains(node) {
                    return false;
                }
                self.function.block(*node).is_some_and(|block| {
                    block.iter().any(|statement| {
                        statement.values_read().into_iter().any(|read| read == result)
                            || statement
                                .values_written()
                                .into_iter()
                                .any(|written| written == result)
                            || statement_captures_any(statement, std::slice::from_ref(result))
                    })
                }) || self.function.edges(*node).any(|edge| {
                    edge.weight().arguments.iter().any(|(destination, value)| {
                        destination == result
                            || value.values_read().into_iter().any(|read| read == result)
                            || rvalue_captures_any(value, std::slice::from_ref(result))
                    })
                })
            })
        })
    }

    fn has_unsafe_captured_result_escape(&self, info: &LoopInfo) -> bool {
        self.analysis.proof_nodes(self.function, info.res_locals.iter().map(RcLocal::stable_id), PROOF_CAPTURE).iter().any(|node| {
            if info.nodes.contains(node) {
                return false;
            }
            self.function.block(*node).is_some_and(|block| {
                block
                    .iter()
                    .any(|statement| statement_captures_any(statement, &info.res_locals))
            }) || self.function.edges(*node).any(|edge| {
                edge.weight()
                    .arguments
                    .iter()
                    .any(|(_, value)| rvalue_captures_any(value, &info.res_locals))
            })
        })
    }

    fn has_unsafe_pre_init_result_capture(
        &self, info: &LoopInfo, adapters: &[NodeIndex], init_index: usize,
    ) -> bool {
        #[cfg(test)]
        if REFERENCE_VISITED.with(std::cell::Cell::get) {
            return self.has_unsafe_pre_init_result_capture_reference(info, adapters, init_index);
        }
        let candidates = self.analysis.proof_nodes(self.function,
            info.res_locals.iter().map(RcLocal::stable_id), PROOF_WRITE | PROOF_CAPTURE);
        let pre_nodes = OnceCell::new();
        let unsafe_capture = candidates.iter().filter(|node| **node == info.init || !info.nodes.contains(node)).any(|node| {
            // Preserve reachability-before-deep-capture order: a future
            // dynamic closure must not incur a new descendant-body traversal.
            // Init itself is always in the original reverse set.
            if *node != info.init {
                let reachable = pre_nodes.get_or_init(|| {
                    let mut pre_init_nodes = FxHashSet::default();
                    pre_init_nodes.insert(info.init);
                    let mut pre_init_work = vec![info.init];
                    while let Some(node) = pre_init_work.pop() {
                        for predecessor in self
                            .function
                            .predecessor_blocks(node)
                            .filter(|predecessor| self.analysis.reachable.contains(predecessor))
                        {
                            if info.nodes.contains(&predecessor) || !pre_init_nodes.insert(predecessor) {
                                continue;
                            }
                            pre_init_work.push(predecessor);
                        }
                    }
                    pre_init_nodes
                });
                if !reachable.contains(node) { return false; }
            }
            let aliases = (|| {
                // Reverse reachability from an inner init can pass through an
                // enclosing loop's back edge and revisit the normal-exhaustion
                // adapter.  Those nodes are validated separately above; their
                // intentional nil writes are not pre-entry aliases.
                if adapters.contains(node)
                    || (*node == info.normal_exit
                        && info.normal_exit == info.join
                        && self.function.block(*node).is_some_and(|block| {
                            block.iter().any(|statement| {
                                info.res_locals
                                    .iter()
                                    .any(|local| Self::is_nil_assignment(statement, local))
                            })
                        }))
                {
                    return false;
                }
                self.function.block(*node).is_some_and(|block| {
                    let writes_result = *node == info.init
                        && block.iter().skip(init_index + 1).any(|statement| {
                            statement.values_written().into_iter()
                                .any(|local| info.res_locals.contains(local))
                        });
                    let mut captures = FxHashSet::default();
                    collect_block_captures_with_seen(block, &mut captures, &mut FxHashSet::default());
                    writes_result || info.res_locals.iter().any(|result| captures.contains(result))
                }) || (node != &info.init
                    && self.function.edges(*node).any(|edge| {
                        edge.weight().arguments.iter().any(|(_, value)| {
                            let mut captures = FxHashSet::default();
                            collect_rvalue_captures(value, &mut captures);
                            captures
                                .iter()
                                .any(|captured| info.res_locals.iter().any(|result| result == captured))
                        })
                    }))
            })();
            aliases
        });
        #[cfg(test)]
        assert_eq!(unsafe_capture, self.has_unsafe_pre_init_result_capture_reference(info, adapters, init_index));
        unsafe_capture
    }

    #[cfg(test)]
    fn has_unsafe_pre_init_result_capture_reference(
        &self, info: &LoopInfo, adapters: &[NodeIndex], init_index: usize,
    ) -> bool {
        let mut pre_init_nodes = FxHashSet::default();
        pre_init_nodes.insert(info.init);
        let mut pre_init_work = vec![info.init];
        while let Some(node) = pre_init_work.pop() {
            for predecessor in self
                .function
                .predecessor_blocks(node)
                .filter(|predecessor| self.analysis.reachable.contains(predecessor))
            {
                if info.nodes.contains(&predecessor) || !pre_init_nodes.insert(predecessor) {
                    continue;
                }
                pre_init_work.push(predecessor);
            }
        }
        pre_init_nodes.iter().any(|node| {
            // Reverse reachability from an inner init can pass through an
            // enclosing loop's back edge and revisit the normal-exhaustion
            // adapter.  Those nodes are validated separately above; their
            // intentional nil writes are not pre-entry aliases.
            if adapters.contains(node)
                || (*node == info.normal_exit
                    && info.normal_exit == info.join
                    && self.function.block(*node).is_some_and(|block| {
                        block.iter().any(|statement| {
                            info.res_locals
                                .iter()
                                .any(|local| Self::is_nil_assignment(statement, local))
                        })
                    }))
            {
                return false;
            }
            self.function.block(*node).is_some_and(|block| {
                let writes_result = *node == info.init
                    && block.iter().skip(init_index + 1).any(|statement| {
                        statement.values_written().into_iter()
                            .any(|local| info.res_locals.contains(local))
                    });
                let mut captures = FxHashSet::default();
                collect_block_captures_with_seen(block, &mut captures, &mut FxHashSet::default());
                writes_result || info.res_locals.iter().any(|result| captures.contains(result))
            }) || (node != &info.init
                && self.function.edges(*node).any(|edge| {
                    edge.weight().arguments.iter().any(|(_, value)| {
                        let mut captures = FxHashSet::default();
                        collect_rvalue_captures(value, &mut captures);
                        captures
                            .iter()
                            .any(|captured| info.res_locals.iter().any(|result| result == captured))
                    })
                }))
        })
    }

    /// Leave the enclosing loop from its body: publish its exports, record
    /// that this is an explicit break (the normal-exhaustion adapter must not
    /// run), then `break`.
    fn push_body_break(&self, block: &mut Block, context: &LoopContext<'_>) {
        // A break that stored the result last (a copied exhaustion adapter's
        // `i = 0`) publishes that value directly: `v = 0` for `i = 0; v = i`.
        // An exported result is never captured, and it is dead after `break`.
        if let [(result, export)] = context.exports
            && let Some(Statement::Assign(store)) = block.last_mut()
            && !store.prefix
            && !store.parallel
            && store.left.len() == 1
            && store.right.len() == 1
            && store.left[0].as_local() == Some(self.rewrite.get(result).unwrap_or(result))
            && !store.right[0].values_read().into_iter().any(|read| read == result)
        {
            store.left[0] = LValue::Local(export.clone());
        } else {
            self.append_export(block, context.exports);
        }
        if let Some(flag) = &context.exhaustion_flag {
            block.push(
                Assign::new(
                    vec![LValue::Local(flag.clone())],
                    vec![RValue::Literal(Literal::Boolean(false))],
                )
                .into(),
            );
        }
        block.push(Statement::Break(ast::Break {}).into());
    }

    fn append_export(&self, block: &mut Block, exports: &[(RcLocal, RcLocal)]) {
        if exports.is_empty() {
            return;
        }
        let mut assignment = Assign::new(
            exports
                .iter()
                .map(|(_, export)| LValue::Local(export.clone()))
                .collect(),
            exports
                .iter()
                .map(|(local, _)| {
                    RValue::Local(
                        self.rewrite
                            .get(local)
                            .cloned()
                            .unwrap_or_else(|| local.clone()),
                    )
                })
                .collect(),
        );
        assignment.parallel = exports.len() > 1;
        block.push(assignment.into());
    }

    /// Materialize an SSA phi transfer on the selected CFG edge.  Luau
    /// evaluates every right-hand side before assigning any destination, so a
    /// single `parallel` assignment preserves swaps and cycles without
    /// inventing an ordering between the copies.
    fn edge_transfer(
        &self,
        edge: &cfg::block::BlockEdge,
        rewrite: &FxHashMap<RcLocal, RcLocal>,
    ) -> Option<Block> {
        if edge.arguments.is_empty() {
            return Some(Block::default());
        }
        // Rewriting a closure's upvalue vector does not rewrite references in
        // its child function body (the traversal intentionally stops at the
        // closure boundary).  Emitting such an edge transfer would therefore
        // make the closure's metadata and body refer to different cells.
        // Reject the edge until closure-body rewriting has a scope-aware
        // implementation.
        if edge.arguments.iter().any(|(_, value)| {
            let mut captures = FxHashSet::default();
            collect_rvalue_captures(value, &mut captures);
            captures.iter().any(|local| rewrite.contains_key(local))
        }) {
            return None;
        }
        let left = edge
            .arguments
            .iter()
            .map(|(destination, _)| {
                LValue::Local(
                    rewrite
                        .get(destination)
                        .cloned()
                        .unwrap_or_else(|| destination.clone()),
                )
            })
            .collect_vec();
        let right = edge
            .arguments
            .iter()
            .map(|(_, value)| self.rewrite_rvalue_with(value.clone(), rewrite))
            .collect_vec();
        let mut assignment = Assign::new(left, right);
        assignment.parallel = true;
        Some(Block::from(vec![assignment.into()]))
    }

    fn rewrite_rvalue_with(
        &self,
        mut value: RValue,
        rewrite: &FxHashMap<RcLocal, RcLocal>,
    ) -> RValue {
        for local in value.values_read_mut() {
            if let Some(replacement) = rewrite.get(local) {
                *local = replacement.clone();
            }
        }
        value
    }

    /// Materialize one proven numeric-for region.  The marker pair already
    /// contains the VM's converted operands; unlike generic-for there is no
    /// hidden iterator state or exhaustion result to export.  We therefore
    /// reuse the typed exit handling while keeping the proof deliberately
    /// narrow (one init edge, one reducible body, and no post-prep suffix).
    fn build_numeric_loop(&mut self, info: &LoopInfo) -> Option<PathResult> {
        let numeric = info.numeric.as_ref()?;
        if !self.visited.insert(info.init) {
            return None;
        }
        let init_block = self.function.block(info.init)?;
        let init_index = init_block
            .iter()
            .position(|statement| statement.as_num_for_init().is_some())?;
        let mut output: Block = init_block
            .iter()
            .take(init_index)
            .cloned()
            .map(|statement| self.rewrite_statement(statement))
            .collect_vec()
            .into();
        let init_edges = self.function.edges(info.init).collect_vec();
        if init_edges.len() != 1
            || init_edges[0].target() != info.header
            || init_edges[0].weight().branch_type != BranchType::Unconditional
            || !init_edges[0].weight().arguments.is_empty()
        {
            return None;
        }
        // FORNPREP has no source-level slot between preparation and the first
        // iteration.  Even a total local-only statement can observe one of
        // the hidden limit/step destinations, or a value changed while the
        // bounds are evaluated.  Until numeric tuple staging carries exact
        // ordering/provenance, a non-trivia suffix is therefore unsafe.
        let numeric_suffix = init_block
            .iter()
            .skip(init_index + 1)
            .filter(|statement| !is_ignorable(statement))
            .cloned()
            .collect_vec();
        if !numeric_suffix.is_empty() {
            return self.reject_unsafe(UnsafeStructureReason::ForInitSuffixOrder);
        }
        if init_block
            .iter()
            .take(init_index)
            .any(|statement| !is_linear_statement(statement))
        {
            return None;
        }
        if [&numeric.counter, &numeric.initial_counter]
            .iter()
            .any(|counter| {
                self.rewrite.contains_key(*counter) || self.protected_locals.contains(*counter)
            })
        {
            // A numeric-for counter is a fresh loop binding.  Reusing a
            // function parameter, upvalue, or an already-exported SSA cell
            // would alter lexical scope/capture identity.
            return None;
        }
        if self
            .analysis
            .ref_captured_locals_before_init(self.function, info.init)
            .contains(&numeric.counter)
        {
            // A `for` counter introduces a fresh lexical binding.  Reusing a
            // register whose pre-loop cell is already captured by reference
            // would make closures observe the shadowing loop variable instead
            // of the original cell after source-level lowering.
            return None;
        }
        let header = self.function.block(info.header)?;
        let header_prefix = header
            .iter()
            .take(header.len().saturating_sub(1))
            .filter(|statement| !is_ignorable(statement))
            .cloned()
            .collect_vec();
        if header_prefix.iter().any(|statement| {
            !matches!(statement,
            Statement::Assign(assign) if !assign.prefix && !assign.parallel
                && assign.left.len() == 1 && assign.right.len() == 1
                && assign.left[0].as_local().is_some() && assign.right[0].as_local().is_some())
        }) || header
            .last()
            .and_then(|statement| statement.as_num_for_next())
            .is_none()
        {
            self.trace_unsupported("numeric-header-prefix", info.header, Some(info.join));
            return None;
        }
        if self
            .function
            .edges(info.header)
            .any(|edge| !edge.weight().arguments.is_empty())
        {
            // There is no transfer slot on a numeric loop's body/exhaustion
            // ports in the source syntax.  Preserve edge values via the
            // certified fallback instead of dropping them.
            return None;
        }
        // `build_path` stops at the numeric FORNLOOP header while constructing
        // the body.  Mark the marker block consumed here, mirroring the
        // generic-for builder, so the final reachability check cannot mistake
        // the protocol header for an unstructured residual node.
        if !self.visited.insert(info.header) {
            return None;
        }
        let init_statement = init_block
            .get(init_index)
            .and_then(|statement| statement.as_num_for_init())?;
        let counter = init_statement.counter.0.as_local()?;
        let limit_local = init_statement.limit.0.as_local()?.clone();
        let step_local = init_statement.step.0.as_local()?.clone();
        if counter != &numeric.initial_counter
            || init_statement.counter.1 != numeric.initial
            || init_statement.limit.1 != numeric.limit
            || init_statement.step.1 != numeric.step
        {
            return None;
        }
        // FORNPREP copies limit/step into hidden numeric-loop registers.  A
        // source `for` evaluates those expressions once and keeps the hidden
        // copies independent from the body.  If the CFG body touches either
        // marker register directly, emitting a NumericFor would instead make
        // those reads/writes observe the source-level outer locals.  Keep the
        // candidate fail-closed until register aliasing is modelled explicitly.
        let hidden_operands = [limit_local.clone(), step_local.clone()];
        // A total local copy independent of the numeric protocol can run at
        // the start of each body and once on normal exhaustion.  The numeric
        // test itself cannot observe it.  Counter/limit/step accesses cannot
        // cross that test because they would see a different step value.
        if header_prefix.iter().any(|statement| {
            statement.values().into_iter().any(|local| {
                local == &numeric.counter
                    || local == &numeric.initial_counter
                    || hidden_operands.contains(local)
            })
        }) {
            return None;
        }
        // The body may neither read nor write the hidden copies, nor may code
        // around the loop read them (only crafted bytecode reads a register
        // the loop has freed): the source has no name for them. Outside the
        // loop a write is the initialization that stores them.
        let touches_hidden = |statement: &Statement, in_body: bool| {
            let hidden = |locals: Vec<&RcLocal>| locals.into_iter().any(|local| hidden_operands.contains(local));
            hidden(statement.values_read())
                || (in_body && hidden(statement.values_written()))
                || statement_captures_any(statement, &hidden_operands)
        };
        if self.function.blocks().filter(|(node, _)| *node != info.header).any(|(node, block)| {
            let in_body = info.nodes.contains(&node);
            block.iter().any(|statement| touches_hidden(statement, in_body))
        }) {
            return None;
        }
        output.extend(
            numeric_suffix
                .iter()
                .cloned()
                .map(|statement| self.rewrite_statement(statement)),
        );
        // Luau inlines `return i` from inside a numeric `for` as a copy of
        // the counter into the call's result register and a jump past the
        // rest of the helper; the destructor coalesces that register with
        // the counter, which the post-loop join then reads (`r = i; break`
        // on one path, `r = nil` on exhaustion). A source `for` scopes its
        // counter to the body, so a counter read after the loop is exported
        // as the generic-for builder exports its results: a fresh local,
        // `nil` before the loop, written by every body `break`.
        let counter = numeric.counter.clone();
        let results = std::slice::from_ref(&counter);
        let exports = self.result_exports(info, results);
        // The exhaustion path (FORNLOOP's exit, and FORNPREP's when the loop
        // never runs) may carry the rest of an inlined helper before the
        // join (`r = nil`, `print("miss"); r = -1`). It runs after the source
        // `for` only when no body `break` was taken, under a flag.
        let normal_adapters = self.normal_adapter_nodes(info, results, &exports)?;
        if !exports.is_empty() && !self.numeric_export_is_exact(info, &counter, &normal_adapters) {
            self.trace_unsupported("numeric-counter-export", info.header, Some(info.join));
            return None;
        }
        let adapter_output = self.exhaustion_adapter_output(&normal_adapters, results, &exports)?;
        // Iterator operands are evaluated before entering the body.  Capture
        // their incoming rewrite environment now; a nested loop may publish
        // an export mapping while the body is structured, but that mapping
        // must not retroactively rewrite the outer loop's bounds.
        let initial = self.rewrite_rvalue(numeric.initial.clone());
        let limit = self.rewrite_rvalue(numeric.limit.clone());
        let step = self.rewrite_rvalue(numeric.step.clone());
        let header_output: Block = header_prefix
            .into_iter()
            .map(|statement| self.rewrite_statement(statement))
            .collect_vec()
            .into();
        for (_, export) in &exports {
            output.push(Assign::new(vec![LValue::Local(export.clone())], vec![RValue::Literal(Literal::Nil)]).into());
        }
        // An adapter of trivia alone needs no guard; one with statements gets
        // the flag even where they all vanish (`r = nil` into an export), as
        // the generic-for builder does, so both loops give one shape.
        let adapter_statements = normal_adapters.iter().any(|node| {
            self.function.block(*node).is_some_and(|block| block.iter().any(|statement| !is_ignorable(statement)))
        });
        let exhaustion_flag = (!header_output.is_empty() || adapter_statements).then(RcLocal::default);
        if let Some(flag) = &exhaustion_flag {
            output.push(
                Assign::new(vec![LValue::Local(flag.clone())], vec![RValue::Literal(
                    Literal::Boolean(true),
                )])
                .into(),
            );
        }
        let context = LoopContext {
            info,
            exports: &exports,
            exhaustion_flag: exhaustion_flag.clone(),
            shared_adapters: &normal_adapters,
            results,
            adapter_entry: None,
        };
        let body_result = match self.build_path(info.body_entry, Some(info.header), Some(&context))
        {
            Some(result) => result,
            None => return None,
        };
        if body_result.next != Some(info.header)
            && body_result.next != Some(info.join)
            && body_result.next.is_some()
        {
            return None;
        }
        let mut body = header_output.clone();
        body.extend(body_result.block.0);
        strip_trailing_continues(&mut body);
        output
            .push(ast::NumericFor::new(initial, limit, step, numeric.counter.clone(), body).into());
        if let Some(flag) = exhaustion_flag {
            let mut exhausted = header_output;
            exhausted.extend(adapter_output.0);
            if !exhausted.is_empty() {
                output.push(If::new(RValue::Local(flag), exhausted, Block::default()).into());
            }
        }
        // A body break may share the exhaustion adapter; the break path has
        // then emitted it already (see the generic-for builder).
        self.visited.extend(normal_adapters);
        for (local, export) in exports {
            self.rewrite.insert(local, export);
        }
        Some(PathResult {
            block: output,
            next: Some(info.join),
        })
    }

    /// A numeric counter exported past its loop holds, at the join, the
    /// value of the iteration a `break` left, or what the exhaustion adapter
    /// stored: never the VM's hidden post-exhaustion counter, which no source
    /// can name. So the counter is written only by the loop markers and the
    /// adapter (each adapter write a whole store whose value does not read
    /// it), read in the adapter only after such a store, captured nowhere,
    /// and the adapter is a separate block (a direct exit would share the
    /// join with the breaks, where a store is path-sensitive).
    fn numeric_export_is_exact(&self, info: &LoopInfo, counter: &RcLocal, adapters: &[NodeIndex]) -> bool {
        if adapters.is_empty() {
            return false;
        }
        let one = std::slice::from_ref(counter);
        // `proof_nodes` gives candidates; each is checked here.
        let candidates = self.analysis.proof_nodes(self.function, [counter.stable_id()], PROOF_READ | PROOF_WRITE | PROOF_CAPTURE);
        let markers_and_adapters = |node: &NodeIndex| {
            *node == info.init || *node == info.header || info.nodes.contains(node) || adapters.contains(node)
        };
        let accesses_ok = candidates.iter().all(|node| {
            let block_ok = self.function.block(*node).is_none_or(|block| {
                block.iter().all(|statement| {
                    !statement_captures_any(statement, one)
                        && (markers_and_adapters(node)
                            || !statement.values_written().into_iter().any(|written| written == counter))
                })
            });
            let edges_ok = self.function.edges(*node).all(|edge| {
                edge.weight().arguments.iter().all(|(destination, value)| {
                    destination != counter
                        && !value.values_read().into_iter().any(|read| read == counter)
                        && !rvalue_captures_any(value, one)
                })
            });
            block_ok && edges_ok
        });
        let mut stored = false;
        let adapter_ok = adapters.iter().all(|node| {
            self.function.block(*node).is_some_and(|block| {
                block.iter().all(|statement| {
                    let store = matches!(statement, Statement::Assign(assign)
                        if assign.left.len() == 1 && assign.right.len() == 1
                            && assign.left[0].as_local() == Some(counter));
                    let reads = statement.values_read().into_iter().any(|read| read == counter);
                    let writes = statement.values_written().into_iter().any(|written| written == counter);
                    if store && !reads {
                        stored = true;
                        true
                    } else {
                        !writes && (!reads || stored)
                    }
                })
            })
        });
        accesses_ok && adapter_ok && stored
    }

    /// The statements of the exhaustion adapter nodes as they run after the
    /// source loop: a store of `nil` into an exported result is the value the
    /// export already holds and is dropped, every other access to a result
    /// goes to its export, and a store into a result read nowhere after the
    /// loop (so not exported) is dead. `None` when a result is read there
    /// without an export.
    fn exhaustion_adapter_output(
        &self,
        adapters: &[NodeIndex],
        results: &[RcLocal],
        exports: &[(RcLocal, RcLocal)],
    ) -> Option<Block> {
        let mut rewrite = self.rewrite.clone();
        for (local, export) in exports {
            rewrite.insert(local.clone(), export.clone());
        }
        let exported = |local: &RcLocal| exports.iter().any(|(result, _)| result == local);
        let touches = |statement: &Statement, local: &RcLocal| {
            statement.values_read().into_iter().chain(statement.values_written()).any(|touched| touched == local)
        };
        let mut output = Block::default();
        for node in adapters {
            for statement in self.function.block(*node)?.iter() {
                if is_ignorable(statement) {
                    continue;
                }
                let store = results.iter().find(|result| {
                    matches!(statement, Statement::Assign(assign)
                        if assign.left.len() == 1 && assign.right.len() == 1
                            && assign.left[0].as_local() == Some(*result))
                });
                if let Some(result) = store {
                    let Statement::Assign(assign) = statement else { unreachable!() };
                    if exported(result) {
                        if Self::is_nil_assignment(statement, result) {
                            continue;
                        }
                    } else if matches!(assign.right[0], RValue::Literal(_) | RValue::Local(_)) {
                        // Dead: nothing after the loop reads the result.
                        continue;
                    } else {
                        return None;
                    }
                } else if results.iter().any(|result| !exported(result) && touches(statement, result)) {
                    return None;
                }
                let mut statement = statement.clone();
                for local in statement.values_read_mut() {
                    if let Some(replacement) = rewrite.get(local) {
                        *local = replacement.clone();
                    }
                }
                for local in statement.values_written_mut() {
                    if let Some(replacement) = rewrite.get(local) {
                        *local = replacement.clone();
                    }
                }
                output.push(statement);
            }
        }
        Some(output)
    }

    /// `outer`: the loop this one is nested in, which owns the code after it.
    fn build_while_loop(&mut self, info: &LoopInfo, outer: Option<&LoopContext<'_>>) -> Option<PathResult> {
        if info.whole_header {
            let context = LoopContext {
                info,
                exports: &[],
                exhaustion_flag: None,
                shared_adapters: &[],
                results: &[],
                adapter_entry: None,
            };
            let result = self.build_path_inner_with_entry(
                info.header,
                Some(info.header),
                Some(&context),
                true,
            )?;
            if result
                .next
                .is_some_and(|next| next != info.header && next != info.join)
            {
                return None;
            }
            let mut body = result.block;
            strip_trailing_continues(&mut body);
            let mut next = (info.join != info.header).then_some(info.join);
            if !ends_with_break_test(&body) && let Some(ret) = next.and_then(|join| self.join_return(join, info)) {
                breaks_as(&mut body, &ret);
                next = None;
            }
            return Some(PathResult {
                block: Block::from(vec![
                    ast::While::new(Literal::Boolean(true).into(), body).into(),
                ]),
                next,
            });
        }
        let condition = info.while_condition.clone()?;
        // The condition is evaluated at the loop header, before any nested
        // loop in the body can publish an export rewrite.  Capture its
        // incoming binding now; rewriting it after building the body would
        // let a nested generic-for result alias the header register and turn
        // `while tail do` into a test of an uninitialised post-loop export.
        let rewritten_condition = self.rewrite_rvalue(condition.clone());
        if !self.visited.insert(info.header) {
            return None;
        }
        let header = self.function.block(info.header)?;
        let if_statement = header.last()?.as_if()?;
        let (then_edge, else_edge) = self.function.conditional_edges(info.header)?;
        let expected_condition = if then_edge.target() == info.body_entry
            && else_edge.target() == info.normal_exit
        {
            if_statement.condition.clone()
        } else if else_edge.target() == info.body_entry && then_edge.target() == info.normal_exit {
            Unary::new(if_statement.condition.clone(), UnaryOperation::Not).reduce_condition()
        } else {
            return None;
        };
        if expected_condition != condition
            || !if_statement.then_block.lock().is_empty()
            || !if_statement.else_block.lock().is_empty()
            || header
                .iter()
                .take(header.len().saturating_sub(1))
                .any(|statement| !is_linear_statement(statement))
            || self
                .function
                .edges(info.header)
                .any(|edge| !edge.weight().arguments.is_empty())
        {
            return None;
        }
        let prefix: Block = header
            .iter()
            .take(header.len().saturating_sub(1))
            .cloned()
            .map(|statement| self.rewrite_statement(statement))
            .collect_vec()
            .into();
        let has_prefix = prefix.iter().any(|statement| !is_ignorable(statement));
        let mut output = Block::default();
        let context = LoopContext {
            info,
            exports: &[],
            exhaustion_flag: None,
            shared_adapters: &[],
            results: &[],
            adapter_entry: None,
        };
        let attempt_visited = self.visited.checkpoint();
        let attempt_rewrite = self.rewrite.clone();
        let Some((normal_adapter, body_result)) = self.while_body_with_exit_adapter(&context) else {
            self.visited.restore(&attempt_visited);
            self.rewrite = attempt_rewrite;
            return self.build_flagged_while_loop(info, outer, rewritten_condition, prefix);
        };
        if body_result.next != Some(info.header)
            && body_result.next != Some(info.join)
            && body_result.next.is_some()
        {
            return None;
        }
        let mut body = body_result.block;
        let mut loop_condition = rewritten_condition;
        // A nested generic-for may reuse the enclosing while condition's SSA
        // register for its result tuple.  In bytecode the FORGLOOP result is
        // visible on a break-to-header edge, but a source-level `for` binds
        // its result locals only inside the loop body.  Materialize the
        // carried value explicitly: keep a fresh `carry` cell for the while
        // test, copy it to a stable `current` cell before resetting it, and
        // feed the nested iterator from `current`.
        if let RValue::Local(condition_local) = &condition {
            let has_aliasing_generic = body.iter().any(|statement| {
                matches!(statement, Statement::GenericFor(for_loop)
                    if for_loop.res_locals.iter().any(|result| result == condition_local))
            });
            if has_aliasing_generic {
                if has_prefix {
                    // The prefix needs a separate carried-cell proof before
                    // it can share this specialized nested-result rewrite.
                    return None;
                }
                let Some(carry) = self.rewrite.get(condition_local).cloned() else {
                    // Without an export mapping there is no distinct
                    // carry-cell to bridge the nested loop's result binding
                    // back to the enclosing while condition.  The formatter
                    // would otherwise shadow the shared SSA local and drop
                    // the loop-carried update (the Shenron tail-chain CFG).
                    return None;
                };
                if carry != *condition_local {
                    let current = RcLocal::default();
                    rewrite_while_carried_alias(&mut body, condition_local, &carry, &current);
                    body.0.insert(
                        0,
                        Assign::new(
                            vec![LValue::Local(current.clone())],
                            vec![RValue::Local(carry.clone())],
                        )
                        .into(),
                    );
                    output.push(
                        Assign::new(
                            vec![LValue::Local(carry.clone())],
                            vec![loop_condition.clone()],
                        )
                        .into(),
                    );
                    loop_condition = RValue::Local(carry);
                }
            }
        }
        strip_trailing_continues(&mut body);
        if has_prefix || !normal_adapter.block.is_empty() {
            // Header effects execute before every test, including the final
            // false test. Put them inside a while-true body and guard the
            // original body; moving them to the preheader executes them only
            // once, and placing them after the body loses the final test.
            let mut guarded = prefix;
            let mut exit_block = normal_adapter.block;
            exit_block.push(Statement::Break(ast::Break {}));
            guarded.push(
                If::new(
                    Unary::new(loop_condition, UnaryOperation::Not).reduce_condition(),
                    exit_block,
                    Block::default(),
                )
                .into(),
            );
            guarded.extend(body.0);
            body = guarded;
            loop_condition = Literal::Boolean(true).into();
            if !ends_with_break_test(&body) && let Some(ret) = self.join_return(info.join, info) {
                breaks_as(&mut body, &ret);
                output.push(ast::While::new(loop_condition, body).into());
                return Some(PathResult { block: output, next: None });
            }
        } else {
            output.extend(prefix.0);
        }
        output.push(ast::While::new(loop_condition, body).into());
        Some(PathResult {
            block: output,
            next: Some(info.join),
        })
    }

    /// The value `return` a `while true` loop's exits all lead straight to,
    /// reached from nowhere else: each exit may return there (`if found then
    /// return i end`) rather than `break` before a `return` after the loop.
    /// A bare `return`, the end of the function, stays a `break`; a return
    /// other code shares stays the join it is.
    fn join_return(&mut self, join: NodeIndex, info: &LoopInfo) -> Option<Statement> {
        if info.nodes.contains(&join)
            || !is_return_block(self.function, join)
            || !self.function.predecessor_blocks(join).all(|predecessor| info.nodes.contains(&predecessor))
        {
            return None;
        }
        let statement = self.function.block(join)?.iter()
            .find(|statement| matches!(statement, Statement::Return(ret) if !ret.values.is_empty()))?.clone();
        self.visited.insert(join);
        Some(self.rewrite_statement(statement))
    }

    /// The false header edge may run an adapter before the shared join. Put
    /// it on that exact edge inside the loop; a body-side break must bypass
    /// it or run its own linear copy. Snapshot coverage because a different
    /// break edge can legitimately reach the same adapter and needs its copy.
    fn while_body_with_exit_adapter(&mut self, context: &LoopContext<'_>) -> Option<(PathResult, PathResult)> {
        let info = context.info;
        let base_visited = self.visited.checkpoint();
        let normal_adapter =
            self.build_exit_adapter(info.normal_exit, info.join, context, Some(info.header))?;
        let normal_visited = self.visited.take_branch(&base_visited);
        let body_result = self.build_path(info.body_entry, Some(info.header), Some(context))?;
        self.visited.merge(normal_visited);
        Some((normal_adapter, body_result))
    }

    /// A `while` whose exits part ways before its join: the false test and
    /// some body `break`s run the code from `normal_exit` on (the adapter),
    /// other exits skip it, as a helper's `return` from inside its loop,
    /// inlined, jumps past the rest of the helper. When no `break` can carry
    /// a linear copy of that adapter, it runs once after the loop, under a
    /// flag the skipping exits clear, and may branch like any other code:
    ///
    /// ```text
    /// local flag = true
    /// while condition do ... flag = false break ... break ... end
    /// if flag then <adapter> end
    /// ```
    fn build_flagged_while_loop(
        &mut self,
        info: &LoopInfo,
        outer: Option<&LoopContext<'_>>,
        condition: RValue,
        prefix: Block,
    ) -> Option<PathResult> {
        if info.normal_exit == info.join {
            return None;
        }
        let flag = RcLocal::default();
        let context = LoopContext {
            info,
            exports: &[],
            exhaustion_flag: Some(flag.clone()),
            shared_adapters: &[],
            results: &[],
            adapter_entry: Some(info.normal_exit),
        };
        let body_result = self.build_path(info.body_entry, Some(info.header), Some(&context))?;
        if body_result.next.is_some_and(|next| next != info.header && next != info.join) {
            return None;
        }
        // A nested generic-for reusing the condition's register needs the
        // carried-cell rewrite of the unflagged lowering.
        if let RValue::Local(condition_local) = &condition
            && body_result.block.iter().any(|statement| matches!(statement, Statement::GenericFor(for_loop)
                if for_loop.res_locals.contains(condition_local)))
        {
            return None;
        }
        let adapter = self.build_path(info.normal_exit, Some(info.join), outer)?;
        if adapter.next.is_some_and(|next| next != info.join) {
            return None;
        }
        let mut body = body_result.block;
        strip_trailing_continues(&mut body);
        let mut output = Block::from(vec![
            Assign::new(vec![LValue::Local(flag.clone())], vec![Literal::Boolean(true).into()]).into(),
        ]);
        let mut loop_condition = condition;
        if prefix.iter().any(|statement| !is_ignorable(statement)) {
            // Header effects run before every test (see `build_while_loop`).
            let mut guarded = prefix;
            guarded.push(If::new(
                Unary::new(loop_condition, UnaryOperation::Not).reduce_condition(),
                Block::from(vec![Statement::Break(ast::Break {})]),
                Block::default(),
            ).into());
            guarded.extend(body.0);
            body = guarded;
            loop_condition = Literal::Boolean(true).into();
        } else {
            output.extend(prefix.0);
        }
        output.push(ast::While::new(loop_condition, body).into());
        output.push(If::new(RValue::Local(flag), adapter.block, Block::default()).into());
        Some(PathResult {
            block: output,
            next: Some(info.join),
        })
    }

    fn build_loop(
        &mut self,
        info: &LoopInfo,
        context: Option<&LoopContext<'_>>,
    ) -> Option<PathResult> {
        // A post-loop re-entry tail can only be lowered as a top-level
        // `while true` wrapper.  Inside an enclosing loop, returning `next =
        // None` would escape the nested path and alter the parent's control
        // flow, so keep the conservative generic-for lowering there.
        let result = self.build_loop_inner_with_reentry(info, context.is_none(), context);
        if result.is_none() {
            self.trace_unsupported("loop", info.init, Some(info.join));
        }
        result
    }

    /// Prove a post-loop tail that either terminates or re-enters this
    /// generic-for's preparation block.  Luau emits this shape when a source
    /// `while true` wraps a `for`: an iteration can break to the tail,
    /// exhaustion reaches the same tail, and the tail prepares the next
    /// iterator.  Every node/edge is checked before AST construction.
    fn reentry_tail(&self, info: &LoopInfo) -> Option<ReentryTail> {
        if info.while_condition.is_some() {
            return None;
        }
        let mut scoped_locals = info.res_locals.clone();
        if let Some(numeric) = &info.numeric {
            scoped_locals.extend([numeric.counter.clone(), numeric.initial_counter.clone()]);
            let init = self
                .function
                .block(info.init)?
                .iter()
                .find_map(|s| s.as_num_for_init())?;
            scoped_locals.extend([
                init.limit.0.as_local()?.clone(),
                init.step.0.as_local()?.clone(),
            ]);
        }
        let mut nodes = FxHashSet::default();
        let mut work = vec![info.join];
        let mut reenters = false;
        while let Some(current) = work.pop() {
            if current == info.init {
                reenters = true;
                continue;
            }
            if !self.analysis.reachable.contains(&current)
                || info.nodes.contains(&current)
                || !nodes.insert(current)
            {
                return None;
            }
            let block = self.function.block(current)?;
            // A re-entry tail that reads one of the generic-for result
            // registers needs the value that was live before the first
            // iteration (for example `tail = FindFirstChild(...); while
            // tail do ...`).  The generic-for builder deliberately exports
            // those registers into fresh locals initialized to `nil`; this
            // wrapper has no transfer slot to seed them from the preheader.
            // Reject the shape until that seed assignment is represented,
            // rather than silently turning a non-empty loop into `while nil`.
            if block.iter().any(|statement| {
                statement
                    .values_read()
                    .into_iter()
                    .any(|read| scoped_locals.iter().any(|local| local == read))
                    || statement_captures_any(statement, &scoped_locals)
            }) {
                return None;
            }
            if block.iter().any(|statement| {
                matches!(
                    statement,
                    Statement::GenericForInit(_)
                        | Statement::GenericForNext(_)
                        | Statement::NumForInit(_)
                        | Statement::NumForNext(_)
                )
            }) {
                return None;
            }
            let successors = self.function.successor_blocks(current).collect_vec();
            let edges = self.function.edges(current).collect_vec();
            match successors.as_slice() {
                [] => {
                    // A terminal tail without an explicit return is merely
                    // function fallthrough.  Wrapping it in `while true`
                    // would turn that fallthrough into an infinite loop.
                    // Require a real return and keep any preceding prefix
                    // linear so the wrapper owns exactly the proven tail.
                    if !matches!(block.last(), Some(Statement::Return(_)))
                        || block
                            .iter()
                            .take(block.len().saturating_sub(1))
                            .any(|statement| !is_linear_statement(statement))
                    {
                        return None;
                    }
                }
                [target] => {
                    if edges.len() != 1
                        || edges[0].target() != *target
                        || edges[0].weight().branch_type != BranchType::Unconditional
                        || !edges[0].weight().arguments.is_empty()
                        || block
                            .iter()
                            .any(|statement| !is_linear_statement(statement))
                    {
                        return None;
                    }
                    work.push(*target);
                }
                [_, _] => {
                    let Some(if_statement) = block.last().and_then(|statement| statement.as_if())
                    else {
                        return None;
                    };
                    if !if_statement.then_block.lock().is_empty()
                        || !if_statement.else_block.lock().is_empty()
                        || block
                            .iter()
                            .take(block.len().saturating_sub(1))
                            .any(|statement| !is_linear_statement(statement))
                        || edges.len() != 2
                        || edges.iter().any(|edge| !edge.weight().arguments.is_empty())
                    {
                        return None;
                    }
                    let (then_edge, else_edge) = self.function.conditional_edges(current)?;
                    if then_edge.weight().branch_type != BranchType::Then
                        || else_edge.weight().branch_type != BranchType::Else
                    {
                        return None;
                    }
                    work.push(then_edge.target());
                    work.push(else_edge.target());
                }
                _ => return None,
            }
        }
        if !reenters {
            return None;
        }
        // The join may be entered from the generic body and its exhaustion
        // adapter only.  Every later tail node must have all predecessors in
        // the tail; otherwise a sibling branch could execute it without
        // passing through this loop's enclosing iteration.
        for node in &nodes {
            if self
                .function
                .predecessor_blocks(*node)
                .filter(|predecessor| self.analysis.reachable.contains(predecessor))
                .any(|predecessor| {
                    if *node == info.join {
                        !info.nodes.contains(&predecessor)
                            && predecessor != info.normal_exit
                            && !self.is_body_exit_adapter(info, predecessor, *node)
                    } else {
                        !nodes.contains(&predecessor)
                    }
                })
            {
                return None;
            }
        }
        Some(ReentryTail { nodes })
    }

    /// Prove that a linear block immediately before the re-entry tail is the
    /// unique adapter for an explicit body-side break.  Such a block is not
    /// part of the loop's FORGLOOP body region, but it is still semantically
    /// owned by the loop and must be allowed as a predecessor of its join.
    fn is_body_exit_adapter(&self, info: &LoopInfo, node: NodeIndex, target: NodeIndex) -> bool {
        if info.nodes.contains(&node) || node == info.normal_exit {
            return false;
        }
        let Some(block) = self.function.block(node) else {
            return false;
        };
        if block.is_empty()
            || block.iter().any(|statement| {
                !is_linear_statement(statement)
                    || matches!(statement, Statement::Assign(assign) if assign.prefix)
            })
        {
            return false;
        }
        let edges = self.function.edges(node).collect_vec();
        if edges.len() != 1
            || edges[0].target() != target
            || edges[0].weight().branch_type != BranchType::Unconditional
            || !edges[0].weight().arguments.is_empty()
        {
            return false;
        }
        let predecessors = self
            .function
            .predecessor_blocks(node)
            .filter(|predecessor| self.analysis.reachable.contains(predecessor))
            .collect_vec();
        !predecessors.is_empty()
            && predecessors
                .iter()
                .all(|predecessor| info.nodes.contains(predecessor))
    }

    /// Build a previously proven re-entry tail.  Branch rewrites must agree
    /// exactly; a path-sensitive export would need a richer result than this
    /// wrapper can carry and remains unsupported.
    fn build_reentry_tail(
        &mut self,
        current: NodeIndex,
        init: NodeIndex,
        allowed: &FxHashSet<NodeIndex>,
        stack: &mut FxHashSet<NodeIndex>,
    ) -> Option<ReentryTailResult> {
        if current == init {
            return Some(ReentryTailResult {
                block: Block::default(),
                reenters: true,
                terminates: false,
            });
        }
        if !allowed.contains(&current) || !stack.insert(current) || !self.visited.insert(current) {
            return None;
        }
        let block = self.function.block(current)?;
        let successors = self.function.successor_blocks(current).collect_vec();
        let edges = self.function.edges(current).collect_vec();
        match successors.as_slice() {
            [] => {
                if !matches!(block.last(), Some(Statement::Return(_)))
                    || block
                        .iter()
                        .take(block.len().saturating_sub(1))
                        .any(|statement| !is_linear_statement(statement))
                {
                    return None;
                }
                Some(ReentryTailResult {
                    block: block
                        .iter()
                        .cloned()
                        .map(|statement| self.rewrite_statement(statement))
                        .collect_vec()
                        .into(),
                    reenters: false,
                    terminates: true,
                })
            }
            [target] => {
                if edges.len() != 1
                    || edges[0].target() != *target
                    || edges[0].weight().branch_type != BranchType::Unconditional
                    || !edges[0].weight().arguments.is_empty()
                {
                    return None;
                }
                let mut result = self.build_reentry_tail(*target, init, allowed, stack)?;
                let mut output: Block = block
                    .iter()
                    .cloned()
                    .map(|statement| self.rewrite_statement(statement))
                    .collect_vec()
                    .into();
                output.extend(result.block.0);
                result.block = output;
                Some(result)
            }
            [_, _] => {
                let if_statement = block.last()?.as_if()?.clone();
                if !if_statement.then_block.lock().is_empty()
                    || !if_statement.else_block.lock().is_empty()
                {
                    return None;
                }
                let (then_edge, else_edge) = self.function.conditional_edges(current)?;
                if then_edge.weight().branch_type != BranchType::Then
                    || else_edge.weight().branch_type != BranchType::Else
                    || !then_edge.weight().arguments.is_empty()
                    || !else_edge.weight().arguments.is_empty()
                {
                    return None;
                }
                let base_rewrite = self.rewrite.clone();
                let then_result =
                    self.build_reentry_tail(then_edge.target(), init, allowed, stack)?;
                let then_rewrite = self.rewrite.clone();
                self.rewrite = base_rewrite.clone();
                let else_result =
                    self.build_reentry_tail(else_edge.target(), init, allowed, stack)?;
                let else_rewrite = self.rewrite.clone();
                if then_rewrite != else_rewrite {
                    return None;
                }
                let mut output: Block = block
                    .iter()
                    .take(block.len().saturating_sub(1))
                    .cloned()
                    .map(|statement| self.rewrite_statement(statement))
                    .collect_vec()
                    .into();
                let mut condition = self.rewrite_rvalue(if_statement.condition.clone());
                let mut then_block = then_result.block;
                let mut else_block = else_result.block;
                simplify_conditional(&mut condition, &mut then_block, &mut else_block);
                output.push(If::new(condition, then_block, else_block).into());
                Some(ReentryTailResult {
                    block: output,
                    reenters: then_result.reenters || else_result.reenters,
                    terminates: then_result.terminates || else_result.terminates,
                })
            }
            _ => None,
        }
    }

    /// Move the exhaustion-only boolean write that the compiler places after
    /// a generic-for before the loop itself when lowering a re-entry wrapper.
    ///
    /// A FORGLOOP body can break directly to the shared join, bypassing the
    /// normal-exhaustion adapter.  Emitting that adapter's `flag = true`
    /// unconditionally after the source-level `for` would therefore erase a
    /// body-side `flag = false` and make the tail take the wrong branch.  The
    /// write is safe to move only for the narrow sentinel shape below: one
    /// trailing `local = true`, the tail's first condition reads that exact
    /// local, no pre-loop/body code reads or captures it, and body writes are
    /// exclusively `local = false`.  Any other adapter remains fail-closed.
    fn move_reentry_reset_before_for(&self, generic: &mut Block, tail: &Block) -> Option<()> {
        fn block_reads_or_captures(block: &Block, local: &RcLocal) -> bool {
            block.iter().any(|statement| {
                statement
                    .values_read()
                    .into_iter()
                    .any(|read| read == local)
                    || statement_captures_any(statement, std::slice::from_ref(local))
                    || match statement {
                        Statement::If(node) => {
                            block_reads_or_captures(&node.then_block.lock(), local)
                                || block_reads_or_captures(&node.else_block.lock(), local)
                        }
                        Statement::While(node) => {
                            block_reads_or_captures(&node.block.lock(), local)
                        }
                        Statement::Repeat(node) => {
                            block_reads_or_captures(&node.block.lock(), local)
                        }
                        Statement::NumericFor(node) => {
                            block_reads_or_captures(&node.block.lock(), local)
                        }
                        Statement::GenericFor(node) => {
                            block_reads_or_captures(&node.block.lock(), local)
                        }
                        _ => false,
                    }
            })
        }

        fn is_bool_assignment(statement: &Statement, local: &RcLocal, value: bool) -> bool {
            matches!(
                statement,
                Statement::Assign(assign)
                    if assign.left.len() == 1
                        && assign.right.len() == 1
                        && !assign.prefix
                        && !assign.parallel
                        && assign.left[0].as_local() == Some(local)
                        && matches!(assign.right[0], RValue::Literal(Literal::Boolean(v)) if v == value)
            )
        }

        fn block_has_bad_writes(block: &Block, local: &RcLocal) -> bool {
            block.iter().any(|statement| {
                (statement
                    .values_written()
                    .into_iter()
                    .any(|written| written == local)
                    && !is_bool_assignment(statement, local, false))
                    || match statement {
                        Statement::If(node) => {
                            block_has_bad_writes(&node.then_block.lock(), local)
                                || block_has_bad_writes(&node.else_block.lock(), local)
                        }
                        Statement::While(node) => block_has_bad_writes(&node.block.lock(), local),
                        Statement::Repeat(node) => block_has_bad_writes(&node.block.lock(), local),
                        Statement::NumericFor(node) => {
                            block_has_bad_writes(&node.block.lock(), local)
                        }
                        Statement::GenericFor(node) => {
                            block_has_bad_writes(&node.block.lock(), local)
                        }
                        _ => false,
                    }
            })
        }

        fn block_writes_local(block: &Block, local: &RcLocal) -> bool {
            block.iter().any(|statement| {
                statement
                    .values_written()
                    .into_iter()
                    .any(|written| written == local)
                    || match statement {
                        Statement::If(node) => {
                            block_writes_local(&node.then_block.lock(), local)
                                || block_writes_local(&node.else_block.lock(), local)
                        }
                        Statement::While(node) => block_writes_local(&node.block.lock(), local),
                        Statement::Repeat(node) => block_writes_local(&node.block.lock(), local),
                        Statement::NumericFor(node) => {
                            block_writes_local(&node.block.lock(), local)
                        }
                        Statement::GenericFor(node) => {
                            block_writes_local(&node.block.lock(), local)
                        }
                        _ => false,
                    }
            })
        }

        fn block_has_unanchored_false_write(
            block: &Block,
            local: &RcLocal,
            allowed_intervening: Option<&RcLocal>,
        ) -> bool {
            block.0.iter().enumerate().any(|(index, statement)| {
                let false_write = is_bool_assignment(statement, local, false);
                let anchored = false_write && {
                    let mut suffix = block.0.get(index + 1..).unwrap_or_default().iter();
                    loop {
                        let Some(next) = suffix.find(|next| !is_ignorable(next)) else {
                            break false;
                        };
                        if matches!(next, Statement::Break(_)) {
                            break true;
                        }
                        if allowed_intervening
                            .is_some_and(|allowed| is_bool_assignment(next, allowed, false))
                        {
                            continue;
                        }
                        break false;
                    }
                };
                (false_write && !anchored)
                    || match statement {
                        Statement::If(node) => {
                            block_has_unanchored_false_write(
                                &node.then_block.lock(),
                                local,
                                allowed_intervening,
                            ) || block_has_unanchored_false_write(
                                &node.else_block.lock(),
                                local,
                                allowed_intervening,
                            )
                        }
                        Statement::While(node) => block_writes_local(&node.block.lock(), local),
                        Statement::Repeat(node) => block_writes_local(&node.block.lock(), local),
                        Statement::NumericFor(node) => {
                            block_writes_local(&node.block.lock(), local)
                        }
                        Statement::GenericFor(node) => {
                            block_writes_local(&node.block.lock(), local)
                        }
                        _ => false,
                    }
            })
        }

        /// Remove the compiler's private exhaustion sentinel write when it is
        /// immediately before a break.  In the re-entry shape the source
        /// value write (`result = false`) is followed by this private write
        /// (`exhausted = false`) and only then by `break`; accepting the
        /// sentinel as part of the proof lets us move the real result reset
        /// before the `for` without changing the break path.
        fn remove_guard_false_before_break(block: &mut Block, guard: &RcLocal) -> usize {
            let mut removed = 0;
            let mut index = 0;
            while index < block.0.len() {
                match &mut block.0[index] {
                    Statement::If(node) => {
                        removed += remove_guard_false_before_break(
                            &mut node.then_block.lock(),
                            guard,
                        );
                        removed += remove_guard_false_before_break(
                            &mut node.else_block.lock(),
                            guard,
                        );
                        index += 1;
                    }
                    statement if is_bool_assignment(statement, guard, false) => {
                        let anchored = block
                            .0
                            .get(index + 1..)
                            .unwrap_or_default()
                            .iter()
                            .find(|next| !is_ignorable(next))
                            .is_some_and(|next| matches!(next, Statement::Break(_)));
                        if anchored {
                            block.0.remove(index);
                            removed += 1;
                        } else {
                            index += 1;
                        }
                    }
                    _ => index += 1,
                }
            }
            removed
        }

        fn count_bool_assignments(block: &Block, local: &RcLocal, value: bool) -> usize {
            block.iter().fold(0, |count, statement| {
                count
                    + usize::from(is_bool_assignment(statement, local, value))
                    + match statement {
                        Statement::If(node) => {
                            count_bool_assignments(&node.then_block.lock(), local, value)
                                + count_bool_assignments(&node.else_block.lock(), local, value)
                        }
                        // A private exhaustion sentinel captured by a nested
                        // loop is not owned by this generic-for; reject such
                        // a shape instead of moving its write across scope.
                        Statement::While(node) => {
                            count_bool_assignments(&node.block.lock(), local, value)
                        }
                        Statement::Repeat(node) => {
                            count_bool_assignments(&node.block.lock(), local, value)
                        }
                        Statement::NumericFor(node) => {
                            count_bool_assignments(&node.block.lock(), local, value)
                        }
                        Statement::GenericFor(node) => {
                            count_bool_assignments(&node.block.lock(), local, value)
                        }
                        _ => 0,
                    }
            })
        }

        fn count_local_writes(block: &Block, local: &RcLocal) -> usize {
            block.iter().fold(0, |count, statement| {
                count
                    + usize::from(
                        statement
                            .values_written()
                            .into_iter()
                            .any(|written| written == local),
                    )
                    + match statement {
                        Statement::If(node) => {
                            count_local_writes(&node.then_block.lock(), local)
                                + count_local_writes(&node.else_block.lock(), local)
                        }
                        Statement::While(node) => count_local_writes(&node.block.lock(), local),
                        Statement::Repeat(node) => count_local_writes(&node.block.lock(), local),
                        Statement::NumericFor(node) => {
                            count_local_writes(&node.block.lock(), local)
                        }
                        Statement::GenericFor(node) => {
                            count_local_writes(&node.block.lock(), local)
                        }
                        _ => 0,
                    }
            })
        }

        let mut for_index = generic
            .0
            .iter()
            .position(|statement| matches!(statement, Statement::GenericFor(_)))?;
        // Most wrappers have no exhaustion adapter to reposition.  Their
        // proven tail already follows the loop on every exit path.
        if generic.0.len() == for_index + 1 {
            return Some(());
        }
        // The generic builder protects normal-exhaustion adapters with its
        // own `exhausted` flag.  A re-entry sentinel is the one narrow case
        // where that adapter is intentionally moved before the loop; unwrap
        // the guard after proving it contains exactly the sentinel write.
        // CutsceneUtil has one extra compiler write to that private flag on
        // the body-side break (`result=false; exhausted=false; break`).  Keep
        // the distinction between the semantic result local and that private
        // guard so only the proven sentinel writes are removed below.
        let mut wrapped_guard: Option<RcLocal> = None;
        if generic.0.len() == for_index + 2 {
            let guarded_reset = match generic.0.get(for_index + 1) {
                Some(Statement::If(node))
                    if node.else_block.lock().is_empty()
                        && node.then_block.lock().len() == 1
                        && matches!(node.condition, RValue::Local(_)) =>
                {
                    let then_block = node.then_block.lock();
                    then_block.0.first().cloned().and_then(|statement| {
                        let guard = match &node.condition {
                            RValue::Local(local) => local,
                            _ => unreachable!(),
                        };
                        if is_bool_assignment(&statement, guard, true) {
                            None
                        } else if matches!(statement, Statement::Assign(_)) {
                            // A guarded result reset is valid only when the
                            // branch consists of one literal-true local
                            // assignment.  Return it below after recording
                            // the separate exhausted flag.
                            let valid = matches!(
                                &statement,
                                Statement::Assign(assign)
                                    if assign.left.len() == 1
                                        && assign.right.len() == 1
                                        && !assign.prefix
                                        && !assign.parallel
                                        && assign.left[0].as_local().is_some()
                                        && matches!(assign.right[0], RValue::Literal(Literal::Boolean(true)))
                            );
                            if valid {
                                if let Statement::Assign(assign) = &statement {
                                    if assign.left[0].as_local() != Some(guard) {
                                        wrapped_guard = Some(guard.clone());
                                    }
                                }
                                Some(statement)
                            } else {
                                None
                            }
                        } else {
                            None
                        }
                    })
                }
                _ => None,
            };
            if let Some(reset) = guarded_reset {
                generic.0.pop();
                generic.0.push(reset);
            }
        }
        // The adapter must consist of exactly one sentinel write.  Moving a
        // call or any additional assignment would change observable order on
        // body-side breaks.
        if generic.0.len() != for_index + 2 {
            return None;
        }
        let reset = generic.0.get(for_index + 1)?.clone();
        let Statement::Assign(assign) = &reset else {
            return None;
        };
        if assign.left.len() != 1
            || assign.right.len() != 1
            || assign.prefix
            || assign.parallel
            || assign.left[0].as_local().is_none()
            || !matches!(assign.right[0], RValue::Literal(Literal::Boolean(true)))
        {
            return None;
        }
        let local = assign.left[0].as_local()?.clone();
        let tail_local = match tail.0.first()? {
            Statement::If(node) => match &node.condition {
                RValue::Local(condition_local) => condition_local,
                _ => return None,
            },
            _ => return None,
        };
        if *tail_local != local {
            return None;
        }
        let prefix = Block::from(generic.0[..for_index].to_vec());
        if block_reads_or_captures(&prefix, &local)
            || block_writes_local(&prefix, &local)
            || block_writes_local(tail, &local)
            || statement_captures_any(&reset, std::slice::from_ref(&local))
        {
            return None;
        }
        if let Some(guard) = wrapped_guard.clone() {
            // The private guard must be initialized exactly once before the
            // loop and must never be read/captured by the iterator or body.
            // Its only body write is the false assignment immediately before
            // this loop's break; otherwise moving it would alter a visible
            // cell or a nested-loop protocol.
            let guard_shape_valid = {
                let Statement::GenericFor(for_loop) = &generic.0[for_index] else {
                    return None;
                };
                count_local_writes(&prefix, &guard) == 1
                    && count_bool_assignments(&prefix, &guard, true) == 1
                    && count_bool_assignments(&prefix, &guard, false) == 0
                    && !block_reads_or_captures(&prefix, &guard)
                    && !for_loop
                        .right
                        .iter()
                        .any(|value| value.values_read().into_iter().any(|read| read == &guard))
                    && !for_loop
                        .right
                        .iter()
                        .any(|value| rvalue_captures_any(value, std::slice::from_ref(&guard)))
                    && !block_reads_or_captures(&for_loop.block.lock(), &guard)
                    && count_bool_assignments(&for_loop.block.lock(), &guard, false) == 1
                    && count_bool_assignments(&for_loop.block.lock(), &guard, true) == 0
                    && !block_has_bad_writes(&for_loop.block.lock(), &guard)
                    && !block_has_unanchored_false_write(&for_loop.block.lock(), &guard, None)
            };
            if !guard_shape_valid {
                return None;
            }
            // Drop the guard's pre-loop initialization and body-side write;
            // both are compiler protocol, not source-visible state.  The
            // suffix guarded reset was already normalized to `local=true`.
            let init_index = generic
                .0
                .iter()
                .position(|statement| is_bool_assignment(statement, &guard, true))?;
            generic.0.remove(init_index);
            for_index -= usize::from(init_index < for_index);
            let Statement::GenericFor(for_loop) = &mut generic.0[for_index] else {
                return None;
            };
            if remove_guard_false_before_break(&mut for_loop.block.lock(), &guard) != 1 {
                return None;
            }
            // `for_loop` was only borrowed to strip the guard.  Continue with
            // the existing semantic-result checks below using the adjusted
            // index and block.
        }
        // The iterator RHS and body must not observe the reset value.  The
        // body may only clear it to false on a break path.
        let Statement::GenericFor(for_loop) = &generic.0[for_index] else {
            return None;
        };
        if for_loop
            .right
            .iter()
            .any(|value| value.values_read().into_iter().any(|read| read == &local))
            || for_loop
                .right
                .iter()
                .any(|value| rvalue_captures_any(value, std::slice::from_ref(&local)))
            || block_reads_or_captures(&for_loop.block.lock(), &local)
            || block_has_bad_writes(&for_loop.block.lock(), &local)
            || block_has_unanchored_false_write(
                &for_loop.block.lock(),
                &local,
                wrapped_guard.as_ref(),
            )
        {
            return None;
        }
        let reset = generic.0.remove(for_index + 1);
        generic.0.insert(for_index, reset);
        Some(())
    }

    fn build_reentry_loop(&mut self, info: &LoopInfo, tail: ReentryTail) -> Option<PathResult> {
        let generic = match self.build_loop_inner_with_reentry(info, false, None) {
            Some(generic) => generic,
            None => return None,
        };
        if generic.next != Some(info.join) {
            return None;
        }
        let mut stack = FxHashSet::default();
        let tail_result =
            match self.build_reentry_tail(info.join, info.init, &tail.nodes, &mut stack) {
                Some(result) => result,
                None => return None,
            };
        if !tail_result.reenters {
            return None;
        }
        let mut generic = generic.block;
        // Numeric lowering already requires an empty exhaustion adapter and
        // ends in its source loop.  Only generic sentinel adapters move.
        if info.numeric.is_none()
            && self
                .move_reentry_reset_before_for(&mut generic, &tail_result.block)
                .is_none()
        {
            return None;
        }
        let mut body = generic;
        body.extend(tail_result.block.0);
        Some(PathResult {
            block: Block::from(vec![
                ast::While::new(RValue::Literal(Literal::Boolean(true)), body).into(),
            ]),
            next: None,
        })
    }

    fn build_loop_inner(&mut self, info: &LoopInfo) -> Option<PathResult> {
        self.build_loop_inner_with_reentry(info, true, None)
    }

    fn build_loop_inner_with_reentry(
        &mut self,
        info: &LoopInfo,
        allow_reentry: bool,
        outer: Option<&LoopContext<'_>>,
    ) -> Option<PathResult> {
        if allow_reentry {
            let tail = self.reentry_tail(info);
            if let Some(tail) = tail {
                let result = self.build_reentry_loop(info, tail);
                if result.is_none() {
                    self.trace_unsupported("reentry-loop", info.init, Some(info.join));
                }
                return result;
            }
        }
        if info.while_condition.is_some() {
            return self.build_while_loop(info, outer);
        }
        if info.numeric.is_some() {
            return self.build_numeric_loop(info);
        }
        if !self.visited.insert(info.init) {
            return None;
        }
        let init_block = self.function.block(info.init)?;
        if block_has_rewritten_closure(init_block, &self.rewrite) {
            return None;
        }
        let init_index = init_block
            .iter()
            .position(|statement| statement.as_generic_for_init().is_some())?;
        let init_edges = self.function.edges(info.init).collect_vec();
        if init_edges.len() != 1
            || init_edges[0].target() != info.header
            || !matches!(
                init_edges[0].weight().branch_type,
                cfg::block::BranchType::Unconditional
            )
        {
            return None;
        }
        // The two FORGLOOP exits are consumed by the source-level `for`
        // node itself.  Their edge-local phi copies would have to be placed
        // before either the body entry or the exhaustion adapter; emitting
        // them in the surrounding path would be too late.  Reject this shape
        // until those two protocol ports have explicit transfer slots.
        if self
            .function
            .edges(info.header)
            .any(|edge| !edge.weight().arguments.is_empty())
        {
            return None;
        }
        // Optimized Luau may leave a small, pure setup suffix in the same
        // FORGPREP block after the marker (for example `local seen = {}`).
        // The source `for` evaluates its iterator expression before this
        // suffix in the bytecode, so moving the suffix before the emitted
        // `for` is only legal when it is total/pure and independent of the
        // iterator RHS. Calls, metamethod-sensitive expressions, dynamic
        // table keys, and data dependencies remain fail-closed.
        let init_suffix = init_block
            .iter()
            .skip(init_index + 1)
            .filter(|statement| !is_ignorable(statement))
            .cloned()
            .collect_vec();
        // A suffix is emitted before the source-level `for`, so accept it only
        // after the explicit purity/dependency/cell checks below prove that
        // this tuple-staging commute cannot change an observable event.  The
        // checks reject calls, reads, protocol/result aliases, protected or
        // captured writes, and every non-local assignment.
        if init_suffix
            .iter()
            .any(|statement| !is_reorderable_for_init_suffix(statement))
        {
            return self.reject_unsafe(UnsafeStructureReason::ForInitSuffixOrder);
        }
        if init_block
            .iter()
            .take(init_index)
            .any(|statement| !is_linear_statement(statement))
        {
            return None;
        }
        let mut output: Block = init_block
            .iter()
            .take(init_index)
            .cloned()
            .map(|statement| self.rewrite_statement(statement))
            .collect_vec()
            .into();
        let right_reads = info
            .right
            .iter()
            .flat_map(|value| value.values_read())
            .cloned()
            .collect::<FxHashSet<_>>();
        let right_captures = info
            .right
            .iter()
            .fold(FxHashSet::default(), |mut captures, value| {
                // Only reference captures retain a mutable cell identity.
                // `Upvalue::Copy` snapshots the value at closure construction,
                // so rebinding that local in the init suffix cannot be
                // observed through the iterator RHS.
                collect_rvalue_ref_captures(value, &mut captures);
                captures
            });
        let pre_init_captures = self
            .analysis
            .ref_captured_locals_before_init(self.function, info.init);
        // A total/pure suffix expression may read an ordinary local when the
        // iterator RHS cannot observe or mutate that local.  The previous
        // read-free restriction rejected common optimizer output such as
        // `local count = flag and 2 or 1`, even though the value-flow proof
        // below establishes that `flag` is independent of the iterator tuple.
        // Captured locals remain fail-closed because an indirect callable RHS
        // has no effect summary precise enough to prove their stability.
        if init_suffix.iter().any(|statement| {
            statement
                .values_read()
                .into_iter()
                .any(|read| pre_init_captures.contains(read) || right_captures.contains(read))
        }) {
            return None;
        }
        if init_suffix.iter().any(|statement| {
            statement.values_written().into_iter().any(|written| {
                right_reads.contains(written) || self.protected_locals.contains(written)
            })
        }) {
            return None;
        }
        if init_suffix.iter().any(|statement| {
            statement
                .values_written()
                .into_iter()
                .any(|written| right_captures.contains(written))
        }) {
            // A closure in the iterator RHS may observe this cell while the
            // iterator is prepared.  Moving the suffix write before that call
            // would change the captured value.  Captures that occur only in
            // the loop body are safe: the suffix already executes before the
            // first FORGLOOP iteration, so moving it before the source-level
            // `for` preserves the value seen when those closures are created.
            return self.reject_unsafe(UnsafeStructureReason::CapturedCellReorder);
        }
        // The RHS can call through an existing local closure.  Since this
        // structurer cannot summarize indirect callable effects precisely,
        // keep any write to a closure-captured cell established before this
        // preparation fail-closed.  Closures created only in the loop body or
        // after it cannot observe the iterator call and are safe to ignore.
        if init_suffix.iter().any(|statement| {
            statement
                .values_written()
                .into_iter()
                .any(|written| pre_init_captures.contains(written))
        }) {
            return self.reject_unsafe(UnsafeStructureReason::CapturedCellReorder);
        }
        output.extend(
            init_suffix
                .iter()
                .cloned()
                .map(|statement| self.rewrite_statement(statement)),
        );
        let mut exports = self.exports_for(info);
        let adapters = match self.normal_adapter_nodes(info, &info.res_locals, &exports) {
            Some(adapters) => adapters,
            None => {
                self.trace_unsupported(
                    "generic-exhaustion-adapter",
                    info.normal_exit,
                    Some(info.join),
                );
                return None;
            }
        };
        let loop_owned_cells = self.captured_result_is_loop_owned(info, &exports);
        if self.has_ref_captured_result(info) && !loop_owned_cells {
            return self.reject_unsafe(UnsafeStructureReason::CapturedLoopResultRef);
        }
        // Keep a source-visible outer cell when it is a parameter, is used by
        // later closures, or receives writes on a bypass/continuation path.
        // The VM result is emitted as a private for-binding; explicit exit
        // copies publish it to the original cell. This avoids rewriting any
        // closure body or making sibling paths share a branch-local export.
        let preserve_export_bindings = self.has_unsafe_export_write(info, &exports, &adapters)
            || self.has_unsafe_captured_result_escape(info)
            || exports
                .iter()
                .any(|(local, _)| self.protected_locals.contains(local));
        let mut iteration_bindings = FxHashMap::default();
        if preserve_export_bindings {
            for (local, private) in &exports {
                if info.nodes.iter().any(|node| {
                    self.function.block(*node).is_some_and(|block| {
                        block.iter().any(|statement| {
                            statement_captures_any(statement, std::slice::from_ref(local))
                        })
                    }) || self.function.edges(*node).any(|edge| {
                        edge.weight().arguments.iter().any(|(_, value)| {
                            rvalue_captures_any(value, std::slice::from_ref(local))
                        })
                    })
                }) {
                    return None;
                }
                iteration_bindings.insert(local.clone(), private.clone());
            }
        }
        let failed_obligation = [
            (
                !preserve_export_bindings
                    && self.has_unsafe_export_write(info, &exports, &adapters),
                "generic-export-write",
            ),
            (
                exports
                    .iter()
                    .any(|(local, _)| self.rewrite.contains_key(local)),
                "generic-export-reuse",
            ),
            (
                self.has_unsafe_captured_result_write(info),
                "generic-captured-result-write",
            ),
            (
                !preserve_export_bindings && self.has_unsafe_captured_result_escape(info),
                "generic-captured-result-escape",
            ),
        ]
        .into_iter()
        .find_map(|(failed, reason)| failed.then_some(reason));
        if let Some(reason) = failed_obligation {
            self.trace_unsupported(reason, info.header, Some(info.join));
            return None;
        }
        if preserve_export_bindings {
            for (local, export) in &mut exports {
                *export = local.clone();
            }
        }
        for (_, export) in exports.iter().filter(|_| !preserve_export_bindings) {
            output.push(
                Assign::new(vec![LValue::Local(export.clone())], vec![RValue::Literal(
                    Literal::Nil,
                )])
                .into(),
            );
        }
        if !self.visited.insert(info.header) {
            return None;
        }
        let header = self.function.block(info.header)?;
        if header
            .iter()
            .take(header.len().saturating_sub(1))
            .any(|statement| !is_ignorable(statement))
        {
            return None;
        }
        let next = header.last()?.as_generic_for_next()?;
        let init_locals = init_block
            .get(init_index)?
            .as_generic_for_init()?
            .0
            .left
            .iter()
            .map(LValue::as_local)
            .collect::<Option<Vec<_>>>()?;
        if next.res_locals.len() != info.res_locals.len()
            || init_locals.len() != 3
            || next.generator != RValue::Local(init_locals[0].clone())
            || next.state != RValue::Local(init_locals[1].clone())
            || next.control != init_locals[2].clone()
        {
            return None;
        }
        let protocol_locals = [
            init_locals[0].clone(),
            init_locals[1].clone(),
            init_locals[2].clone(),
        ];
        // Edge-local SSA transfers are ordinary source assignments only when
        // their values are visible to the source-level construct.  A
        // FORGLOOP updates the hidden control register as part of the VM
        // iterator protocol; materialising an edge argument that reads or
        // writes any protocol local would turn that hidden update into a
        // visible assignment (or feed a stale visible value back into the
        // next iterator call).  In particular, a body -> header backedge can
        // carry a phi copy into `control`; there is no source `for` transfer
        // slot at that point, so reject the candidate until the protocol edge
        // effects are modelled explicitly.
        let edge_touches_protocol = |edge: &BlockEdge| {
            edge.arguments.iter().any(|(destination, value)| {
                protocol_locals
                    .iter()
                    .any(|protocol| protocol == destination)
                    || value
                        .values_read()
                        .into_iter()
                        .any(|read| protocol_locals.iter().any(|protocol| protocol == read))
                    || rvalue_captures_any(value, &protocol_locals)
            })
        };
        // The init marker evaluates the iterator RHS in its block.  An
        // init -> header phi copy executes only after that evaluation, but a
        // source-shaped `for` has no pre-loop transfer slot: emitting it in
        // the surrounding path would run it before the RHS, while emitting it
        // in the body would run it once per iteration.  Reject every such
        // transfer until tuple staging gives it an exact placement.
        if !init_edges[0].weight().arguments.is_empty() {
            return self.reject_unsafe(UnsafeStructureReason::ForInitEdgeTransferOrder);
        }
        if self.analysis.proof_nodes(self.function, protocol_locals.iter().map(RcLocal::stable_id),
            PROOF_READ | PROOF_WRITE | PROOF_CAPTURE).iter().any(|node| {
            self.function
                .edges(*node)
                .any(|edge| edge_touches_protocol(edge.weight()))
        }) {
            return self.reject_unsafe(UnsafeStructureReason::ForProtocolEdgeTransfer);
        }
        if init_suffix.iter().any(|statement| {
            statement
                .values_read()
                .into_iter()
                .chain(statement.values_written())
                .any(|local| {
                    protocol_locals.iter().any(|protocol| protocol == local)
                        || info.res_locals.iter().any(|result| result == local)
                })
                || statement_captures_any(statement, &protocol_locals)
        }) {
            return None;
        }
        // Export rewrites are intentionally persistent after a loop so later
        // straight-line code observes the live-out binding.  A subsequent
        // loop must nevertheless never reuse one of those SSA identities:
        // doing so would rewrite its own iterator/result references to the
        // previous loop's export and silently merge two distinct lexical
        // cells (especially visible through a closure in the second body).
        if protocol_locals
            .iter()
            .chain(info.res_locals.iter())
            .any(|local| self.rewrite.contains_key(local))
        {
            return None;
        }
        // Function parameters and existing upvalue cells must retain their
        // scope. A source `for` introduces fresh loop
        // bindings for its result tuple and hides the VM protocol locals;
        // accepting an SSA register that aliases one of those protected
        // cells would turn a parameter/upvalue mutation into a shadowed local
        // and change what callers or closures observe after the loop.
        if protocol_locals
            .iter()
            .chain(info.res_locals.iter())
            .any(|local| {
                self.protected_locals.contains(local)
                    && !(iteration_bindings.contains_key(local)
                        && (self.function.parameters.contains(local)
                            || self.function.local_capture_bindings.contains(local)))
                    && !(info.res_locals.contains(local)
                        && loop_owned_cells
                        && info.origin.is_some_and(|origin| {
                            self.function
                                .iteration_capture_proofs
                                .get(local)
                                .is_some_and(|proofs| proofs.contains(&origin.id()))
                        }))
            })
        {
            self.trace_unsupported("generic-protected-binding", info.header, Some(info.join));
            return None;
        }
        // Result registers are distinct VM slots from the iterator protocol
        // tuple.  If malformed SSA/local rewriting aliases one of them, a
        // source `for` would introduce a child-scoped binding that shadows a
        // live generator/state/control value; rejecting the candidate is the
        // only semantics-preserving choice.
        if next.res_locals.iter().any(|lvalue| {
            lvalue
                .as_local()
                .is_none_or(|result| protocol_locals.iter().any(|protocol| protocol == result))
        }) || info.res_locals.iter().enumerate().any(|(index, result)| {
            info.res_locals
                .iter()
                .skip(index + 1)
                .any(|other| other == result)
        }) {
            return None;
        }
        // `GenericFor` intentionally hides the VM iterator protocol.  The
        // FORGLOOP instruction nevertheless updates its hidden control
        // register on every iteration, so a read/capture of generator/state/
        // control anywhere outside the two marker statements cannot be
        // represented by ordinary source syntax without changing its value.
        // Reject the whole shape instead of silently emitting a stale local.
        let touches_protocol = |statement: &Statement| {
            statement
                .values_read()
                .into_iter()
                .chain(statement.values_written())
                .any(|local| protocol_locals.iter().any(|protocol| protocol == local))
                || statement_captures_any(statement, &protocol_locals)
        };
        if self.analysis.proof_nodes(self.function, protocol_locals.iter().map(RcLocal::stable_id),
            PROOF_READ | PROOF_WRITE | PROOF_CAPTURE).iter().any(|node| {
            *node != info.header
                && *node != info.init
                && self
                    .function
                    .block(*node)
                    .is_some_and(|block| block.iter().any(touches_protocol))
        }) {
            return None;
        }
        if init_block.iter().take(init_index).any(touches_protocol)
            || init_block
                .iter()
                .any(|statement| statement_captures_any(statement, &protocol_locals))
            || init_block
                .iter()
                .find_map(|statement| statement.as_generic_for_init())
                .is_some_and(|init| {
                    init.values_read()
                        .into_iter()
                        .any(|local| protocol_locals.iter().any(|protocol| protocol == local))
                })
        {
            return None;
        }
        if info.nodes.iter().any(|node| {
            *node != info.header
                && self.function.block(*node).is_some_and(|block| {
                    block.iter().any(|statement| {
                        statement.values_written().into_iter().any(|written| {
                            protocol_locals.iter().any(|protocol| written == protocol)
                        })
                    })
                })
        }) {
            return None;
        }
        // A result register must not be captured by a closure before loop
        // entry: a post-loop rewrite would then change which cell that closure
        // observes.  Ordinary writes before init are allowed when the loop is
        // conditionally bypassed; the bypass arm copies that incoming value to
        // the fresh export.  Writes in the init suffix remain rejected by the
        // suffix protocol checks below.
        // Walk backwards from the init rather than relying only on dominance:
        // a closure created on one branch of a preheader need not dominate the
        // init, but it is still able to retain the old register.
        if self.has_unsafe_pre_init_result_capture(info, &adapters, init_index) {
            return None;
        }
        // An exhaustion adapter is a post-loop CFG path.  Source-level
        // `break` exits the loop before that path, so retain a small,
        // source-readable sentinel to guard the adapter when the body has an
        // explicit break.  The flag is local to this lowered loop and is
        // never used as a dispatcher/state-machine program counter.
        let exhaustion_flag = (!adapters.is_empty()).then(RcLocal::default);
        if let Some(flag) = &exhaustion_flag {
            output.push(
                Assign::new(
                    vec![LValue::Local(flag.clone())],
                    vec![RValue::Literal(Literal::Boolean(true))],
                )
                .into(),
            );
        }
        let context = LoopContext {
            info,
            exports: &exports,
            exhaustion_flag: exhaustion_flag.clone(),
            shared_adapters: &adapters,
            results: &info.res_locals,
            adapter_entry: None,
        };
        // The iterator RHS is evaluated before the loop body.  Capture its
        // rewrite environment now; nested loops in the body may introduce
        // exports for locals that happen to share an SSA identity, but those
        // exports must not retroactively rewrite the outer iterator setup.
        let mut right: Vec<RValue> = info
            .right
            .iter()
            .cloned()
            .map(|value| self.rewrite_rvalue(value))
            .collect();
        // Generalized iteration (`for k, v in table do`) is lowered as a
        // three-value iterator tuple with two synthetic nil operands.  Those
        // operands are VM protocol details, not source expressions; retaining
        // them would print `in table, nil, nil`, which is legal-looking but
        // not source-like and invokes the wrong iterator protocol at runtime.
        if matches!(
            info.origin.map(|origin| origin.prep_kind),
            Some(ast::ForPrepKind::Generic)
        ) && right.len() == 3
            && right[1..]
                .iter()
                .all(|value| matches!(value, RValue::Literal(Literal::Nil)))
            && !info.origin.is_some_and(|origin| origin.explicit_nil_args)
            && !matches!(
                right.first(),
                Some(RValue::Call(_) | RValue::VarArg(_) | RValue::Select(_))
            )
        {
            right.truncate(1);
        }
        self.rewrite.extend(iteration_bindings.clone());
        let body_result = if info.body_entry == info.normal_exit {
            // The compiler's unconditional-break shape aliases the body and
            // follow targets.  Do not walk the follow block into the loop;
            // materialise the source-level break and let the outer path visit
            // that block after the loop.
            PathResult {
                block: {
                    let mut block = Block::default();
                    if let Some(flag) = &exhaustion_flag {
                        block.push(
                            Assign::new(
                                vec![LValue::Local(flag.clone())],
                                vec![RValue::Literal(Literal::Boolean(false))],
                            )
                            .into(),
                        );
                    }
                    block.push(Statement::Break(ast::Break {}).into());
                    block
                },
                next: Some(info.join),
            }
        } else {
            match self.build_path(info.body_entry, Some(info.header), Some(&context)) {
                Some(result) => result,
                None => return None,
            }
        };
        // A terminal body path (e.g. `return value`) has no successor.  It is
        // still a valid source-level loop body; the outer path resumes at the
        // exhaustion join for any remaining CFG path.
        if body_result.next != Some(info.header)
            && body_result.next != Some(info.join)
            && body_result.next.is_some()
        {
            return None;
        }
        // A direct normal-exit block is also the join when the FORGLOOP
        // exhaustion edge has no separate adapter node.  If a body-side
        // `break` can reach that same block, any result-register write there
        // is path-sensitive: the exhaustion path may need a nil/phi value,
        // while the break path must retain the value selected in the body.
        // There is no source-level slot to condition that write in this
        // direct shape, so reject it rather than emitting an unconditional
        // copy that erases the break result (the Forge/GameModifiers/
        // Disassembly nil-phi CFGs).
        let direct_normal_exit = adapters.is_empty() && info.normal_exit == info.join;
        if direct_normal_exit
            && block_has_owned_break(&body_result.block)
            && self.function.block(info.normal_exit).is_some_and(|block| {
                block.iter().any(|statement| {
                    info.res_locals.iter().any(|local| {
                        statement.values_written().into_iter().any(|written| {
                            written == local && !Self::is_nil_assignment(statement, local)
                        })
                    })
                })
            })
        {
            return None;
        }
        let mut body = body_result.block;
        strip_trailing_continues(&mut body);
        let iteration_locals = info
            .res_locals
            .iter()
            .map(|local| iteration_bindings.get(local).unwrap_or(local).clone())
            .collect();
        let mut generic_for = GenericFor::new(iteration_locals, right, body);
        generic_for.origin = info.origin;
        output.push(generic_for.into());
        for local in iteration_bindings.keys() {
            self.rewrite.remove(local);
        }
        // Exhaustion adapters run after the VM FORGLOOP marker and may copy a
        // live result register (for example, the lower interpolation
        // candidate) into the value consumed by the post-loop join.  Apply
        // the fresh export mapping while materialising those adapter writes;
        // otherwise the copy lands in the hidden loop binding and the
        // source-like join still observes the export's initial nil.
        let mut adapter_rewrite = self.rewrite.clone();
        for (local, export) in &exports {
            adapter_rewrite.insert(local.clone(), export.clone());
        }
        // A result is nil after exhaustion without a store when it is the
        // loop's own binding (dead after it) or a fresh export, nil until a
        // `break` writes it. An outer cell the loop only publishes to
        // (`iteration_bindings`) holds its value from before the loop, which
        // is nil only when nothing else ever stores into it.
        let implicit_nil = info
            .res_locals
            .iter()
            .filter(|local| !iteration_bindings.contains_key(*local) || self.nil_on_loop_entry(info, local, &adapters))
            .collect_vec();
        let mut adapter_output = Block::default();
        for node in adapters {
            // Preserve source-visible linear statements on an exhaustion
            // adapter (for example, clearing a sentinel used by an enclosing
            // while condition), except nil stores to results that are nil
            // there anyway (`implicit_nil`).
            if let Some(block) = self.function.block(node) {
                adapter_output.extend(
                    block
                        .iter()
                        .filter(|statement| {
                            !implicit_nil.iter().any(|local| Self::is_nil_assignment(statement, local))
                        })
                        .cloned()
                        .map(|statement| {
                            let mut statement = statement;
                            for local in statement.values_read_mut() {
                                if let Some(replacement) = adapter_rewrite.get(local) {
                                    *local = replacement.clone();
                                }
                            }
                            for local in statement.values_written_mut() {
                                if let Some(replacement) = adapter_rewrite.get(local) {
                                    *local = replacement.clone();
                                }
                            }
                            statement
                        }),
                );
            }
            // A body-side break may legally share the normal-exhaustion
            // adapter (for example, a compiler-generated `result = nil`
            // block can be the target of both the header's Else edge and a
            // nested condition).  The break path has already consumed that
            // node and emitted its statements; consuming it a second time
            // would reject a semantically valid CFG.  Any other duplicate is
            // still rejected by build_path/build_exit_adapter before this
            // point.
            self.visited.insert(node);
        }
        if !adapter_output.0.is_empty() {
            if let Some(flag) = exhaustion_flag {
                output.push(If::new(RValue::Local(flag), adapter_output, Block::default()).into());
            } else {
                output.extend(adapter_output.0);
            }
        }
        for (local, export) in exports.iter().filter(|_| !preserve_export_bindings) {
            self.rewrite.insert(local.clone(), export.clone());
        }
        Some(PathResult {
            block: output,
            next: Some(info.join),
        })
    }

    fn build_path(
        &mut self,
        start: NodeIndex,
        stop: Option<NodeIndex>,
        context: Option<&LoopContext<'_>>,
    ) -> Option<PathResult> {
        let result = self.build_path_inner(start, stop, context);
        if result.is_none() {
            self.trace_unsupported("path", start, stop);
        }
        result
    }

    /// Keep failed proof locations visible without changing the public routing
    /// result or enabling the much larger full-CFG dump.
    fn trace_unsupported(&self, reason: &str, node: NodeIndex, stop: Option<NodeIndex>) {
        if ast::env_flag!("MEDAL_DEBUG_RESTRUCTURE") {
            eprintln!(
                "source-like unsupported id={} shared_tail={} reason={} node={} stop={:?}",
                self.function.id,
                self.allow_shared_tail,
                reason,
                node.index(),
                stop.map(|node| node.index()),
            );
        }
    }

    fn build_path_inner(
        &mut self,
        start: NodeIndex,
        stop: Option<NodeIndex>,
        context: Option<&LoopContext<'_>>,
    ) -> Option<PathResult> {
        self.build_path_inner_with_entry(start, stop, context, false)
    }

    fn build_path_inner_with_entry(
        &mut self,
        start: NodeIndex,
        stop: Option<NodeIndex>,
        context: Option<&LoopContext<'_>>,
        mut enter_header: bool,
    ) -> Option<PathResult> {
        let mut output = Block::default();
        let mut current = start;
        loop {
            let entering = std::mem::take(&mut enter_header);
            if !entering
                && (Some(current) == stop || context.is_some_and(|ctx| current == ctx.info.header))
            {
                return Some(PathResult {
                    block: output,
                    next: Some(current),
                });
            }
            if self.analysis.loops_by_header.contains_key(&current)
                || self.analysis.numeric_loops_by_header.contains_key(&current)
            {
                self.trace_unsupported("unowned-loop-header", current, stop);
                return None;
            }
            // A shared return can be reached by sequential loops as well as
            // sibling branches. It has no continuation or declarations to
            // claim twice, so each incoming path may emit its own return.
            if !self.visited.insert(current)
                && !is_return_block(self.function, current)
                && !is_copyable_store_block(self.function, current)
            {
                self.trace_unsupported("revisited-node", current, stop);
                return None;
            }
            if let Some(info) = self
                .analysis
                .while_loops_by_header
                .get(&current)
                .filter(|_| !entering)
                .or_else(|| self.analysis.loops_by_init.get(&current))
                .or_else(|| self.analysis.numeric_loops_by_init.get(&current))
                .cloned()
            {
                // A nested loop whose exit is the enclosing loop's own exit is
                // the source `inner loop; break`: Luau threads the jump of the
                // `break` after the inner loop, so every inner exit targets the
                // parent's exit directly. Each exit leaves the inner loop and
                // the following `break` leaves the parent.
                let breaks_enclosing = context.is_some_and(|ctx| {
                    info.join == ctx.info.join && !ctx.info.nodes.contains(&info.join)
                });
                if let Some(ctx) = context {
                    // Otherwise a source-level nested loop may only join back
                    // inside its enclosing loop.  If the inferred join is
                    // elsewhere outside the enclosing region, emitting an
                    // inner `break` would execute only one Luau `break` and
                    // accidentally continue the parent.  Reject the shape so
                    // the semantics-preserving fallback handles the outer
                    // escape explicitly.
                    if !info.nodes.is_subset(&ctx.info.nodes)
                        || !(ctx.info.nodes.contains(&info.join) || breaks_enclosing)
                    {
                        self.trace_unsupported("nested-loop-outside-owner", current, stop);
                        return None;
                    }
                }
                self.visited.undo_insert(current);
                let nested = match self.build_loop(&info, context) {
                    Some(nested) => nested,
                    None => return None,
                };
                output.extend(nested.block.0);
                let Some(next) = nested.next else {
                    // A terminal structured loop (currently the proven
                    // generic-for re-entry wrapper) owns the remainder of
                    // this path.  Preserve its terminal result instead of
                    // rejecting it via `?` on `next`.
                    return Some(PathResult {
                        block: output,
                        next: None,
                    });
                };
                if let Some(ctx) = context.filter(|_| breaks_enclosing) {
                    self.push_body_break(&mut output, ctx);
                    return Some(PathResult {
                        block: output,
                        next: Some(ctx.info.join),
                    });
                }
                current = next;
                continue;
            }
            let block = self.function.block(current)?;
            if block_has_rewritten_closure(block, &self.rewrite) {
                self.trace_unsupported("rewritten-closure", current, stop);
                return None;
            }
            if block.iter().any(|statement| {
                matches!(
                    statement,
                    Statement::GenericForInit(_) | Statement::GenericForNext(_)
                )
            }) {
                self.trace_unsupported("unowned-for-marker", current, stop);
                return None;
            }
            let successors = self.function.successor_blocks(current).collect_vec();
            match successors.as_slice() {
                [] => {
                    if block.iter().enumerate().any(|(index, statement)| {
                        !is_linear_statement(statement)
                            && !(index + 1 == block.len()
                                && matches!(statement, Statement::Return(_)))
                    }) {
                        // A structured statement here owns mutable nested
                        // blocks, but this path has no CFG branch metadata with
                        // which to rebuild those blocks.  In particular,
                        // `If::values_read/values_written` intentionally only
                        // expose the condition, so copying it would make loop
                        // export/liveness analysis unsound.  Let the existing
                        // semantics-preserving structurer handle the shape.
                        self.trace_unsupported("nonlinear-terminal", current, stop);
                        return None;
                    }
                    output.extend(
                        block
                            .iter()
                            .cloned()
                            .map(|statement| self.rewrite_statement(statement)),
                    );
                    if context.is_some() && !block_ends_terminal(&output) {
                        // CFG fallthrough terminates the function. Inside a
                        // source loop it needs an explicit return, otherwise
                        // falling out of the body would start another step.
                        output.push(ast::Return::default().into());
                    }
                    return Some(PathResult {
                        block: output,
                        next: None,
                    });
                }
                [target] => {
                    let edges = self.function.edges(current).collect_vec();
                    if edges.len() != 1
                        || edges[0].target() != *target
                        || edges[0].weight().branch_type != BranchType::Unconditional
                    {
                        // A one-successor block is only a straight-line
                        // region when its edge is explicitly unconditional;
                        // accepting a malformed Then/Else edge would erase
                        // branch semantics while still looking readable.
                        self.trace_unsupported("invalid-linear-edge", current, stop);
                        return None;
                    }
                    if block
                        .iter()
                        .any(|statement| !is_linear_statement(statement))
                    {
                        // Do not pass through a pre-structured If/loop when
                        // the CFG has only one successor.  Its nested body is
                        // not represented by this edge and cannot safely be
                        // rewritten under a loop-result export map.
                        self.trace_unsupported("nonlinear-single-successor", current, stop);
                        return None;
                    }
                    output.extend(
                        block
                            .iter()
                            .cloned()
                            .map(|statement| self.rewrite_statement(statement)),
                    );
                    output.extend(self.edge_transfer(edges[0].weight(), &self.rewrite)?.0);
                    if let Some(ctx) = context {
                        // A legitimate inner `break` may first land in a
                        // linear adapter block that belongs to an enclosing
                        // loop.  Ownership is proven by `build_exit_adapter`
                        // below (single successor, no unsafe statements, and
                        // the exact inner join); rejecting every node inside
                        // an ancestor would reject the Pet-shaped CFG.
                        if *target == ctx.info.header {
                            // A straight-line backedge is ordinary loop
                            // fall-through, not an explicit source-level
                            // `continue`.  Conditional transfer arms still
                            // materialize `Continue` below, where it carries
                            // real branch-control information.
                            return Some(PathResult {
                                block: output,
                                next: Some(*target),
                            });
                        }
                        if !ctx.info.nodes.contains(target)
                            && self.external_region_reaches_header(*target, ctx)
                        {
                            // Proven continuation region whose PC envelope
                            // was widened away by an optimizer-generated
                            // shared tail.  It has no path to the loop join,
                            // so it is an ordinary source-level fallthrough
                            // to the next iteration rather than a break.
                            current = *target;
                            continue;
                        }
                        if ctx.adapter_entry == Some(*target) {
                            output.push(Statement::Break(ast::Break {}));
                            return Some(PathResult {
                                block: output,
                                next: Some(ctx.info.join),
                            });
                        }
                        if !ctx.info.nodes.contains(target) {
                            if *target != ctx.info.join && is_return_block(self.function, *target) {
                                let terminal = self.build_path(*target, None, Some(ctx))?;
                                output.extend(terminal.block.0);
                                return Some(PathResult { block: output, next: None });
                            }
                            // This edge originates in the loop body, not in
                            // the FORGLOOP header. Even when it happens to
                            // target the header's normal-exhaustion adapter,
                            // that adapter is part of the body break path and
                            // must execute before the break.
                            let adapter = self.build_exit_adapter(
                                *target,
                                ctx.info.join,
                                ctx,
                                Some(current),
                            )?;
                            output.extend(adapter.block.0);
                            // A one-successor break path bypasses
                            // `build_transfer_arm_inner`, so it marks the
                            // explicit break itself.  Without the flag write
                            // the normal-exhaustion adapter is emitted
                            // unconditionally and can overwrite a
                            // body-selected result (the Lerp/GameModifiers
                            // phi shapes).
                            self.push_body_break(&mut output, ctx);
                            return Some(PathResult {
                                block: output,
                                next: Some(ctx.info.join),
                            });
                        }
                    }
                    current = *target;
                }
                [_, _] => {
                    let if_statement = copy_if_terminator(block.last()?)?;
                    // The CFG owns the branch bodies.  A pre-populated AST
                    // body here would be discarded when we rebuild the If,
                    // so let the existing structurer handle that shape.
                    if !if_statement.then_block.lock().is_empty()
                        || !if_statement.else_block.lock().is_empty()
                    {
                        self.trace_unsupported("populated-conditional", current, stop);
                        return None;
                    }
                    // Branch order in a StableDiGraph is not semantic.  Always
                    // use the explicit Then/Else tags from the CFG edge.
                    let (then_edge, else_edge) = self.function.conditional_edges(current)?;
                    let then_target = then_edge.target();
                    let else_target = else_edge.target();
                    let prefix = block.iter().take(block.len() - 1).cloned().collect_vec();
                    if prefix
                        .iter()
                        .any(|statement| !is_linear_statement(statement))
                    {
                        self.trace_unsupported("nonlinear-conditional-prefix", current, stop);
                        return None;
                    }
                    let prefix = prefix
                        .into_iter()
                        .map(|statement| self.rewrite_statement(statement))
                        .collect_vec();
                    output.extend(prefix);
                    let conditional = self.build_conditional(
                        current,
                        if_statement,
                        then_target,
                        else_target,
                        context,
                        stop,
                    )?;
                    output.extend(conditional.block.0);
                    // A conditional consumes both arms up to their common
                    // post-dominator.  Continue at that join so a normal
                    // top-level diamond can be followed by its tail, and so a
                    // nested conditional can be followed by the rest of its
                    // enclosing loop body.  The loop/header stop check at the
                    // top of this loop turns the next boundary into the
                    // appropriate `PathResult` for the caller.
                    let Some(next) = conditional.next else {
                        return Some(PathResult {
                            block: output,
                            next: None,
                        });
                    };
                    current = next;
                }
                _ => return None,
            }
        }
    }

    /// Prove that every path from an owner-external target returns to the
    /// enclosing loop header before reaching its join or a terminal.  This
    /// is deliberately a small acyclic proof: cycles are rejected unless the
    /// cycle closes at the enclosing header, and nested loop headers are
    /// handled by their own typed region before this predicate is consulted.
    fn external_region_reaches_header(&self, start: NodeIndex, context: &LoopContext<'_>) -> bool {
        fn visit(
            builder: &Builder<'_>,
            node: NodeIndex,
            context: &LoopContext<'_>,
            active: &mut FxHashSet<NodeIndex>,
            memo: &mut FxHashMap<NodeIndex, bool>,
        ) -> bool {
            if node == context.info.header {
                return true;
            }
            if node == context.info.join || !builder.analysis.reachable.contains(&node) {
                return false;
            }
            if let Some(result) = memo.get(&node) {
                return *result;
            }
            if !active.insert(node) {
                return false;
            }
            let successors = builder.function.successor_blocks(node).collect_vec();
            let result = !successors.is_empty()
                && successors
                    .iter()
                    .all(|target| visit(builder, *target, context, active, memo));
            active.remove(&node);
            memo.insert(node, result);
            result
        }

        visit(
            self,
            start,
            context,
            &mut FxHashSet::default(),
            &mut FxHashMap::default(),
        )
    }

    fn build_exit_adapter(
        &mut self,
        start: NodeIndex,
        join: NodeIndex,
        context: &LoopContext<'_>,
        source: Option<NodeIndex>,
    ) -> Option<PathResult> {
        let mut output = Block::default();
        let mut current = start;
        let mut previous = source;
        let mut path_nodes = Vec::new();
        while current != join {
            let shared = context.shared_adapters.contains(&current);
            let copyable = is_copyable_store_block(self.function, current);
            if context.info.nodes.contains(&current) || (self.visited.contains(&current) && !shared && !copyable) {
                return None;
            }
            let predecessors = self
                .function
                .predecessor_blocks(current)
                .filter(|predecessor| self.analysis.reachable.contains(predecessor))
                .collect_vec();
            let unique_entry = previous
                .is_some_and(|expected| predecessors.len() == 1 && predecessors[0] == expected);
            let block = self.function.block(current)?;
            if block_has_rewritten_closure(block, &self.rewrite) {
                return None;
            }
            let trivia_or_nil = block.iter().all(|statement| {
                is_ignorable(statement)
                    || context
                        .info
                        .res_locals
                        .iter()
                        .any(|local| Self::is_nil_assignment(statement, local))
            });
            let linear_tail = unique_entry
                && block.iter().all(is_linear_statement)
                // A declaration in an adapter would be scoped to the
                // enclosing loop body when cloned behind `break`, while the
                // original CFG exposes it at the post-loop join.  Keep the
                // adapter fail-closed rather than producing an out-of-scope
                // or accidentally-global read after the loop.
                && !block.iter().any(|statement| {
                    matches!(statement, Statement::Assign(assign) if assign.prefix)
                })
                && !block.iter().any(|statement| {
                    matches!(
                        statement,
                        Statement::GenericForInit(_)
                            | Statement::GenericForNext(_)
                            | Statement::NumForInit(_)
                            | Statement::NumForNext(_)
                    )
                });
            let shared_copy = shared
                && block.iter().all(is_linear_statement)
                && !block.iter().any(|statement| {
                    matches!(statement, Statement::Assign(assign) if assign.prefix)
                        || statement.values_read().into_iter().any(|read| context.results.contains(read))
                        || statement_captures_any(statement, context.results)
                });
            if !trivia_or_nil && !linear_tail && !shared_copy && !copyable {
                return None;
            }
            let successors = self.function.successor_blocks(current).collect_vec();
            let edges = self.function.edges(current).collect_vec();
            if successors.len() != 1
                || edges.len() != 1
                || edges[0].target() != successors[0]
                || edges[0].weight().branch_type != BranchType::Unconditional
                || !edges[0].weight().arguments.is_empty()
            {
                return None;
            }
            path_nodes.push(current);
            output.extend(
                block
                    .iter()
                    .cloned()
                    .map(|statement| self.rewrite_statement(statement)),
            );
            output.extend(self.edge_transfer(edges[0].weight(), &self.rewrite)?.0);
            previous = Some(current);
            current = successors[0];
        }
        self.visited.extend(path_nodes);
        Some(PathResult {
            block: output,
            next: Some(join),
        })
    }

    fn build_conditional(
        &mut self,
        source: NodeIndex,
        statement: If,
        then_target: NodeIndex,
        else_target: NodeIndex,
        context: Option<&LoopContext<'_>>,
        stop: Option<NodeIndex>,
    ) -> Option<PathResult> {
        let result = self.build_conditional_inner(
            source,
            statement,
            then_target,
            else_target,
            context,
            stop,
        );
        if result.is_none() {
            self.trace_unsupported("conditional", source, stop);
        }
        result
    }

    fn reaches_in_iteration(&self, start: NodeIndex, join: NodeIndex, info: &LoopInfo) -> bool {
        let mut work = vec![start];
        let mut seen = FxHashSet::default();
        while let Some(node) = work.pop() {
            if node == join {
                return true;
            }
            if node == info.header || !info.nodes.contains(&node) || !seen.insert(node) {
                continue;
            }
            work.extend(self.function.successor_blocks(node));
        }
        false
    }

    /// `stop` is the node at which the enclosing path walk ends.  When one arm
    /// targets it directly, the conditional is a guard (`if c then ... end`)
    /// followed by the stop node rather than a diamond.
    fn build_conditional_inner(
        &mut self,
        source: NodeIndex,
        statement: If,
        then_target: NodeIndex,
        else_target: NodeIndex,
        context: Option<&LoopContext<'_>>,
        stop: Option<NodeIndex>,
    ) -> Option<PathResult> {
        if let Some(ctx) = context {
            // A common compiler diamond can expose a shared tail through one
            // arm of a nested conditional:
            //
            //     if outer then if inner then T else C end else T end
            //
            // The post-dominator of the outer arms is the enclosing loop
            // header (not `T`), so the ordinary path walk would consume `T`
            // once and then reject the second entry as already visited.  The
            // boolean equivalent `if outer and not inner then C else T end`
            // evaluates the same conditions (with short-circuiting) and lets
            // us consume each CFG region exactly once.  Apply this only when
            // the nested node is a pure conditional terminator and all four
            // edges carry no phi transfers; edge-sensitive variants remain
            // on the certified fallback path.
            if let Some((inner, common_target, alternate_target, inner_then_is_common)) =
                self.shared_tail_shape(source, then_target, else_target, ctx)
            {
                return self.build_shared_tail_conditional(
                    source,
                    statement,
                    then_target,
                    common_target,
                    inner,
                    alternate_target,
                    inner_then_is_common,
                    ctx,
                );
            }
            let inside_join =
                common_postdominator(&[then_target, else_target], &self.analysis.post_dominators)
                    .filter(|join| *join != ctx.info.header && ctx.info.nodes.contains(join))
                    // Exit-based post-dominance can reach a candidate only
                    // in a later iteration. That is not a join of the current
                    // arms; prefer their actual shared continuation instead.
                    .filter(|join| {
                        !ctx.info.whole_header
                            || (self.reaches_in_iteration(then_target, *join, ctx.info)
                                && self.reaches_in_iteration(else_target, *join, ctx.info))
                    });
            if let Some(join) = inside_join {
                return self.build_inside_join_conditional(
                    source,
                    &statement,
                    then_target,
                    else_target,
                    join,
                    ctx.info.whole_header,
                    ctx,
                );
            }
            // No post-dominator join exists when an arm terminates (`return`,
            // `break`, `continue`).  If the arms still share a tail inside the
            // loop, structure it once after the `if` instead of once per arm.
            // Candidate joins, earliest first: the shared node both arms flow
            // into, then the enclosing walk's own stop (an arm that does not
            // reach it must terminate).  Each attempt is rolled back on
            // failure.
            let stop_join = stop.filter(|join| {
                self.allow_shared_tail
                    && *join != ctx.info.header
                    && ctx.info.nodes.contains(join)
                    && self.may_guard_to(*join)
            });
            let candidates = [
                self.shared_tail_join(then_target, else_target, Some(ctx), stop),
                stop_join,
            ];
            let mut tried = None;
            for join in candidates.into_iter().flatten() {
                if tried == Some(join) {
                    continue;
                }
                tried = Some(join);
                let base_rewrite = self.rewrite.clone();
                let base_visited = self.visited.checkpoint();
                self.shared_joins.push(join);
                let result = self.build_inside_join_conditional(
                    source,
                    &statement,
                    then_target,
                    else_target,
                    join,
                    true,
                    ctx,
                );
                self.shared_joins.pop();
                if let Some(result) = result
                    // The continuation must still be able to start at the
                    // join: an arm may have consumed it through a nested
                    // region (for example a loop exit adapter).
                    && !self.visited.contains(&join)
                {
                    if ast::env_flag!("MEDAL_DEBUG_RESTRUCTURE") {
                        eprintln!(
                            "shared tail (loop): source={} join={}",
                            source.index(),
                            join.index()
                        );
                    }
                    return Some(result);
                }
                if ast::env_flag!("MEDAL_DEBUG_RESTRUCTURE") {
                    eprintln!(
                        "shared tail (loop) FAILED: source={} join={}",
                        source.index(),
                        join.index()
                    );
                }
                self.rewrite = base_rewrite;
                self.visited.restore(&base_visited);
            }
            let base_rewrite = self.rewrite.clone();
            let base_visited = self.visited.checkpoint();
            let then_edge = self
                .function
                .edges(source)
                .find(|edge| {
                    edge.target() == then_target && edge.weight().branch_type == BranchType::Then
                })?
                .weight()
                .clone();
            let then_transfer = self.edge_transfer(&then_edge, &base_rewrite)?;
            let then_result = self.build_transfer_arm(source, then_target, ctx)?;
            let mut then_rewrite = self.rewrite.clone();
            self.rewrite = base_rewrite.clone();
            let then_visited = self.visited.take_branch(&base_visited);
            let else_edge = self
                .function
                .edges(source)
                .find(|edge| {
                    edge.target() == else_target && edge.weight().branch_type == BranchType::Else
                })?
                .weight()
                .clone();
            let else_transfer = self.edge_transfer(&else_edge, &base_rewrite)?;
            let else_result = self.build_transfer_arm(source, else_target, ctx)?;
            let mut else_rewrite = self.rewrite.clone();
            let copied_cells = self.copied_cell_renames(&then_visited);
            self.visited.merge(then_visited);
            let continuation = (then_result.next == Some(ctx.info.header)
                || else_result.next == Some(ctx.info.header))
            .then_some(ctx.info.header);
            let both_reach_continuation = continuation.is_some_and(|join| {
                then_result.next == Some(join) && else_result.next == Some(join)
            });
            // `PathResult` carries one successor, while a loop conditional can
            // in reality have multiple terminal ports (for example,
            // `continue` on one arm and `break` on the other).  A rewrite
            // created by only one such arm cannot be published globally: the
            // non-reaching arm has no continuation environment to receive the
            // export, and the post-loop path is distinct from the header.
            // Reject the mixed-port rewrite before optional-gap materialization
            // so no assignment can be appended after a terminal statement.
            if !both_reach_continuation && then_rewrite != else_rewrite {
                return self.reject_unsafe(UnsafeStructureReason::LiveBranchRewrite);
            }
            let mut then_block = then_transfer;
            then_block.extend(then_result.block.0);
            let mut else_block = else_transfer;
            else_block.extend(else_result.block.0);
            rename_copied_cells(&mut else_block, &copied_cells);
            self.materialize_optional_export_gaps(
                &base_rewrite,
                &mut then_rewrite,
                &mut else_rewrite,
                continuation,
                both_reach_continuation,
                &mut then_block,
                &mut else_block,
            )?;
            self.rewrite =
                self.reconcile_rewrite(&base_rewrite, &then_rewrite, &else_rewrite, continuation)?;
            let mut condition = statement.condition.clone();
            for local in condition.values_read_mut() {
                if let Some(replacement) = base_rewrite.get(local) {
                    *local = replacement.clone();
                }
            }
            strip_terminal_continue(&mut then_block);
            strip_terminal_continue(&mut else_block);
            simplify_conditional(&mut condition, &mut then_block, &mut else_block);
            Some(PathResult {
                block: Block::from(vec![If::new(condition, then_block, else_block).into()]),
                next: Some(ctx.info.header),
            })
        } else {
            let join =
                common_postdominator(&[then_target, else_target], &self.analysis.post_dominators);
            if join.is_none() {
                // A returning arm has no common post-dominator with its
                // sibling.  When both arms still flow into one tail (or one
                // arm flows into the enclosing walk's stop while the other
                // terminates), build the arms up to that node and emit the
                // tail once after the `if`.  Each attempt is rolled back on
                // failure.
                let stop_join =
                    stop.filter(|join| self.allow_shared_tail && self.may_guard_to(*join));
                let candidates = [
                    self.shared_tail_join(then_target, else_target, None, stop),
                    stop_join,
                ];
                let mut tried = None;
                for shared in candidates.into_iter().flatten() {
                    if tried == Some(shared) {
                        continue;
                    }
                    tried = Some(shared);
                    let base_rewrite = self.rewrite.clone();
                    let base_visited = self.visited.checkpoint();
                    self.shared_joins.push(shared);
                    let result = self.build_plain_conditional(
                        source,
                        &statement,
                        then_target,
                        else_target,
                        Some(shared),
                        true,
                    );
                    self.shared_joins.pop();
                    if let Some(result) = result
                        && !self.visited.contains(&shared)
                    {
                        if ast::env_flag!("MEDAL_DEBUG_RESTRUCTURE") {
                            eprintln!(
                                "shared tail: source={} join={}",
                                source.index(),
                                shared.index()
                            );
                        }
                        return Some(result);
                    }
                    if ast::env_flag!("MEDAL_DEBUG_RESTRUCTURE") {
                        eprintln!(
                            "shared tail FAILED: source={} join={}",
                            source.index(),
                            shared.index()
                        );
                    }
                    self.rewrite = base_rewrite;
                    self.visited.restore(&base_visited);
                }
            }
            self.build_plain_conditional(source, &statement, then_target, else_target, join, false)
        }
    }

    /// One arm of a conditional whose arms meet at `join` inside the loop.
    /// An arm leaving the loop (to its exit port, or through an adapter to
    /// it) is a `break`: walked as a path it would put the code after the
    /// loop into the body, where the walk after the loop meets it again.
    /// When no break path is proven, the arm is walked as before (a terminal
    /// block only this arm enters).
    fn build_inside_arm(
        &mut self,
        source: NodeIndex,
        target: NodeIndex,
        join: NodeIndex,
        ctx: &LoopContext<'_>,
    ) -> Option<PathResult> {
        if target != ctx.info.header && !ctx.info.nodes.contains(&target) {
            let base_rewrite = self.rewrite.clone();
            let base_visited = self.visited.checkpoint();
            if let Some(result) = self.build_transfer_arm(source, target, ctx) {
                return Some(result);
            }
            self.rewrite = base_rewrite;
            self.visited.restore(&base_visited);
        }
        self.build_path(target, Some(join), Some(ctx))
    }

    /// Conditional inside a loop whose arms meet at `join` (a node owned by the
    /// loop).  With `shared_tail`, `join` was inferred from reachability rather
    /// than post-dominance, so an arm may terminate instead of reaching it.
    fn build_inside_join_conditional(
        &mut self,
        source: NodeIndex,
        statement: &If,
        then_target: NodeIndex,
        else_target: NodeIndex,
        join: NodeIndex,
        shared_tail: bool,
        ctx: &LoopContext<'_>,
    ) -> Option<PathResult> {
        // Rewrites created by a nested loop are path-sensitive.  Do
        // not let a loop that is only present in one arm leak its
        // export mapping into the other arm (or into the join).
        let base_rewrite = self.rewrite.clone();
        let base_visited = self.visited.checkpoint();
        let then_transfer = self.edge_transfer(
            self.function
                .edges(source)
                .find(|edge| {
                    edge.target() == then_target
                        && edge.weight().branch_type == BranchType::Then
                })?
                .weight(),
            &base_rewrite,
        )?;
        let then_result = self.build_inside_arm(source, then_target, join, ctx)?;
        let mut then_rewrite = self.rewrite.clone();
        self.rewrite = base_rewrite.clone();
        let then_visited = self.visited.take_branch(&base_visited);
        let else_transfer = self.edge_transfer(
            self.function
                .edges(source)
                .find(|edge| {
                    edge.target() == else_target
                        && edge.weight().branch_type == BranchType::Else
                })?
                .weight(),
            &base_rewrite,
        )?;
        let else_result = self.build_inside_arm(source, else_target, join, ctx)?;
        // A terminal arm has no path to the inside join.  Do not let
        // optional-export materialization mutate that arm before we
        // reject the mixed-port conditional: doing so would either
        // append a copy after `break`/`return` or make an unreachable
        // arm look as if it contributed to the join environment.
        let mut then_result = then_result;
        let mut else_result = else_result;
        if shared_tail {
            Self::seal_shared_tail_arm(&mut then_result, join, ctx.info.header);
            Self::seal_shared_tail_arm(&mut else_result, join, ctx.info.header);
        }
        if !Self::conditional_arms_join(Some(join), shared_tail, &then_result, &else_result) {
            return None;
        }
        let both_reach = then_result.next == Some(join) && else_result.next == Some(join);
        let mut else_rewrite = self.rewrite.clone();
        if !both_reach && then_rewrite != else_rewrite {
            // A terminal arm has no join environment to publish a rewrite
            // into; leave this shape to the ordinary arm builder.
            return None;
        }
        let copied_cells = self.copied_cell_renames(&then_visited);
        self.visited.merge(then_visited);
        let mut then_block = then_transfer;
        then_block.extend(then_result.block.0);
        let mut else_block = else_transfer;
        else_block.extend(else_result.block.0);
        rename_copied_cells(&mut else_block, &copied_cells);
        self.materialize_optional_export_gaps(
            &base_rewrite,
            &mut then_rewrite,
            &mut else_rewrite,
            Some(join),
            both_reach,
            &mut then_block,
            &mut else_block,
        )?;
        self.rewrite = self.reconcile_rewrite(
            &base_rewrite,
            &then_rewrite,
            &else_rewrite,
            Some(join),
        )?;
        let mut condition = statement.condition.clone();
        for local in condition.values_read_mut() {
            if let Some(replacement) = base_rewrite.get(local) {
                *local = replacement.clone();
            }
        }
        simplify_conditional(&mut condition, &mut then_block, &mut else_block);
        return Some(PathResult {
            block: Block::from(vec![If::new(condition, then_block, else_block).into()]),
            next: Some(join),
        });
    }

    /// Conditional outside any loop.  `join` is the structured join (or `None`
    /// when every arm terminates); with `shared_tail` an arm may terminate
    /// while the other reaches `join`.
    fn build_plain_conditional(
        &mut self,
        source: NodeIndex,
        statement: &If,
        then_target: NodeIndex,
        else_target: NodeIndex,
        join: Option<NodeIndex>,
        shared_tail: bool,
    ) -> Option<PathResult> {
        let base_rewrite = self.rewrite.clone();
        let base_visited = self.visited.checkpoint();
        let then_transfer = self.edge_transfer(
            self.function
                .edges(source)
                .find(|edge| {
                    edge.target() == then_target
                        && edge.weight().branch_type == BranchType::Then
                })?
                .weight(),
            &base_rewrite,
        )?;
        let then_result = self.build_path(then_target, join, None)?;
        let mut then_rewrite = self.rewrite.clone();
        self.rewrite = base_rewrite.clone();
        let then_visited = self.visited.take_branch(&base_visited);
        let else_transfer = self.edge_transfer(
            self.function
                .edges(source)
                .find(|edge| {
                    edge.target() == else_target
                        && edge.weight().branch_type == BranchType::Else
                })?
                .weight(),
            &base_rewrite,
        )?;
        let else_result = self.build_path(else_target, join, None)?;
        let mut else_rewrite = self.rewrite.clone();
        if !Self::conditional_arms_join(join, shared_tail, &then_result, &else_result) {
            return None;
        }
        let both_reach =
            join.is_some_and(|join| then_result.next == Some(join) && else_result.next == Some(join));
        if shared_tail && !both_reach && then_rewrite != else_rewrite {
            return None;
        }
        let copied_cells = self.copied_cell_renames(&then_visited);
        self.visited.merge(then_visited);
        let mut then_block = then_transfer;
        then_block.extend(then_result.block.0);
        let mut else_block = else_transfer;
        else_block.extend(else_result.block.0);
        rename_copied_cells(&mut else_block, &copied_cells);
        self.materialize_optional_export_gaps(
            &base_rewrite,
            &mut then_rewrite,
            &mut else_rewrite,
            join,
            both_reach,
            &mut then_block,
            &mut else_block,
        )?;
        self.rewrite =
            self.reconcile_rewrite(&base_rewrite, &then_rewrite, &else_rewrite, join)?;
        let mut condition = statement.condition.clone();
        for local in condition.values_read_mut() {
            if let Some(replacement) = base_rewrite.get(local) {
                *local = replacement.clone();
            }
        }
        simplify_conditional(&mut condition, &mut then_block, &mut else_block);
        Some(PathResult {
            block: Block::from(vec![If::new(condition, then_block, else_block).into()]),
            next: join,
        })
    }

    /// Earliest node reachable from both arms of a conditional such that the
    /// arms consume disjoint node sets before it.  Nodes already consumed are
    /// ignored; inside a loop the search stays within the loop's own nodes and
    /// never crosses the header.  Returns `None` when the arms share nothing
    /// (or when the shared region has no single entry).
    fn shared_tail_join(
        &self,
        then_target: NodeIndex,
        else_target: NodeIndex,
        ctx: Option<&LoopContext<'_>>,
        stop: Option<NodeIndex>,
    ) -> Option<NodeIndex> {
        if !self.allow_shared_tail {
            return None;
        }
        let allowed = |node: NodeIndex| {
            self.analysis.reachable.contains(&node)
                && !self.visited.contains(&node)
                && ctx.is_none_or(|ctx| node != ctx.info.header && ctx.info.nodes.contains(&node))
        };
        // Forward reachability that records but never expands `stop` (the
        // enclosing walk's end) and `candidate` (the join under test).
        let reach = |start: NodeIndex, candidate: Option<NodeIndex>| {
            #[cfg(test)]
            SHARED_TAIL_REACH_CALLS.with(|count| count.set(count.get() + 1));
            let mut seen = FxHashSet::default();
            let mut work = vec![start];
            while let Some(node) = work.pop() {
                #[cfg(test)]
                SHARED_TAIL_NODE_POPS.with(|count| count.set(count.get() + 1));
                if !allowed(node) || !seen.insert(node) {
                    continue;
                }
                if Some(node) == candidate || Some(node) == stop {
                    continue;
                }
                work.extend(self.function.successor_blocks(node));
            }
            seen
        };
        let then_all = reach(then_target, None);
        let else_all = reach(else_target, None);
        let mut common = then_all.intersection(&else_all).copied().collect_vec();
        if common.is_empty() || common.len() > 256 {
            return None;
        }
        common.sort_by_key(|node| node.index());
        let mut best: Option<(usize, NodeIndex)> = None;
        let mut viable: Option<FxHashSet<NodeIndex>> = None;
        for candidate in common {
            #[cfg(test)]
            let prune = !REFERENCE_SHARED_TAIL.with(std::cell::Cell::get);
            #[cfg(not(test))]
            let prune = true;
            if prune && viable.as_ref().is_some_and(|nodes| !nodes.contains(&candidate)) {
                continue;
            }
            // The continuation walk must be able to start at the join: a
            // loop header (generic/numeric/while) is only enterable through
            // its own init/region machinery.
            if self.analysis.loops_by_header.contains_key(&candidate)
                || self.analysis.numeric_loops_by_header.contains_key(&candidate)
                || self.analysis.while_loops_by_header.contains_key(&candidate)
            {
                continue;
            }
            let mut pre_then = reach(then_target, Some(candidate));
            let mut pre_else = reach(else_target, Some(candidate));
            pre_then.remove(&candidate);
            pre_else.remove(&candidate);
            if !pre_then.is_disjoint(&pre_else) {
                continue;
            }
            let size = pre_then.len() + pre_else.len();
            if best.is_none_or(|(best_size, _)| size < best_size) {
                best = Some((size, candidate));
            }
            // Once c passes the proof, any other valid join must occur in at
            // least one arm's pre-c set. Otherwise both arms have a path to c
            // avoiding that other join, so their prefixes still overlap at c.
            // Keep the original node order and proof for every viable join;
            // cycles may expose several valid candidates with different sizes.
            pre_then.extend(pre_else);
            viable = Some(pre_then);
        }
        best.map(|(_, join)| join)
    }

    /// Whether a conditional may use the enclosing walk's stop `join` as its
    /// guard target.  A one-statement terminal stop (`return x`) is not:
    /// duplicating it keeps every inlined copy of a body in the same shape for
    /// the de-inline pass.  The exception is the join of an enclosing
    /// shared-tail conditional, which is emitted once whatever its size -
    /// unless it returns a value its predecessors assign (`v = true` ...
    /// `return v`, an out-of-SSA phi): each arm would then assign `v` only for
    /// the return to be pushed back into the arm.
    fn may_guard_to(&self, join: NodeIndex) -> bool {
        !self.block_is_small_terminal(join)
            || (self.shared_joins.contains(&join) && !self.returns_path_value(join))
    }

    fn returns_path_value(&self, join: NodeIndex) -> bool {
        let Some(block) = self.function.block(join) else {
            return false;
        };
        let read = block
            .iter()
            .flat_map(|statement| statement.values_read())
            .collect::<FxHashSet<_>>();
        !read.is_empty()
            && self.function.predecessor_blocks(join).any(|predecessor| {
                self.function.block(predecessor).is_some_and(|block| {
                    block.iter().any(|statement| {
                        statement.values_written().into_iter().any(|local| read.contains(local))
                    })
                })
            })
    }

    /// A block with no successor whose only real statement is a `return` or
    /// `break`.
    fn block_is_small_terminal(&self, node: NodeIndex) -> bool {
        if self.function.successor_blocks(node).next().is_some() {
            return false;
        }
        let Some(block) = self.function.block(node) else {
            return false;
        };
        let mut statements = block.iter().filter(|statement| !is_ignorable(statement));
        matches!(
            (statements.next(), statements.next()),
            (Some(Statement::Return(_) | Statement::Break(_)), None)
        )
    }

    /// An arm that flows straight back to the loop header (no `stop` hit) is
    /// an explicit `continue` once a tail is emitted after the `if`.
    fn seal_shared_tail_arm(result: &mut PathResult, join: NodeIndex, header: NodeIndex) {
        if result.next == Some(header) && join != header && !block_ends_terminal(&result.block) {
            result.block.push(Statement::Continue(ast::Continue {}));
            result.next = None;
        }
    }

    /// Whether two conditional arms meet the structured join.  Without a
    /// shared tail both arms must reach `join`.  With a shared tail an arm may
    /// instead terminate (its block ends in `return`/`break`/`continue`) while
    /// the other reaches the join, so the tail is emitted exactly once.
    fn conditional_arms_join(
        join: Option<NodeIndex>,
        shared_tail: bool,
        then_result: &PathResult,
        else_result: &PathResult,
    ) -> bool {
        if !shared_tail {
            return then_result.next == join && else_result.next == join;
        }
        let arm_ok =
            |result: &PathResult| result.next == join || block_ends_terminal(&result.block);
        arm_ok(then_result)
            && arm_ok(else_result)
            && (then_result.next == join || else_result.next == join)
    }
    fn build_transfer_arm(
        &mut self,
        source: NodeIndex,
        target: NodeIndex,
        context: &LoopContext<'_>,
    ) -> Option<PathResult> {
        let result = self.build_transfer_arm_inner(source, target, context);
        result
    }

    fn build_transfer_arm_inner(
        &mut self,
        source: NodeIndex,
        target: NodeIndex,
        context: &LoopContext<'_>,
    ) -> Option<PathResult> {
        if target == context.info.header {
            return Some(PathResult {
                block: Block::from(vec![Statement::Continue(ast::Continue {}).into()]),
                next: Some(target),
            });
        }
        if context.info.nodes.contains(&target) {
            return self.build_path(target, Some(context.info.header), Some(context));
        }
        if target != context.info.join && is_return_block(self.function, target) {
            return self.build_path(target, None, Some(context));
        }
        if self.external_region_reaches_header(target, context) {
            return self.build_path(target, Some(context.info.header), Some(context));
        }
        // Do not reject an ancestor-owned adapter solely by set membership:
        // `build_exit_adapter` proves that it is the unique path from this
        // arm to the current loop join.  A direct ancestor escape cannot pass
        // that proof because its header has already been visited (and any
        // cycle/ambiguous path is rejected there).
        if context.adapter_entry == Some(target) {
            return Some(PathResult {
                block: Block::from(vec![Statement::Break(ast::Break {})]),
                next: Some(context.info.join),
            });
        }
        let mut block = Block::default();
        // This is a transfer from inside the loop body. A target equal to
        // `normal_exit` is still a body-side break and must run that adapter;
        // only the header's Else edge represents implicit exhaustion.
        let adapter = self.build_exit_adapter(target, context.info.join, context, Some(source))?;
        block.extend(adapter.block.0);
        self.push_body_break(&mut block, context);
        Some(PathResult {
            block,
            next: Some(context.info.join),
        })
    }

    /// Return the nested conditional shape described in
    /// [`build_conditional`].  The returned boolean records whether the
    /// nested Then edge reaches the shared outer-Else target; in that case
    /// the alternate branch is selected by `outer and not inner`.
    fn shared_tail_shape(
        &self,
        source: NodeIndex,
        inner_target: NodeIndex,
        common_target: NodeIndex,
        context: &LoopContext<'_>,
    ) -> Option<(If, NodeIndex, NodeIndex, bool)> {
        if inner_target == common_target || !context.info.nodes.contains(&inner_target) {
            return None;
        }
        // The rewrite consumes the nested conditional node, so `source` must be
        // its only entry. A nested loop header is also entered by its back
        // edge; folding its test into `outer and inner` would drop the loop.
        if self
            .function
            .predecessor_blocks(inner_target)
            .any(|predecessor| predecessor != source && self.analysis.reachable.contains(&predecessor))
        {
            return None;
        }
        let block = self.function.block(inner_target)?;
        let statement = block.last()?;
        if block
            .iter()
            .take(block.len().saturating_sub(1))
            .any(|statement| !is_ignorable(statement))
        {
            return None;
        }
        let inner = copy_if_terminator(statement)?;
        if !inner.then_block.lock().is_empty() || !inner.else_block.lock().is_empty() {
            return None;
        }
        let (then_edge, else_edge) = self.function.conditional_edges(inner_target)?;
        if !then_edge.weight().arguments.is_empty() || !else_edge.weight().arguments.is_empty() {
            return None;
        }
        let inner_then = then_edge.target();
        let inner_else = else_edge.target();
        let inner_then_is_common = inner_then == common_target;
        if !inner_then_is_common && inner_else != common_target {
            return None;
        }
        let alternate = if inner_then_is_common {
            inner_else
        } else {
            inner_then
        };
        if alternate == common_target || !context.info.nodes.contains(&alternate) {
            return None;
        }
        Some((inner, common_target, alternate, inner_then_is_common))
    }

    fn build_shared_tail_conditional(
        &mut self,
        source: NodeIndex,
        statement: If,
        inner_target: NodeIndex,
        common_target: NodeIndex,
        inner: If,
        alternate_target: NodeIndex,
        inner_then_is_common: bool,
        context: &LoopContext<'_>,
    ) -> Option<PathResult> {
        let base_rewrite = self.rewrite.clone();
        let outer_then = self
            .function
            .edges(source)
            .find(|edge| {
                edge.target() == inner_target && edge.weight().branch_type == BranchType::Then
            })?
            .weight()
            .clone();
        let outer_else = self
            .function
            .edges(source)
            .find(|edge| {
                edge.target() == common_target && edge.weight().branch_type == BranchType::Else
            })?
            .weight()
            .clone();
        if !outer_then.arguments.is_empty() || !outer_else.arguments.is_empty() {
            return None;
        }
        let (inner_then_edge, inner_else_edge) = self.function.conditional_edges(inner_target)?;
        let alternate_edge = if inner_then_is_common {
            inner_else_edge
        } else {
            inner_then_edge
        };
        if !alternate_edge.weight().arguments.is_empty() {
            return None;
        }

        // Build the alternate arm first, then the shared arm from the common
        // outer-Else target.  Both paths are required to reach this loop's
        // header; otherwise the one-successor PathResult cannot encode their
        // distinct terminal ports.
        let alternate_result = self.build_transfer_arm(source, alternate_target, context)?;
        let alternate_rewrite = self.rewrite.clone();
        self.rewrite = base_rewrite.clone();
        let common_result = self.build_transfer_arm(source, common_target, context)?;
        let common_rewrite = self.rewrite.clone();
        if alternate_result.next != common_result.next {
            return None;
        }
        let continuation = alternate_result.next;
        let mut alternate_block = alternate_result.block;
        let mut common_block = common_result.block;
        let mut alternate_map = alternate_rewrite;
        let mut common_map = common_rewrite;
        self.materialize_optional_export_gaps(
            &base_rewrite,
            &mut alternate_map,
            &mut common_map,
            continuation,
            continuation.is_some_and(|join| {
                alternate_result.next == Some(join) && common_result.next == Some(join)
            }),
            &mut alternate_block,
            &mut common_block,
        )?;
        self.rewrite =
            self.reconcile_rewrite(&base_rewrite, &alternate_map, &common_map, continuation)?;

        // The nested conditional node is consumed by this factoring rewrite,
        // not emitted as a statement.  Its block has no executable prefix by
        // construction; marking it visited prevents a later shared-tail walk
        // from trying to consume it again.
        self.visited.insert(inner_target);
        let mut outer_condition = statement.condition.clone();
        let mut inner_condition = inner.condition.clone();
        for local in outer_condition.values_read_mut() {
            if let Some(replacement) = base_rewrite.get(local) {
                *local = replacement.clone();
            }
        }
        for local in inner_condition.values_read_mut() {
            if let Some(replacement) = base_rewrite.get(local) {
                *local = replacement.clone();
            }
        }
        if inner_then_is_common {
            inner_condition = Unary::new(inner_condition, UnaryOperation::Not).reduce_condition();
        }
        let mut condition =
            Binary::new(outer_condition, inner_condition, ast::BinaryOperation::And)
                .reduce_condition();
        strip_terminal_continue(&mut alternate_block);
        strip_terminal_continue(&mut common_block);
        simplify_conditional(&mut condition, &mut alternate_block, &mut common_block);
        let output = Block::from(vec![
            If::new(condition, alternate_block, common_block).into(),
        ]);
        Some(PathResult {
            block: output,
            next: continuation,
        })
    }
}

fn is_ignorable(statement: &Statement) -> bool {
    matches!(statement, Statement::Comment(_) | Statement::Empty(_))
}

fn is_linear_statement(statement: &Statement) -> bool {
    matches!(
        statement,
        Statement::Call(_)
            | Statement::MethodCall(_)
            | Statement::Assign(_)
            | Statement::Close(_)
            | Statement::SetList(_)
            | Statement::Comment(_)
            | Statement::Empty(_)
    )
}

/// Detect a break owned by the current loop body.  Breaks nested inside an
/// already-structured loop target that inner loop, so recurse only through
/// conditionals here; descending into another loop would over-reject safe
/// adapter paths while still missing the path-sensitive direct break case.
fn block_has_owned_break(block: &Block) -> bool {
    block.iter().any(|statement| match statement {
        Statement::Break(_) => true,
        Statement::If(if_statement) => {
            block_has_owned_break(&if_statement.then_block.lock())
                || block_has_owned_break(&if_statement.else_block.lock())
        }
        _ => false,
    })
}

/// Rewrite the outer references of a while body whose condition register is
/// reused as a nested generic-for result.  Generic-for bodies have their own
/// result bindings and must not be rewritten; only the iterator RHS (which is
/// evaluated in the enclosing scope) observes the carried `current` value.
fn rewrite_while_carried_alias(
    block: &mut Block,
    condition_local: &RcLocal,
    carry_local: &RcLocal,
    current_local: &RcLocal,
) {
    let mut generic_seen = false;
    for statement in &mut block.0 {
        match statement {
            Statement::GenericFor(for_loop) => {
                for value in &mut for_loop.right {
                    for local in value.values_read_mut() {
                        if local == condition_local {
                            *local = current_local.clone();
                        }
                    }
                }
                generic_seen = true;
            }
            Statement::If(if_statement) => {
                for local in if_statement.condition.values_read_mut() {
                    if local == condition_local {
                        *local = current_local.clone();
                    }
                }
                rewrite_while_carried_alias(
                    &mut if_statement.then_block.lock(),
                    condition_local,
                    carry_local,
                    current_local,
                );
                rewrite_while_carried_alias(
                    &mut if_statement.else_block.lock(),
                    condition_local,
                    carry_local,
                    current_local,
                );
            }
            Statement::While(while_statement) => {
                for local in while_statement.condition.values_read_mut() {
                    if local == condition_local {
                        *local = current_local.clone();
                    }
                }
                rewrite_while_carried_alias(
                    &mut while_statement.block.lock(),
                    condition_local,
                    carry_local,
                    current_local,
                );
            }
            Statement::Repeat(repeat_statement) => {
                for local in repeat_statement.condition.values_read_mut() {
                    if local == condition_local {
                        *local = current_local.clone();
                    }
                }
                rewrite_while_carried_alias(
                    &mut repeat_statement.block.lock(),
                    condition_local,
                    carry_local,
                    current_local,
                );
            }
            Statement::Assign(assign)
                if generic_seen
                    && assign.left.len() == 1
                    && (assign.left[0].as_local() == Some(condition_local)
                        || assign.left[0].as_local() == Some(carry_local)) =>
            {
                // Keep ordinary post-loop assignments intact.  Their source
                // AST shape is indistinguishable from a compiler-generated
                // exhaustion adapter, and a historical `= nil` seed is not
                // provenance (nor is it killed reliably by the old helper).
                // Exact exhaustion-only copies are handled by the CFG-backed
                // builder before this rewrite runs.
                for local in assign.values_read_mut() {
                    if local == condition_local {
                        *local = current_local.clone();
                    }
                }
                for local in assign.values_written_mut() {
                    if local == condition_local {
                        *local = current_local.clone();
                    }
                }
            }
            _ => {
                for local in statement.values_read_mut() {
                    if local == condition_local {
                        *local = current_local.clone();
                    }
                }
                for local in statement.values_written_mut() {
                    if local == condition_local {
                        *local = current_local.clone();
                    }
                }
            }
        }
    }
}

/// Positive allow-list for statements that may be commuted across a generic
/// iterator preparation marker.  In particular, `Close` is intentionally not
/// included: it changes upvalue lifetime even though its `LocalRw` summary is
/// empty.  Calls, metamethod-sensitive writes, and indexed/global stores are
/// likewise rejected until iterator provenance/effects are available.
fn is_reorderable_for_init_suffix(statement: &Statement) -> bool {
    let Statement::Assign(assign) = statement else {
        return false;
    };
    !assign.left.is_empty()
        && assign
            .left
            .iter()
            .all(|left| matches!(left, LValue::Local(_)))
        && !assign.right.is_empty()
        && assign.right.iter().all(ast::is_total_pure)
}

/// Whether control cannot fall out of the end of `block`: its last real
/// statement is `return`/`break`/`continue`, or an `if` whose two arms both
/// end that way.
fn block_ends_terminal(block: &Block) -> bool {
    let Some(last) = block.iter().rev().find(|statement| !is_ignorable(statement)) else {
        return false;
    };
    match last {
        Statement::Return(_) | Statement::Break(_) | Statement::Continue(_) => true,
        Statement::If(if_statement) => {
            let then_block = if_statement.then_block.lock();
            let else_block = if_statement.else_block.lock();
            !then_block.is_empty()
                && !else_block.is_empty()
                && block_ends_terminal(&then_block)
                && block_ends_terminal(&else_block)
        }
        _ => false,
    }
}

/// A body ending `if c then break end`: the test of a `repeat ... until c`,
/// which reads better than returning from inside the loop.
fn ends_with_break_test(block: &Block) -> bool {
    matches!(block.0.iter().rev().find(|statement| !is_ignorable(statement)), Some(Statement::If(branch))
        if branch.else_block.lock().is_empty()
            && matches!(branch.then_block.lock().0.as_slice(), [Statement::Break(_)]))
}

/// Replace the `break`s of the loop `block` is the body of, outside loops
/// nested in it, with `ret`.
fn breaks_as(block: &mut Block, ret: &Statement) {
    for statement in &mut block.0 {
        match statement {
            Statement::Break(_) => *statement = ret.clone(),
            Statement::If(branch) => {
                breaks_as(&mut branch.then_block.lock(), ret);
                breaks_as(&mut branch.else_block.lock(), ret);
            }
            _ => {}
        }
    }
}

/// Remove `continue` statements that end a loop body, including those that
/// end the arms of a trailing `if`: control would reach the next iteration
/// anyway, so they carry no information.
fn strip_trailing_continues(block: &mut Block) {
    let Some(index) = block
        .0
        .iter()
        .rposition(|statement| !is_ignorable(statement))
    else {
        return;
    };
    match &mut block.0[index] {
        Statement::Continue(_) => {
            block.0.remove(index);
        }
        Statement::If(if_statement) => {
            strip_trailing_continues(&mut if_statement.then_block.lock());
            strip_trailing_continues(&mut if_statement.else_block.lock());
        }
        _ => {}
    }
}

fn strip_terminal_continue(block: &mut Block) {
    let Some(index) = block
        .0
        .iter()
        .rposition(|statement| !is_ignorable(statement))
    else {
        return;
    };
    if matches!(block.0[index], Statement::Continue(_)) {
        block.0.remove(index);
    }
}

/// Place an edge-value copy before an explicit transfer.  `break`, `continue`
/// and `return` terminate a Luau block, so appending a copy after one would
/// either produce invalid source or rely on cleanup to delete a write that the
/// value-flow analysis already considered observable.
fn insert_before_terminal(block: &mut Block, statement: Statement) {
    let index = block
        .0
        .iter()
        .rposition(|candidate| !is_ignorable(candidate))
        .filter(|&index| {
            matches!(
                block.0[index],
                Statement::Break(_) | Statement::Continue(_) | Statement::Return(_)
            )
        })
        .unwrap_or(block.len());
    block.insert(index, statement);
}

fn simplify_conditional(condition: &mut RValue, then_block: &mut Block, else_block: &mut Block) {
    if then_block.is_empty() && !else_block.is_empty() {
        *condition = Unary::new(condition.clone(), UnaryOperation::Not).reduce_condition();
        std::mem::swap(then_block, else_block);
    }
}

fn global_is_named(global: &ast::Global, name: &str) -> bool {
    global.0 == name.as_bytes()
}

fn call_is_named(value: &RValue, name: &str) -> bool {
    let call = match value {
        RValue::Call(call) => call,
        RValue::Select(ast::Select::Call(call)) => call,
        _ => return false,
    };
    matches!(call.value.as_ref(), RValue::Global(global) if global_is_named(global, name))
}

/// Prove that a specialized prep opcode has the source expression whose VM
/// fast path it assumes.  `FORGPREP_NEXT` is emitted for `pairs(...)` (or the
/// explicit `next, table` tuple), while `FORGPREP_INEXT` assumes `ipairs(...)`.
/// Arbitrary RHS values with those opcodes are malformed/custom bytecode and
/// must remain on the certified fallback path.
fn source_proves_for_prep_kind(init: &ast::GenericForInit, origin: ast::ForOrigin) -> bool {
    source_proves_for_prep_kind_with_alias(init, origin, None)
}

/// Resolve the small same-block value-flow pattern emitted by Luau's optimizer
/// for specialized iterator loops.  The compiler may first copy the builtin
/// `ipairs`/`pairs` function into a local and then call that local in the
/// `GenericForInit` marker (`local iter = ipairs; ... in iter(t)`).  The
/// source-like printer preserves the local call expression, so it is safe to
/// accept this only when the latest write to that local in the same pre-marker
/// block is the direct builtin global assignment.  An incoming upvalue or an
/// otherwise unwritten local proves stability, not builtin identity, and stays
/// on the certified fallback path.
fn source_proves_for_prep_kind_with_alias(
    init: &ast::GenericForInit,
    origin: ast::ForOrigin,
    alias_context: Option<(&ast::Block, usize)>,
) -> bool {
    source_proves_for_prep_kind_with_alias_and_upvalues(
        init,
        origin,
        alias_context,
        &FxHashSet::default(),
        &FxHashMap::default(),
    )
}

/// Like [`source_proves_for_prep_kind_with_alias`], additionally accepting a
/// callee that is one of `stable_upvalues`: an incoming upvalue of this
/// function that no statement or edge transfer in the function ever writes.
///
/// Luau's compiler emits `FORGPREP_NEXT`/`FORGPREP_INEXT` only after proving,
/// on the source side, that the callee is a never-written alias chain ending
/// in the builtin (`local ipairs = ipairs` at module scope is the canonical
/// example).  The specialized opcode is therefore itself the compiler's proof
/// that such an alias is the builtin, and printing the alias call preserves the
/// exact source form; recompiling the emitted source selects the same prep.
///
/// `dominating_globals` are locals of this function whose only write is
/// `local = <global>` in a block that strictly dominates the marker's block
/// (`local pairs = pairs` before an earlier loop): the same never-written
/// alias, defined outside the marker's own block.
fn source_proves_for_prep_kind_with_alias_and_upvalues(
    init: &ast::GenericForInit,
    origin: ast::ForOrigin,
    alias_context: Option<(&ast::Block, usize)>,
    stable_upvalues: &FxHashSet<RcLocal>,
    dominating_globals: &FxHashMap<RcLocal, ast::Global>,
) -> bool {
    let ipairs_aux = origin.aux & 0x8000_0000 != 0;
    let canonical_aux = (if ipairs_aux { 0x8000_0000 } else { 0 }) | origin.result_count as u32;
    if origin.result_count == 0 || origin.aux != canonical_aux {
        return false;
    }

    // A local is a proven alias of the builtin `name` when it is a stable
    // incoming upvalue (see above) or when the latest write to it in the same
    // pre-marker block is the direct builtin global assignment.
    let local_is_builtin_alias = |callee: &RcLocal, name: &str| {
        if stable_upvalues.contains(callee) {
            return true;
        }
        let Some((block, marker)) = alias_context else {
            return false;
        };
        // Find the latest local write before the marker, not merely a direct
        // assignment.  A later non-global write must invalidate the alias.
        let definition = block.iter().take(marker).rev().find(|statement| {
            statement
                .values_written()
                .into_iter()
                .any(|written| written == callee)
        });
        let Some(definition) = definition else {
            return dominating_globals
                .get(callee)
                .is_some_and(|global| global_is_named(global, name));
        };
        let Statement::Assign(assign) = definition else {
            return false;
        };
        assign.left.len() == 1
            && assign.right.len() == 1
            && assign.left[0].as_local() == Some(callee)
            && matches!(&assign.right[0], RValue::Global(global) if global_is_named(global, name))
    };
    let value_is_builtin_or_alias = |value: &RValue, name: &str| match value {
        RValue::Global(global) => global_is_named(global, name),
        RValue::Local(local) => local_is_builtin_alias(local, name),
        _ => false,
    };
    let call_is_builtin_or_alias = |value: &RValue, name: &str| {
        if call_is_named(value, name) {
            return true;
        }
        let call = match value {
            RValue::Call(call) => call,
            RValue::Select(ast::Select::Call(call)) => call,
            _ => return false,
        };
        let RValue::Local(callee) = call.value.as_ref() else {
            return false;
        };
        local_is_builtin_alias(callee, name)
    };

    match origin.prep_kind {
        // The high AUX bit selects the ipairs-style FORGLOOP write/exit
        // behavior.  A generic prep with that bit set is not equivalent to an
        // ordinary source iterator, so keep malformed/custom metadata out of
        // the source-shaped path.
        ast::ForPrepKind::Generic => !ipairs_aux,
        ast::ForPrepKind::Next => {
            !ipairs_aux
                && origin.result_count <= 2
                && match init.0.right.as_slice() {
                    [value] => call_is_builtin_or_alias(value, "pairs"),
                    [generator, _state] => value_is_builtin_or_alias(generator, "next"),
                    [generator, _state, RValue::Literal(Literal::Nil)] => {
                        value_is_builtin_or_alias(generator, "next")
                    }
                    _ => false,
                }
        }
        ast::ForPrepKind::Inext => {
            ipairs_aux
                && origin.result_count <= 2
                && init.0.right.len() == 1
                && call_is_builtin_or_alias(&init.0.right[0], "ipairs")
        }
    }
}

/// Validate the identity-bearing half of the generic-for protocol before any
/// region discovery mutates or consumes the CFG.  Production output always
/// carries provenance; a reachable marker without it is an explicit unsafe
/// metadata-loss condition rather than a request to guess the VM protocol.
fn validate_for_origins(
    function: &Function,
    protected_locals: &FxHashSet<RcLocal>,
) -> Result<(), UnsafeStructureReason> {
    let Some(entry) = function.entry().as_ref().copied() else {
        return Ok(());
    };
    // Incoming upvalues that this function never writes (through a statement
    // or an edge transfer) and that are not parameters.  See
    // `source_proves_for_prep_kind_with_alias_and_upvalues`.
    let stable_upvalues = {
        let mut written = FxHashSet::default();
        for (_, block) in function.blocks() {
            for statement in block.iter() {
                written.extend(statement.values_written().into_iter().cloned());
            }
        }
        for edge in function.graph().edge_weights() {
            written.extend(edge.arguments.iter().map(|(param, _)| param.clone()));
        }
        protected_locals
            .iter()
            .filter(|local| !function.parameters.contains(local) && !written.contains(*local))
            .cloned()
            .collect::<FxHashSet<_>>()
    };
    // Locals whose only write in this function is `local = <global>`: no
    // parameter, capture group or edge transfer, which could hold another
    // value. `dominating_globals` keeps those whose write dominates a marker.
    let single_global_writes = {
        let mut writes = FxHashMap::<RcLocal, (usize, Option<(NodeIndex, ast::Global)>)>::default();
        for (node, block) in function.blocks() {
            for statement in block.iter() {
                let global_assignment = statement.as_assign().and_then(|assign| {
                    match (assign.left.as_slice(), assign.right.as_slice()) {
                        ([LValue::Local(local)], [RValue::Global(global)]) => Some((local, global)),
                        _ => None,
                    }
                });
                for written in statement.values_written() {
                    let entry = writes.entry(written.clone()).or_insert((0, None));
                    entry.0 += 1;
                    entry.1 = global_assignment
                        .filter(|(local, _)| *local == written)
                        .map(|(_, global)| (node, global.clone()));
                }
            }
        }
        for edge in function.graph().edge_weights() {
            for (param, _) in &edge.arguments {
                writes.entry(param.clone()).or_insert((0, None)).0 += 2;
            }
        }
        writes
            .into_iter()
            .filter(|(local, (count, _))| {
                *count == 1 && !protected_locals.contains(local) && !function.parameters.contains(local)
            })
            .filter_map(|(local, (_, definition))| Some((local, definition?)))
            .collect::<FxHashMap<_, _>>()
    };
    let dominators = OnceCell::new();
    let dominating_globals = |marker_block: NodeIndex| {
        let dominators =
            dominators.get_or_init(|| cfg::dominators::Dominators::new(function.graph(), entry));
        single_global_writes
            .iter()
            .filter(|(_, (definition_block, _))| {
                *definition_block != marker_block
                    && dominators
                        .dominators(marker_block)
                        .is_some_and(|mut chain| chain.any(|node| node == *definition_block))
            })
            .map(|(local, (_, global))| (local.clone(), global.clone()))
            .collect::<FxHashMap<_, _>>()
    };
    let mut reachable = FxHashSet::default();
    let mut work = vec![entry];
    while let Some(node) = work.pop() {
        if !reachable.insert(node) {
            continue;
        }
        work.extend(function.successor_blocks(node));
    }

    let mut init_origins = FxHashMap::default();
    let mut init_source_proven = FxHashMap::default();
    let mut next_origins = FxHashMap::default();
    let mut saw_marker = false;
    let mut saw_missing = false;
    for node in reachable {
        let Some(block) = function.block(node) else {
            continue;
        };
        for (statement_index, statement) in block.iter().enumerate() {
            match statement {
                Statement::GenericForInit(init) => {
                    saw_marker = true;
                    let Some(origin) = init.origin() else {
                        saw_missing = true;
                        continue;
                    };
                    if init_origins.insert(origin.id(), origin).is_some() {
                        return Err(UnsafeStructureReason::ForOriginDuplicate);
                    }
                    let proven = source_proves_for_prep_kind_with_alias_and_upvalues(
                        init,
                        origin,
                        Some((block, statement_index)),
                        &stable_upvalues,
                        &dominating_globals(node),
                    );
                    init_source_proven.insert(origin.id(), proven);
                }
                Statement::GenericForNext(next) => {
                    saw_marker = true;
                    let Some(origin) = next.origin() else {
                        saw_missing = true;
                        continue;
                    };
                    let result_count = next
                        .res_locals
                        .iter()
                        .filter(|lvalue| lvalue.as_local().is_some())
                        .count();
                    if result_count != origin.result_count as usize {
                        return Err(UnsafeStructureReason::ForOriginMismatch);
                    }
                    if next_origins.insert(origin.id(), origin).is_some() {
                        return Err(UnsafeStructureReason::ForOriginDuplicate);
                    }
                }
                _ => {}
            }
        }
    }
    if !saw_marker {
        return Ok(());
    }
    if saw_missing {
        return Err(UnsafeStructureReason::ForOriginMissing);
    }
    if init_origins.len() != next_origins.len()
        || init_origins.keys().any(|id| !next_origins.contains_key(id))
    {
        return Err(UnsafeStructureReason::ForOriginMismatch);
    }
    for (id, init_origin) in init_origins {
        let Some(next_origin) = next_origins.get(&id) else {
            return Err(UnsafeStructureReason::ForOriginMismatch);
        };
        if init_origin != *next_origin {
            return Err(UnsafeStructureReason::ForOriginMismatch);
        }
        if !init_source_proven.get(&id).copied().unwrap_or(false) {
            return Err(UnsafeStructureReason::ForOriginPrepKindUnsupported);
        }
    }
    Ok(())
}

/// Return a complete source-shaped AST only when all reachable nodes can be
/// consumed exactly once.  The caller owns the fallback policy.
pub fn lift(function: Function) -> Option<Block> {
    let protected_locals = function.parameters.iter().cloned().collect();
    lift_with_ignored_locals(function, &protected_locals)
}

/// Run the source-like pass while retaining whether a rejection is a concrete
/// semantic safety finding. Production selection may use only a certified
/// fallback allowed by its output policy after a rejection.
pub fn lift_attempt_with_ignored_locals(
    function: Function,
    protected_locals: &FxHashSet<RcLocal>,
) -> StructureAttempt {
    lift_attempt_borrowed_with_ignored_locals(&function, protected_locals)
}

/// A terminal, linear CFG needs no region discovery. Only accept complete
/// proofs here: every refusal returns to the unchanged typed validation path,
/// retaining its Unsafe/Unsupported precedence and retry behavior.
fn clone_terminal_single_block(function: &Function) -> Option<Block> {
    terminal_single_block(function).map(|entry| function.block(entry).unwrap().clone())
}

/// Move the statements of a terminal single-block function out of its CFG.
/// The CFG keeps an empty block, so the caller must not use it as a fallback.
/// Node origins record clones, so traced functions keep the cloning path.
pub fn take_terminal_single_block(function: &mut Function) -> Option<Block> {
    let entry = terminal_single_block(function)?;
    Some(std::mem::take(function.block_mut(entry).unwrap()))
}

fn terminal_single_block(function: &Function) -> Option<petgraph::stable_graph::NodeIndex> {
    #[cfg(test)]
    if REFERENCE_TERMINAL_BLOCK.with(std::cell::Cell::get)
        || REFERENCE_VISITED.with(std::cell::Cell::get)
    {
        return None;
    }
    if function.graph().node_count() != 1 || function.graph().edge_count() != 0 {
        return None;
    }
    let entry = function.entry().as_ref().copied()?;
    let block = function.block(entry)?;
    ast::telemetry::count("restructure_terminal_single_block_eligible", 1);
    if block.iter().enumerate().any(|(index, statement)| {
        matches!(statement, Statement::Close(_))
            || (!is_linear_statement(statement)
                && !(index + 1 == block.len() && matches!(statement, Statement::Return(_))))
    }) {
        return None;
    }
    // This shape has no reachable generic-for marker, so validate_for_origins
    // can only return Ok. Capture obligations are independent of marker
    // presence and must still be satisfied before bypassing region discovery.
    if function.iteration_capture_obligations.iter().any(|(local, required)| {
        required.iter().any(|id| !function.iteration_capture_proofs.get(local)
            .is_some_and(|proven| proven.contains(id)))
    }) || block_contains_hidden_unlowered_control(block) || block_contains_close(block) {
        return None;
    }
    // The legacy zero-successor path clones these statements once, then runs
    // rewrite_statement with an empty map. It neither normalizes expressions
    // nor enters closure bodies. Keep that ordinary clone policy (including
    // origin.cloned), source owners and closure-function identities intact.
    ast::telemetry::count("restructure_terminal_single_block_admitted", 1);
    ast::telemetry::count("restructure_terminal_single_block_statements", block.len() as u64);
    #[cfg(test)]
    TERMINAL_BLOCK_ADMISSIONS.with(|count| count.set(count.get() + 1));
    Some(entry)
}

#[cfg(test)]
thread_local! {
    static REFERENCE_TERMINAL_BLOCK: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static TERMINAL_BLOCK_ADMISSIONS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}


/// Read-only proof and emission. The caller retains the original CFG for a
/// possible certified fallback without cloning it for the speculative pass.
pub fn lift_attempt_borrowed_with_ignored_locals(
    function: &Function,
    protected_locals: &FxHashSet<RcLocal>,
) -> StructureAttempt {
    struct LocalIdTransaction {
        base: u64,
        committed: bool,
    }

    impl Drop for LocalIdTransaction {
        fn drop(&mut self) {
            if !self.committed {
                ast::set_local_id_base(self.base);
            }
        }
    }

    // Loop live-out proofs may temporarily mint export locals.  Roll the
    // thread-local allocator back on every rejected path (including unwinding)
    // so a speculative pretty-print attempt cannot perturb later fallback
    // identities or direct callers of this API.
    let mut local_ids = LocalIdTransaction {
        base: ast::current_local_id(),
        committed: false,
    };
    if let Some(block) = clone_terminal_single_block(function) {
        if ast::env_flag!("MEDAL_DEBUG_RESTRUCTURE") {
            eprintln!("source-like first attempt id={} -> Structured({} stmts)", function.id, block.len());
        }
        local_ids.committed = true;
        return StructureAttempt::Structured(block);
    }
    let timer = ast::prof::Timer::new(&ast::prof::R_VALIDATE);
    if let Err(reason) = validate_for_origins(function, protected_locals) {
        return StructureAttempt::Unsafe(reason);
    }
    drop(timer);
    // A body write can split the marker result and its captured SSA version.
    // Check original-register obligations before region discovery, so that
    // split cannot hide an unclosed cell from the source-region proof.
    if function
        .iteration_capture_obligations
        .iter()
        .any(|(local, required)| {
            required.iter().any(|id| {
                !function
                    .iteration_capture_proofs
                    .get(local)
                    .is_some_and(|proven| proven.contains(id))
            })
        })
    {
        return StructureAttempt::Unsafe(UnsafeStructureReason::CapturedLoopResultRef);
    }
    let timer = ast::prof::Timer::new(&ast::prof::R_ANALYSIS);
    let analysis = Analysis::new(function);
    drop(timer);
    let Some(analysis) = analysis else {
        return StructureAttempt::Unsupported;
    };
    let allow_shared_tail = !ast::env_flag!("MEDAL_NO_SHARED_TAIL");
    let mut attempt = structure_once(function, &analysis, protected_locals, allow_shared_tail);
    if ast::env_flag!("MEDAL_DEBUG_RESTRUCTURE") {
        eprintln!(
            "source-like first attempt id={} -> {}",
            function.id,
            match &attempt {
                StructureAttempt::Structured(block) => format!("Structured({} stmts)", block.len()),
                StructureAttempt::Unsupported => "Unsupported".to_string(),
                StructureAttempt::Unsafe(reason) => format!("Unsafe({reason:?})"),
            }
        );
    }
    if allow_shared_tail && matches!(attempt, StructureAttempt::Unsupported) {
        // The shared-tail optimization is speculative: it commits to a join
        // before the rest of the enclosing region is proven.  Never let it
        // cost a function its structured output.
        ast::set_local_id_base(local_ids.base);
        attempt = structure_once(function, &analysis, protected_locals, false);
        if ast::env_flag!("MEDAL_DEBUG_RESTRUCTURE") {
            eprintln!(
                "source-like retry id={} -> {}",
                function.id,
                match &attempt {
                    StructureAttempt::Structured(block) => format!("Structured({} stmts)", block.len()),
                    StructureAttempt::Unsupported => "Unsupported".to_string(),
                    StructureAttempt::Unsafe(reason) => format!("Unsafe({reason:?})"),
                }
            );
        }
    }
    if matches!(attempt, StructureAttempt::Unsupported)
        && let Some(fallback) = Analysis::build(function, true)
            .filter(|fallback| fallback.while_loops_by_header.len() > analysis.while_loops_by_header.len())
    {
        for shared_tail in [allow_shared_tail, false].into_iter().dedup() {
            ast::set_local_id_base(local_ids.base);
            attempt = structure_once(function, &fallback, protected_locals, shared_tail);
            if ast::env_flag!("MEDAL_DEBUG_RESTRUCTURE") {
                eprintln!("source-like preparation-headed while id={} -> {}", function.id,
                    if matches!(attempt, StructureAttempt::Structured(_)) { "Structured" } else { "rejected" });
            }
            if !matches!(attempt, StructureAttempt::Unsupported) {
                break;
            }
        }
    }
    if matches!(attempt, StructureAttempt::Structured(_)) {
        local_ids.committed = true;
    }
    attempt
}

fn structure_once(
    function: &Function,
    analysis: &Analysis,
    protected_locals: &FxHashSet<RcLocal>,
    allow_shared_tail: bool,
) -> StructureAttempt {
    let Some(entry) = function.entry().as_ref().copied() else {
        return StructureAttempt::Unsupported;
    };
    let timer = ast::prof::Timer::new(&ast::prof::R_BUILDER_NEW);
    let mut builder = Builder::new(function, analysis, protected_locals.clone());
    drop(timer);
    builder.allow_shared_tail = allow_shared_tail;
    let timer = ast::prof::Timer::new(&ast::prof::R_BUILD_PATH);
    let result = builder.build_path(entry, None, None);
    drop(timer);
    let Some(result) = result else {
        return builder
            .unsafe_reason
            .map(StructureAttempt::Unsafe)
            .unwrap_or(StructureAttempt::Unsupported);
    };
    if let Some(reason) = builder.unsafe_reason {
        return StructureAttempt::Unsafe(reason);
    }
    if result.next.is_some() || !builder.visited.matches(&builder.analysis.reachable) {
        return builder
            .unsafe_reason
            .map(StructureAttempt::Unsafe)
            .unwrap_or(StructureAttempt::Unsupported);
    }
    StructureAttempt::Structured(result.block)
}

/// Source-shaped structuring with an explicit set of function/closure-scope
/// locals that must not be reused as hidden iterator or loop-result registers.
/// The set is copied into the immutable builder so callers can reuse their
/// liveness set without coupling its lifetime to the CFG traversal.
pub fn lift_with_ignored_locals(
    function: Function,
    protected_locals: &FxHashSet<RcLocal>,
) -> Option<Block> {
    match lift_attempt_with_ignored_locals(function, protected_locals) {
        StructureAttempt::Structured(block) => Some(block),
        StructureAttempt::Unsupported | StructureAttempt::Unsafe(_) => None,
    }
}

