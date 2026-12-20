//! Optional, bounded lineage records. No record here is a close/ownership
//! certificate and no transform may treat storage ancestry as value equality.
use std::collections::{BTreeMap, BTreeSet};

use ast::{LocalRw, RcLocal, SourceBinding, Statement, Traverse};
use petgraph::{stable_graph::NodeIndex, visit::EdgeRef};

use crate::function::Function;

pub const RECORD_LIMIT: usize = 50_000;

#[derive(Debug, Clone)]
pub struct Register {
    pub id: u64,
    pub slot: usize,
    pub kind: &'static str,
    pub source_bindings: Vec<SourceBinding>,
}

#[derive(Debug, Clone)]
pub struct LiftedStatement {
    pub block: usize,
    pub index: usize,
    /// Instruction PCs, excluding auxiliary payload slots. A deferred open
    /// result and NAMECALL/CAPTURE clusters can contribute several PCs.
    pub pcs: Vec<usize>,
    pub lines: Vec<u32>,
    pub kind: &'static str,
    pub read_registers: Vec<u64>,
    pub written_registers: Vec<u64>,
}

#[derive(Debug, Clone)]
pub struct Definition {
    pub id: u64,
    pub kind: &'static str,
    pub register: u64,
    pub block: usize,
    pub statement: Option<usize>,
    pub write_index: Option<usize>,
    pub dependencies: Vec<u64>,
    pub source_bindings: Vec<SourceBinding>,
}

#[derive(Debug, Clone)]
pub struct MapEvent {
    pub phase: &'static str,
    pub from: u64,
    pub to: u64,
}

/// Immutable nested-value occurrence in the initial SSA snapshot. Paths refer
/// to that snapshot only; later syntax is related by bindings/events, never by
/// assuming a statement index survives mutation.
#[derive(Debug, Clone)]
pub struct ValueOrigin {
    pub id: usize,
    pub block: usize,
    pub statement: usize,
    pub path: Vec<usize>,
    pub kind: &'static str,
    pub binding: Option<u64>,
    pub children: Vec<usize>,
}

#[derive(Debug, Clone)]
pub struct InlineEvent {
    pub phase: &'static str,
    pub producer: u64,
    pub consumer_bindings: Vec<u64>,
    pub site_kind: &'static str,
}

#[derive(Debug, Clone)]
pub struct SelectResult {
    pub phase: &'static str,
    pub branch: usize,
    pub join: usize,
    pub binding: u64,
    pub condition_bindings: Vec<u64>,
    pub then_predecessor: usize,
    pub else_predecessor: usize,
    pub then_value: u64,
    pub else_value: u64,
}

#[derive(Debug, Clone)]
pub struct FunctionTrace {
    pub prototype: usize,
    pub instruction_count: usize,
    pub function_id: String,
    pub phase: &'static str,
    pub registers: BTreeMap<u64, Register>,
    pub lifted: BTreeMap<(usize, usize), LiftedStatement>,
    pub definitions: BTreeMap<u64, Definition>,
    pub maps: Vec<MapEvent>,
    pub values: Vec<ValueOrigin>,
    pub inlines: Vec<InlineEvent>,
    pub selects: Vec<SelectResult>,
    pub pre_destruct_bindings: Vec<u64>,
    pub post_destruct_bindings: Vec<u64>,
    pub dropped_records: usize,
}

impl FunctionTrace {
    pub fn new(prototype: usize, function_id: String) -> Self {
        Self {
            prototype,
            instruction_count: 0,
            function_id,
            phase: "lifting",
            registers: BTreeMap::new(),
            lifted: BTreeMap::new(),
            definitions: BTreeMap::new(),
            maps: Vec::new(),
            values: Vec::new(),
            inlines: Vec::new(),
            selects: Vec::new(),
            pre_destruct_bindings: Vec::new(),
            post_destruct_bindings: Vec::new(),
            dropped_records: 0,
        }
    }

    fn room(&mut self) -> bool {
        if self.registers.len()
            + self.lifted.len()
            + self.definitions.len()
            + self.maps.len()
            + self.values.len()
            + self.inlines.len()
            + self.selects.len()
            >= RECORD_LIMIT
        {
            self.dropped_records += 1;
            false
        } else {
            true
        }
    }

    pub fn register(&mut self, local: &RcLocal, slot: usize, kind: &'static str) {
        if self.registers.contains_key(&local.stable_id()) {
            return;
        }
        if !self.room() {
            local.mark_lineage_incomplete();
            return;
        }
        if kind != "register" {
            local.record_definition_lineage();
        }
        self.registers.insert(
            local.stable_id(),
            Register {
                id: local.stable_id(),
                slot,
                kind,
                source_bindings: local.0.lock().2.clone(),
            },
        );
    }

    pub fn statement(&mut self, statement: LiftedStatement) {
        if self.room() {
            self.lifted
                .insert((statement.block, statement.index), statement);
        }
    }

    pub fn definition(
        &mut self,
        local: &RcLocal,
        register: &RcLocal,
        node: NodeIndex,
        site: Option<(usize, usize)>,
        dependencies: Vec<u64>,
    ) {
        if !self.room() {
            local.mark_lineage_incomplete();
            return;
        }
        local.record_definition_lineage();
        let source_bindings = local.0.lock().2.clone();
        let kind = if site.is_none() {
            "ssa_block_parameter"
        } else if source_bindings
            .iter()
            .any(|b| matches!(b.origin, ast::BindingOrigin::DebugLocal { .. }))
        {
            "recorded_source_definition"
        } else if site.and_then(|(statement, _)| self.lifted.get(&(node.index(), statement)))
            .is_some_and(|s| matches!(s.kind, "numeric_for_prep" | "generic_for_prep")) {
            "compiler_loop_control_definition"
        } else {
            "unclassified_ssa_definition"
        };
        self.definitions.insert(
            local.stable_id(),
            Definition {
                id: local.stable_id(),
                kind,
                register: register.stable_id(),
                block: node.index(),
                statement: site.map(|s| s.0),
                write_index: site.map(|s| s.1),
                dependencies,
                source_bindings,
            },
        );
    }

    pub fn local_map(&mut self, phase: &'static str, from: &RcLocal, to: &RcLocal) {
        self.local_map_ids(phase, from.stable_id(), to.stable_id());
    }

    pub fn local_map_ids(&mut self, phase: &'static str, from: u64, to: u64) {
        if from != to && self.room() {
            self.maps.push(MapEvent {
                phase,
                from,
                to,
            });
        }
    }

    pub fn inline_event(&mut self, event: InlineEvent) {
        if self.room() { self.inlines.push(event); }
    }

    fn value(&mut self, value: &mut ast::RValue, block: usize, statement: usize,
             path: Vec<usize>, depth: usize, function: &std::sync::Arc<str>) -> Option<usize> {
        if depth >= 256 { self.dropped_records += 1; return None; }
        if !self.room() { return None; }
        let id = self.values.len();
        self.values.push(ValueOrigin { id, block, statement, path: path.clone(),
            kind: ast::emission_map::value_kind(value),
            binding: value.as_local().map(RcLocal::stable_id), children: Vec::new() });
        if let Some(origin) = ast::node_origins::value_mut(value) {
            origin.set_input(ast::node_origins::Input {
                function: function.clone(), block, statement, value: Some(id),
            });
        }
        let mut children = Vec::new();
        for (index, child) in value.rvalues_mut().into_iter().enumerate() {
            let mut child_path = path.clone();
            child_path.push(index);
            if let Some(child) = self.value(child, block, statement, child_path, depth + 1, function) {
                children.push(child);
            }
        }
        self.values[id].children = children;
        Some(id)
    }
}

/// Capture before copy propagation while lifted statement/write-slot locations
/// still refer to the same instructions. Closure bodies have their own trace.
pub fn record_values(function: &mut Function) {
    let Some(mut trace) = function.provenance.take() else { return; };
    let function_id: std::sync::Arc<str> = trace.function_id.clone().into();
    let nodes = function.graph().node_indices().collect::<Vec<_>>();
    for node in nodes {
        for (statement, item) in function.block_mut(node).unwrap().iter_mut().enumerate() {
            if trace.lifted.contains_key(&(node.index(), statement)) {
                if let Some(origin) = ast::node_origins::statement_mut(item) {
                    origin.set_input(ast::node_origins::Input {
                        function: function_id.clone(), block: node.index(), statement, value: None,
                    });
                }
            }
            if let Statement::Assign(assign) = item {
                for (index, left) in assign.left.iter_mut().enumerate() {
                    for (child, value) in left.rvalues_mut().into_iter().enumerate() {
                        trace.value(value, node.index(), statement, vec![0, index, child], 0, &function_id);
                    }
                }
            }
            for (index, value) in item.rvalues_mut().into_iter().enumerate() {
                trace.value(value, node.index(), statement, vec![1, index], 0, &function_id);
            }
        }
    }
    function.provenance = Some(trace);
}

pub fn statement_kind(statement: &Statement) -> &'static str {
    match statement {
        Statement::Assign(_) => "assignment",
        Statement::Call(_) => "call",
        Statement::MethodCall(_) => "method_call",
        Statement::If(_) => "branch",
        Statement::Return(_) => "return",
        Statement::Close(_) => "close",
        Statement::SetList(_) => "setlist",
        Statement::NumForInit(_) => "numeric_for_prep",
        Statement::NumForNext(_) => "numeric_for_step",
        Statement::GenericForInit(_) => "generic_for_prep",
        Statement::GenericForNext(_) => "generic_for_step",
        Statement::Comment(_) => "annotation",
        _ => "other",
    }
}

pub fn binding_ids(function: &Function) -> Vec<u64> {
    function
        .parameters
        .iter()
        .map(RcLocal::stable_id)
        .chain(function.blocks().flat_map(|(_, block)| {
            block
                .iter()
                .flat_map(|s| s.values())
                .map(RcLocal::stable_id)
        }))
        .chain(function.graph().edge_weights().flat_map(|edge| {
            edge.arguments.iter().flat_map(|(p, v)| {
                std::iter::once(p.stable_id())
                    .chain(v.values_read().into_iter().map(RcLocal::stable_id))
            })
        }))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

/// Recognize a two-arm SSA join without changing its representation. Each arm
/// is empty (a direct edge) or one private block with a sole edge to the join.
/// This proves which branch supplies each scalar phi input, not purity,
/// totality, source spelling, or permission to evaluate either arm eagerly.
pub fn record_selects(function: &mut Function, phase: &'static str) {
    if function.provenance.is_none() {
        return;
    }
    let (results, dropped_results) = select_results(function, phase);
    let trace = function.provenance.as_mut().unwrap();
    trace.dropped_records += dropped_results;
    for result in results {
        if trace.room() { trace.selects.push(result); }
    }
}

pub fn select_results(function: &Function, phase: &'static str) -> (Vec<SelectResult>, usize) {
    let mut results = Vec::new();
    let mut dropped_results = 0;
    for branch in function.graph().node_indices() {
        let Some((yes, no)) = function.conditional_edges(branch) else {
            continue;
        };
        let successors = [yes.target(), no.target()];
        let join_of = |arm: NodeIndex| function.unconditional_edge(arm).map(|e| e.target());
        let mut joins = BTreeSet::from([successors[0].index(), successors[1].index()]);
        joins.extend(
            successors
                .iter()
                .filter_map(|&arm| join_of(arm))
                .map(|n| n.index()),
        );
        for join in joins.into_iter().map(NodeIndex::new) {
            if join == branch || function.predecessor_blocks(join).count() != 2 {
                continue;
            }
            let arm_predecessor = |arm: NodeIndex| {
                if arm == join {
                    return Some(branch);
                }
                if arm == branch || join_of(arm) != Some(join) {
                    return None;
                }
                let predecessors = function.predecessor_blocks(arm).collect::<Vec<_>>();
                (predecessors.as_slice() == [branch]).then_some(arm)
            };
            let (Some(then_pred), Some(else_pred)) = (
                arm_predecessor(successors[0]),
                arm_predecessor(successors[1]),
            ) else {
                continue;
            };
            if then_pred == else_pred {
                continue;
            }
            let edge_args = |pred| {
                function
                    .edges(pred)
                    .find(|edge| edge.target() == join)
                    .map(|edge| &edge.weight().arguments)
            };
            let (Some(then_args), Some(else_args)) = (edge_args(then_pred), edge_args(else_pred))
            else {
                continue;
            };
            let Some(Statement::If(condition)) = function.block(branch).and_then(|b| b.last())
            else {
                continue;
            };
            let conditions = condition
                .condition
                .values_read()
                .into_iter()
                .map(RcLocal::stable_id)
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect::<Vec<_>>();
            for (parameter, then_value) in then_args {
                let Some((_, else_value)) = else_args.iter().find(|(p, _)| p == parameter) else {
                    continue;
                };
                let (Some(then_value), Some(else_value)) =
                    (then_value.as_local(), else_value.as_local())
                else {
                    continue;
                };
                if then_value == else_value || then_value == parameter || else_value == parameter {
                    continue;
                }
                if results.len() >= RECORD_LIMIT {
                    dropped_results += 1;
                    continue;
                }
                results.push(SelectResult {
                    phase,
                    branch: branch.index(),
                    join: join.index(),
                    binding: parameter.stable_id(),
                    condition_bindings: conditions.clone(),
                    then_predecessor: then_pred.index(),
                    else_predecessor: else_pred.index(),
                    then_value: then_value.stable_id(),
                    else_value: else_value.stable_id(),
                });
            }
        }
    }
    results.sort_by_key(|r| (r.branch, r.join, r.binding));
    (results, dropped_results)
}

