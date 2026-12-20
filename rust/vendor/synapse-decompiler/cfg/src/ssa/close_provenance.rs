//! Retain the lifetime evidence that would otherwise disappear with `Close`.
//!
//! This analysis runs on the original statement order after SSA renaming and
//! before inlining/CFG simplification. Close operands still name VM registers;
//! `old_locals` relates every SSA use to those registers. Certificates describe
//! capture sites, not just result definitions, so local coalescing cannot turn
//! an unrelated, unclosed capture into a proven iteration cell.

use ast::{ForId, ForOrigin, LocalRw, RcLocal, Statement, Upvalue};
use petgraph::{stable_graph::NodeIndex, visit::EdgeRef};
use rustc_hash::{FxHashMap, FxHashSet};

use crate::function::Function;

type CaptureSite = (NodeIndex, usize, RcLocal);

fn ref_captures(statement: &Statement) -> impl Iterator<Item = &RcLocal> {
    // NEWCLOSURE is still a separate assignment at this point. Its child
    // function is a different CFG; only the parent's capture operands belong
    // to this lifetime analysis.
    statement
        .as_assign()
        .into_iter()
        .flat_map(|assign| assign.right.iter())
        .filter_map(|value| value.as_closure())
        .flat_map(|closure| closure.upvalues.iter())
        .filter_map(|upvalue| match upvalue {
            Upvalue::Ref(local) => Some(local),
            Upvalue::Copy(_) => None,
        })
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum CellState {
    Uncaptured,
    Open,
    Closed,
}

fn prove_result(
    function: &Function,
    old_locals: &FxHashMap<RcLocal, RcLocal>,
    header: NodeIndex,
    origin: ForOrigin,
    register: &RcLocal,
) -> Option<FxHashSet<CaptureSite>> {
    let (body_edge, _) = function.conditional_edges(header)?;
    let body_entry = body_edge.target();
    if origin.body_pc >= origin.step_pc
        || function.block_pc_range(body_entry)?.start != origin.body_pc
        || function.block_pc_range(header)?.start != origin.step_pc
    {
        return None;
    }
    let mut work = vec![(body_entry, CellState::Uncaptured)];
    let mut visited = FxHashSet::default();
    let mut captures = FxHashSet::default();
    while let Some((node, mut state)) = work.pop() {
        if !visited.insert((node, state)) {
            continue;
        }
        let range = function.block_pc_range(node)?;
        // Leaving the original bytecode body ends the source iteration, on a
        // backedge/continue as well as break. The VM must already have closed
        // every cell captured on that path. RETURN is checked below because it
        // closes all open cells itself.
        if node == header || range.start < origin.body_pc || range.start >= origin.step_pc {
            if state == CellState::Open {
                return None;
            }
            continue;
        }
        if range.end >= origin.step_pc {
            return None;
        }
        let mut returned = false;
        for (index, statement) in function.block(node)?.iter().enumerate() {
            if let Statement::Close(close) = statement {
                if state == CellState::Open && close.locals.contains(register) {
                    state = CellState::Closed;
                }
                continue;
            }
            if state == CellState::Closed
                && statement
                    .values()
                    .iter()
                    .any(|local| old_locals.get(*local) == Some(register))
            {
                // Closing early and then using/writing/recapturing the VM
                // register cannot be represented by one source loop binding.
                return None;
            }
            for local in ref_captures(statement) {
                if old_locals.get(local) == Some(register) {
                    captures.insert((node, index, local.clone()));
                    state = CellState::Open;
                }
            }
            if matches!(statement, Statement::Return(_)) {
                returned = true;
                break;
            }
            // The lifter has not built nested statement blocks yet. Refuse a
            // different input dialect rather than silently miss nested uses.
            if matches!(statement, Statement::If(branch)
                if !branch.then_block.lock().is_empty() || !branch.else_block.lock().is_empty())
                || matches!(
                    statement,
                    Statement::While(_)
                        | Statement::Repeat(_)
                        | Statement::GenericFor(_)
                        | Statement::NumericFor(_)
                )
            {
                return None;
            }
        }
        if returned {
            continue;
        }
        let successors = function.successor_blocks(node).collect::<Vec<_>>();
        if successors.is_empty() {
            return None;
        }
        // SSA edge arguments have no original VM operation. All original
        // reads/writes/captures, including CLOSEUPVALS, were checked above.
        work.extend(successors.into_iter().map(|target| (target, state)));
    }
    Some(captures)
}

/// Return whether any outgoing Ref capture exists in the input dialect used by
/// UpvaluesOpen. Incoming upvalues are grouped by SSA definition creation and
/// are deliberately not inferred from this outgoing-site fact.
pub(super) fn record(function: &mut Function, old_locals: &FxHashMap<RcLocal, RcLocal>) -> bool {
    let _phase = ast::telemetry::Span::new("SSA_CLOSE_PROVENANCE");
    function.iteration_capture_proofs.clear();
    function.iteration_capture_obligations.clear();
    let mut sites: FxHashMap<CaptureSite, FxHashSet<ForId>> = function
        .blocks()
        .flat_map(|(node, block)| {
            block
                .iter()
                .enumerate()
                .flat_map(move |(index, statement)| {
                    ref_captures(statement)
                        .map(move |local| ((node, index, local.clone()), FxHashSet::default()))
                })
        })
        .collect();
    if sites.is_empty() {
        return false;
    }
    let mut obligations: FxHashMap<RcLocal, FxHashSet<ForId>> = FxHashMap::default();
    for (header, block) in function.blocks() {
        let Some(next) = block.last().and_then(|s| s.as_generic_for_next()) else {
            continue;
        };
        let Some(origin) = next.origin() else {
            continue;
        };
        for result in next.res_locals.iter().filter_map(|value| value.as_local()) {
            let Some(register) = old_locals.get(result) else {
                continue;
            };
            let result_captures = sites
                .keys()
                .filter(|(node, _, local)| {
                    old_locals.get(local) == Some(register)
                        && function.block_pc_range(*node).is_some_and(|range| {
                            range.start >= origin.body_pc && range.end < origin.step_pc
                        })
                })
                .collect::<Vec<_>>();
            if result_captures.is_empty() {
                continue;
            }
            for (_, _, local) in result_captures {
                obligations
                    .entry(local.clone())
                    .or_default()
                    .insert(origin.id());
            }
            if let Some(captures) = prove_result(function, old_locals, header, origin, register) {
                for site in captures {
                    sites.get_mut(&site).unwrap().insert(origin.id());
                }
            }
        }
    }
    function.iteration_capture_obligations = obligations;
    for ((_, _, local), proofs) in sites {
        merge(&mut function.iteration_capture_proofs, local, proofs);
    }
    true
}

fn merge(map: &mut FxHashMap<RcLocal, FxHashSet<ForId>>, local: RcLocal, proofs: FxHashSet<ForId>) {
    map.entry(local)
        .and_modify(|existing| existing.retain(|id| proofs.contains(id)))
        .or_insert(proofs);
}

pub(super) fn apply_local_map(function: &mut Function, local_map: &FxHashMap<RcLocal, RcLocal>) {
    if local_map.is_empty() || function.iteration_capture_proofs.is_empty() {
        return;
    }
    for (mut local, proofs) in std::mem::take(&mut function.iteration_capture_proofs) {
        let mut seen = FxHashSet::default();
        while let Some(next) = local_map.get(&local) {
            if !seen.insert(local.clone()) {
                // Other SSA consumers require acyclic maps. Do not retain a
                // lifetime certificate if that invariant was violated.
                function.iteration_capture_proofs.clear();
                return;
            }
            local = next.clone();
        }
        merge(&mut function.iteration_capture_proofs, local, proofs);
    }
    for (mut local, obligations) in std::mem::take(&mut function.iteration_capture_obligations) {
        let mut seen = FxHashSet::default();
        while let Some(next) = local_map.get(&local) {
            if !seen.insert(local.clone()) {
                function.iteration_capture_proofs.clear();
                break;
            }
            local = next.clone();
        }
        function
            .iteration_capture_obligations
            .entry(local)
            .or_default()
            .extend(obligations);
    }
}

