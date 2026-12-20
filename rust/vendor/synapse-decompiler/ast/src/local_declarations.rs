use std::collections::BTreeMap;

use by_address::ByAddress;
use crate::{FxIndexMap as IndexMap, FxIndexSet as IndexSet};
use itertools::Itertools;
use parking_lot::Mutex;
use petgraph::{
    prelude::{DiGraph, NodeIndex},
    Direction,
};
use rustc_hash::{FxHashMap, FxHashSet};
use triomphe::Arc;

use crate::{Assign, Block, LocalRw, RcLocal, Statement};

#[derive(Default)]
pub struct LocalDeclarer {
    graph: DiGraph<(Option<Arc<Mutex<Block>>>, usize), ()>,
    local_usages: IndexMap<RcLocal, FxHashMap<NodeIndex, usize>>,
    declarations: FxHashMap<ByAddress<Arc<Mutex<Block>>>, BTreeMap<usize, IndexSet<RcLocal>>>,
}

/// The declaration graph is a lexical tree, including synthetic if nodes.
/// Binary lifting gives both common scopes and their first child on a use path
/// in O(log scopes), without general dominators or ancestor-vector intersections.
struct ScopeAncestors {
    depth: Vec<usize>,
    jumps: Vec<Vec<NodeIndex>>,
}

impl ScopeAncestors {
    fn new(graph: &DiGraph<(Option<Arc<Mutex<Block>>>, usize), ()>, root: NodeIndex) -> Self {
        let len = graph.node_count();
        let levels = (usize::BITS - len.leading_zeros()) as usize;
        let mut depth = vec![0; len];
        let mut jumps = vec![vec![root; len]; levels];
        // Parents are allocated before children by LocalDeclarer::visit.
        for node in graph.node_indices() {
            if node == root { continue; }
            let parent = graph.neighbors_directed(node, Direction::Incoming).exactly_one().unwrap();
            depth[node.index()] = depth[parent.index()] + 1;
            jumps[0][node.index()] = parent;
            for level in 1..levels {
                jumps[level][node.index()] = jumps[level - 1][jumps[level - 1][node.index()].index()];
            }
        }
        Self { depth, jumps }
    }

    fn lift(&self, mut node: NodeIndex, mut distance: usize) -> NodeIndex {
        while distance != 0 {
            let level = distance.trailing_zeros() as usize;
            node = self.jumps[level][node.index()];
            distance &= distance - 1;
        }
        node
    }

    fn common(&self, mut left: NodeIndex, mut right: NodeIndex) -> NodeIndex {
        if self.depth[left.index()] > self.depth[right.index()] { std::mem::swap(&mut left, &mut right); }
        right = self.lift(right, self.depth[right.index()] - self.depth[left.index()]);
        if left == right { return left; }
        for level in (0..self.jumps.len()).rev() {
            if self.jumps[level][left.index()] != self.jumps[level][right.index()] {
                left = self.jumps[level][left.index()];
                right = self.jumps[level][right.index()];
            }
        }
        self.jumps[0][left.index()]
    }

    fn child_of(&self, ancestor: NodeIndex, descendant: NodeIndex) -> NodeIndex {
        self.lift(descendant, self.depth[descendant.index()] - self.depth[ancestor.index()] - 1)
    }
}

impl LocalDeclarer {
    fn record_usage(
        &mut self,
        node: NodeIndex,
        stat_index: usize,
        local: &RcLocal,
        locals_declared_by_scope: &FxHashSet<RcLocal>,
    ) {
        if locals_declared_by_scope.contains(local) {
            return;
        }
        self.local_usages
            .entry(local.clone())
            .or_default()
            .entry(node)
            .and_modify(|old| *old = (*old).min(stat_index))
            .or_insert(stat_index);
    }

    fn visit(
        &mut self,
        block: Arc<Mutex<Block>>,
        stat_index: usize,
        locals_declared_by_scope: &FxHashSet<RcLocal>,
    ) -> NodeIndex {
        let node = self.graph.add_node((Some(block.clone()), stat_index));
        for (stat_index, stat) in block.lock().iter().enumerate() {
            stat.visit_local_reads(&mut |local| {
                self.record_usage(node, stat_index, local, locals_declared_by_scope);
                true
            });

            // for loops already declare their own locals.
            if !matches!(stat, Statement::GenericFor(_) | Statement::NumericFor(_)) {
                stat.visit_local_writes(&mut |local| {
                    self.record_usage(node, stat_index, local, locals_declared_by_scope);
                    true
                });
            }

            match stat {
                Statement::If(r#if) => {
                    let if_node = self.graph.add_node((None, stat_index));
                    self.graph.add_edge(node, if_node, ());
                    let then_node = self.visit(
                        r#if.then_block.clone(),
                        stat_index,
                        locals_declared_by_scope,
                    );
                    self.graph.add_edge(if_node, then_node, ());
                    let else_node = self.visit(
                        r#if.else_block.clone(),
                        stat_index,
                        locals_declared_by_scope,
                    );
                    self.graph.add_edge(if_node, else_node, ());
                }
                Statement::While(r#while) => {
                    let child =
                        self.visit(r#while.block.clone(), stat_index, locals_declared_by_scope);
                    self.graph.add_edge(node, child, ());
                }
                Statement::Repeat(repeat) => {
                    let child =
                        self.visit(r#repeat.block.clone(), stat_index, locals_declared_by_scope);
                    self.graph.add_edge(node, child, ());
                }
                Statement::NumericFor(numeric_for) => {
                    let mut child_scope = locals_declared_by_scope.clone();
                    child_scope.insert(numeric_for.counter.clone());
                    let child = self.visit(r#numeric_for.block.clone(), stat_index, &child_scope);
                    self.graph.add_edge(node, child, ());
                }
                Statement::GenericFor(generic_for) => {
                    let mut child_scope = locals_declared_by_scope.clone();
                    child_scope.extend(generic_for.res_locals.iter().cloned());
                    let child = self.visit(r#generic_for.block.clone(), stat_index, &child_scope);
                    self.graph.add_edge(node, child, ());
                }
                _ => {}
            }
        }
        node
    }

    pub fn declare_locals(
        mut self,
        root_block: Arc<Mutex<Block>>,
        locals_to_ignore: &FxHashSet<RcLocal>,
    ) {
        let root_node = self.visit(root_block, 0, &FxHashSet::default());
        let ancestors = ScopeAncestors::new(&self.graph, root_node);
        let local_usages = std::mem::take(&mut self.local_usages);
        for (local, usages) in local_usages {
            if locals_to_ignore.contains(&local) {
                continue;
            }
            let (mut node, mut first_stat_index) = if usages.len() == 1 {
                usages.into_iter().next().unwrap()
            } else {
                let common_dominator = usages.keys().copied().reduce(|left, right| ancestors.common(left, right)).unwrap();
                let first_stat_index = usages
                    .iter()
                    .map(|(&usage_node, &usage_stat_index)| {
                        if usage_node == common_dominator { usage_stat_index }
                        else { self.graph[ancestors.child_of(common_dominator, usage_node)].1 }
                    })
                    .min()
                    .unwrap();
                (common_dominator, first_stat_index)
            };
            while let (block, parent_stat_index) = self.graph.node_weight(node).unwrap()
                && block.is_none()
            {
                let parent = self
                    .graph
                    .neighbors_directed(node, Direction::Incoming)
                    .exactly_one()
                    .unwrap();
                (node, first_stat_index) = (parent, *parent_stat_index);
            }
            let block = self
                .graph
                .node_weight(node)
                .unwrap()
                .0
                .as_ref()
                .unwrap()
                .clone();
            self.declarations
                .entry(block.into())
                .or_default()
                .entry(first_stat_index)
                .or_default()
                .insert(local);
        }

        for (ByAddress(block), declarations) in self.declarations {
            let mut block = block.lock();
            apply_declarations(&mut block, declarations);
        }
    }
}

/// Prefix decisions still run in descending original-statement order. Delay
/// physical insertions until those decisions finish so each old statement is
/// shifted at most once, even when many separate declarations are needed.
fn apply_declarations(block: &mut Block, declarations: BTreeMap<usize, IndexSet<RcLocal>>) {
    let mut first = None;
    let mut rest = Vec::new();
    for (stat_index, mut locals) in declarations.into_iter().rev() {
        match &mut block[stat_index] {
            Statement::Assign(assign)
                if assign.left.iter().all(|l| l.as_local().is_some_and(|l| locals.contains(l))) =>
            {
                let left_locals = assign.left.iter().map(|l| l.as_local().unwrap()).collect_vec();
                let reads_declared_local = assign.right.iter().any(|value| {
                    !value.visit_local_reads(&mut |read| !left_locals.contains(&read))
                });
                if !reads_declared_local {
                    locals.retain(|l| !left_locals.contains(&l));
                    assign.prefix = true;
                }
            }
            _ => {}
        }
        if !locals.is_empty() {
            let mut declaration = Assign::new(locals.into_iter().map(|l| l.into()).collect_vec(), vec![]);
            declaration.prefix = true;
            let pending = (stat_index, declaration.into());
            if first.is_none() { first = Some(pending); }
            else { rest.push(pending); }
        }
    }
    if let Some(first) = first {
        crate::telemetry::count("local_declaration_insertions", 1 + rest.len() as u64);
        let shifted = insert_declarations(block, first, rest);
        crate::telemetry::count("local_declaration_shifted_statements", shifted as u64);
    }
}

fn insert_declarations(
    block: &mut Block,
    first: (usize, Statement),
    rest: Vec<(usize, Statement)>,
) -> usize {
    if rest.is_empty() {
        let shifted = block.len() - first.0;
        block.insert(first.0, first.1);
        return shifted;
    }
    let mut read = block.len();
    let old_len = read;
    let mut write = read + 1 + rest.len();
    block.resize_with(write, || Statement::Empty(crate::Empty {}));
    // The unused suffix consists of empty slots. Swaps move those holes back
    // toward the next insertion while moving actual statements only forward.
    for (index, statement) in std::iter::once(first).chain(rest) {
        debug_assert!(index < read);
        while read > index {
            read -= 1;
            write -= 1;
            block.swap(read, write);
        }
        write -= 1;
        block[write] = statement;
    }
    debug_assert_eq!(read, write);
    old_len - read
}

