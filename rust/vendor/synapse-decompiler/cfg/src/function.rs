use ast::{LocalRw, RcLocal};
use contracts::requires;
use rustc_hash::{FxHashMap, FxHashSet};

use petgraph::{
    Direction,
    stable_graph::{EdgeReference, Neighbors, NodeIndex, StableDiGraph},
    visit::{EdgeRef, IntoEdgesDirected},
};

use crate::block::{BlockEdge, BranchType};

/// Optional bytecode PC envelope for a lifted CFG block.  Hand-built CFGs may
/// leave this unset; production Luau lifting records it so provenance-seeded
/// region proofs can distinguish a loop body from an outer continuation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlockPcRange {
    pub start: usize,
    pub end: usize,
}

#[derive(Debug, Clone, Default)]
pub struct Function {
    pub id: usize,
    pub name: Option<String>,
    pub parameters: Vec<RcLocal>,
    pub is_variadic: bool,
    graph: StableDiGraph<ast::Block, BlockEdge>,
    entry: Option<NodeIndex>,
    block_pc_ranges: std::collections::HashMap<NodeIndex, BlockPcRange>,
    /// Bytecode-type naming hints for the locals WRITTEN by lifted statements,
    /// keyed by `(block, statement index, index into values_written())`.  Filled
    /// by the lifter from the compiler's typed-register ranges and consumed
    /// (moved onto the fresh SSA versions) by `ssa::construct`, which renames
    /// every definition exactly once before any statement is inserted or
    /// removed — so the positional keys are only valid until then.
    pub local_type_hints: FxHashMap<(NodeIndex, usize, usize), String>,
    /// Debug interval/name evidence, consumed at definition renaming exactly as
    /// `local_type_hints`. Keys are invalid after SSA construction.
    pub local_source_bindings: FxHashMap<(NodeIndex, usize, usize), Vec<ast::SourceBinding>>,
    /// Source binding visible at a block entry, keyed by original register-local
    /// identity. Only SSA input/phi creation consumes these facts.
    pub entry_source_bindings: FxHashMap<(NodeIndex, RcLocal), ast::SourceBinding>,
    /// For each by-reference captured SSA local, loops whose original close
    /// paths prove that capture uses a fresh iteration cell. An empty set is
    /// significant: coalescing with an unproven capture invalidates a proof.
    /// Populated before SSA erases CLOSEUPVALS; local maps intersect certificates.
    pub iteration_capture_proofs: FxHashMap<RcLocal, FxHashSet<ast::ForId>>,
    /// Captures originating from a generic-for result register, even when SSA
    /// separates a body assignment from the marker result into another local.
    /// Every listed loop needs a matching close-path certificate before source
    /// structuring may introduce an iteration-local declaration for that cell.
    pub iteration_capture_obligations: FxHashMap<RcLocal, FxHashSet<ast::ForId>>,
    /// Captured cells defined in this function, populated by the lifter from
    /// SSA's passed-upvalue groups after destruction. Incoming upvalues are
    /// excluded. A source loop may keep one of these outer bindings while
    /// allocating a private iteration local, if no earlier/inside capture can
    /// observe the delayed export. Empty for callers without this provenance.
    pub local_capture_bindings: FxHashSet<RcLocal>,
    /// Optional diagnostic history, containing IDs rather than RcLocal owners.
    pub provenance: Option<Box<crate::provenance::FunctionTrace>>,
    /// Ids minted while lifting this function (its register locals) and the
    /// first id of the segment it mints versions from; see [`ast::dense`].
    pub lifted_ids: std::ops::Range<u64>,
    pub minted_ids: u64,
    /// The chunk's globals, shared by all its functions: which library
    /// fetches run no script code (see [`ast::ChunkGlobals`]).
    pub globals: std::sync::Arc<ast::ChunkGlobals>,
    /// Whether a statement may hold a closure. Only the lifter makes them,
    /// one per closure instruction, and it clears this for a prototype that
    /// has none.
    pub may_hold_closures: bool,
    /// The dead declarations of anonymous function literals capturing
    /// nothing that the SSA inliner deleted and kept aside for the
    /// de-inliner (`ast::Function::orphans`).
    pub orphans: Vec<(RcLocal, ast::Closure)>,
}

impl Function {
    /// Dense slots for the locals of this function (see [`ast::dense`]).
    pub fn local_index(&self) -> ast::dense::LocalIndex {
        ast::dense::LocalIndex::new(self.lifted_ids.clone(), self.minted_ids)
    }

    pub fn new(id: usize) -> Self {
        Self {
            id,
            name: None,
            parameters: Vec::new(),
            is_variadic: false,
            graph: StableDiGraph::new(),
            entry: None,
            block_pc_ranges: std::collections::HashMap::new(),
            local_type_hints: FxHashMap::default(),
            local_source_bindings: FxHashMap::default(),
            entry_source_bindings: FxHashMap::default(),
            iteration_capture_proofs: FxHashMap::default(),
            iteration_capture_obligations: FxHashMap::default(),
            local_capture_bindings: FxHashSet::default(),
            provenance: None,
            lifted_ids: 0..0,
            minted_ids: 0,
            globals: Default::default(),
            may_hold_closures: true,
            orphans: Vec::new(),
        }
    }

    /// Clone this CFG while detaching every mutable structured block nested in
    /// its AST node weights.
    ///
    /// `Function::clone` is intentionally shallow for AST `Arc<Mutex<Block>>`
    /// fields.  That is normally cheap and correct, but speculative source-like
    /// and fallback structurers must never share those containers: either pass
    /// may consume or rewrite a nested branch after the other pass has already
    /// built an output tree.  Locals and closure-function identities remain
    /// shared, exactly as they do for ordinary AST cloning.
    pub fn deep_clone(&self) -> Self {
        // Map preserves stable indices, adjacency order and free-slot lists.
        // Clone each AST weight deeply once; cloning the whole graph first
        // would build and immediately discard a second copy of every expression.
        Self {
            id: self.id,
            name: self.name.clone(),
            parameters: self.parameters.clone(),
            is_variadic: self.is_variadic,
            graph: self.graph.map(
                |_, block| ast::simplify_gotos::deep_clone_block(block),
                |_, edge| edge.clone(),
            ),
            entry: self.entry,
            block_pc_ranges: self.block_pc_ranges.clone(),
            local_type_hints: self.local_type_hints.clone(),
            local_source_bindings: self.local_source_bindings.clone(),
            entry_source_bindings: self.entry_source_bindings.clone(),
            iteration_capture_proofs: self.iteration_capture_proofs.clone(),
            iteration_capture_obligations: self.iteration_capture_obligations.clone(),
            local_capture_bindings: self.local_capture_bindings.clone(),
            provenance: self.provenance.clone(),
            lifted_ids: self.lifted_ids.clone(),
            minted_ids: self.minted_ids,
            globals: self.globals.clone(),
            may_hold_closures: self.may_hold_closures,
            orphans: self.orphans.clone(),
        }
    }

    pub fn name_mut(&mut self) -> &mut Option<String> {
        &mut self.name
    }

    pub fn entry(&self) -> &Option<NodeIndex> {
        &self.entry
    }

    #[requires(self.has_block(new_entry))]
    pub fn set_entry(&mut self, new_entry: NodeIndex) {
        self.entry = Some(new_entry);
    }

    pub fn graph(&self) -> &StableDiGraph<ast::Block, BlockEdge> {
        &self.graph
    }

    pub fn graph_mut(&mut self) -> &mut StableDiGraph<ast::Block, BlockEdge> {
        &mut self.graph
    }

    pub fn has_block(&self, block: NodeIndex) -> bool {
        self.graph.contains_node(block)
    }

    pub fn block(&self, block: NodeIndex) -> Option<&ast::Block> {
        self.graph.node_weight(block)
    }

    pub fn block_mut(&mut self, block: NodeIndex) -> Option<&mut ast::Block> {
        self.graph.node_weight_mut(block)
    }

    pub fn blocks(&self) -> impl Iterator<Item = (NodeIndex, &ast::Block)> {
        self.graph
            .node_indices()
            .map(|i| (i, self.graph.node_weight(i).unwrap()))
    }

    pub fn blocks_mut(&mut self) -> impl Iterator<Item = &mut ast::Block> {
        self.graph.node_weights_mut()
    }

    pub fn set_block_pc_range(&mut self, block: NodeIndex, start: usize, end: usize) {
        if self.has_block(block) {
            self.block_pc_ranges
                .insert(block, BlockPcRange { start, end });
        }
    }

    pub fn block_pc_range(&self, block: NodeIndex) -> Option<BlockPcRange> {
        self.block_pc_ranges.get(&block).copied()
    }

    pub fn block_at_pc(&self, pc: usize) -> Option<NodeIndex> {
        self.block_pc_ranges.iter().find_map(|(node, range)| {
            (range.start == pc).then_some(*node)
        })
    }

    /// Build an immutable inverse index for a batch of provenance queries.
    /// Duplicate starts retain exactly the same first entry as `block_at_pc`,
    /// including hand-built CFGs with overlapping PC metadata.
    pub fn block_start_pc_index(&self) -> FxHashMap<usize, NodeIndex> {
        let mut index = FxHashMap::with_capacity_and_hasher(
            self.block_pc_ranges.len(), Default::default());
        for (&node, range) in &self.block_pc_ranges {
            index.entry(range.start).or_insert(node);
        }
        index
    }

    pub fn successor_blocks(&self, block: NodeIndex) -> Neighbors<BlockEdge> {
        self.graph.neighbors_directed(block, Direction::Outgoing)
    }

    pub fn predecessor_blocks(&self, block: NodeIndex) -> Neighbors<BlockEdge> {
        self.graph.neighbors_directed(block, Direction::Incoming)
    }

    pub fn edges_to_block(&self, node: NodeIndex) -> impl Iterator<Item = (NodeIndex, &BlockEdge)> {
        let mut edges = self.predecessor_blocks(node).detach();
        std::iter::from_fn(move || edges.next_edge(&self.graph)).filter_map(move |e| {
            let (source, target) = self.graph.edge_endpoints(e).unwrap();
            if target == node {
                Some((source, self.graph.edge_weight(e).unwrap()))
            } else {
                None
            }
        })
    }

    pub fn edges(&self, node: NodeIndex) -> impl Iterator<Item = EdgeReference<BlockEdge>> {
        self.graph.edges_directed(node, Direction::Outgoing)
    }

    pub fn remove_edges(&mut self, node: NodeIndex) -> Vec<(NodeIndex, BlockEdge)> {
        let mut edges = Vec::new();
        for (target, edge) in self
            .edges(node)
            .map(|e| (e.target(), e.id()))
            .collect::<Vec<_>>()
        {
            edges.push((target, self.graph.remove_edge(edge).unwrap()));
        }
        edges
    }

    // returns previous edges
    pub fn set_edges(
        &mut self,
        node: NodeIndex,
        new_edges: Vec<(NodeIndex, BlockEdge)>,
    ) -> Vec<(NodeIndex, BlockEdge)> {
        let prev_edges = self.remove_edges(node);
        for (target, edge) in new_edges {
            self.graph.add_edge(node, target, edge);
        }
        prev_edges
    }

    pub fn conditional_edges(
        &self,
        node: NodeIndex,
    ) -> Option<(EdgeReference<BlockEdge>, EdgeReference<BlockEdge>)> {
        let mut edges = self
            .graph
            .edges_directed(node, Direction::Outgoing);
        let (Some(e0), Some(e1), None) = (edges.next(), edges.next(), edges.next()) else {
            return None;
        };
        match (&e0.weight().branch_type, &e1.weight().branch_type) {
            (BranchType::Then, BranchType::Else) => Some((e0, e1)),
            (BranchType::Else, BranchType::Then) => Some((e1, e0)),
            _ => None,
        }
    }

    pub fn unconditional_edge(&self, node: NodeIndex) -> Option<EdgeReference<BlockEdge>> {
        let mut edges = self
            .graph
            .edges_directed(node, Direction::Outgoing);
        match (edges.next(), edges.next()) {
            (Some(edge), None) => Some(edge),
            _ => None,
        }
    }

    // TODO: disable_contracts for production builds
    #[requires(self.has_block(node))]
    pub fn values_read(&self, node: NodeIndex) -> impl Iterator<Item = &RcLocal> {
        self.block(node)
            .unwrap()
            .0
            .iter()
            .flat_map(|s| s.values_read())
            .chain(self.edges(node).flat_map(|e| {
                e.weight()
                    .arguments
                    .iter()
                    .flat_map(|(_, a)| a.values_read())
            }))
    }

    pub fn new_block(&mut self) -> NodeIndex {
        self.graph.add_node(ast::Block::default())
    }

    pub fn remove_block(&mut self, block: NodeIndex) -> Option<ast::Block> {
        self.block_pc_ranges.remove(&block);
        self.graph.remove_node(block)
    }
}

