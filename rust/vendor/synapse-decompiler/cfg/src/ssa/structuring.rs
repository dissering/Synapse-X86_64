use ast::{LocalRw, Reduce, UnaryOperation};

use itertools::Itertools;
use petgraph::{
    stable_graph::{EdgeIndex, NodeIndex},
    visit::{DfsPostOrder, EdgeRef},
    Direction,
};
use rustc_hash::FxHashMap;
use tuple::Map;

use crate::{
    block::{BlockEdge, BranchType},
    function::Function,
};

#[derive(Debug)]
pub enum PatternOperator {
    And,
    Or,
}

impl From<PatternOperator> for ast::BinaryOperation {
    fn from(val: PatternOperator) -> Self {
        match val {
            PatternOperator::And => ast::BinaryOperation::And,
            PatternOperator::Or => ast::BinaryOperation::Or,
        }
    }
}

#[derive(Debug)]
pub struct ConditionalAssignmentPattern {
    assigner: NodeIndex,
    next: NodeIndex,
    tested_local: ast::RcLocal,
    assigned_local: ast::RcLocal,
    assigned_value: ast::RValue,
    parameter: ast::RcLocal,
    operator: PatternOperator,
}

type ConditionalSequenceConfiguration = (bool, bool);

#[derive(Debug)]
pub struct ConditionalSequencePattern {
    first_node: NodeIndex,
    second_node: NodeIndex,
    short_circuit: NodeIndex,
    assign: bool,
    inverted: bool,
    final_condition: ast::RValue,
}

#[derive(Debug)]
pub struct GenericForNextPattern {
    body_node: NodeIndex,
    res_locals: Vec<ast::RcLocal>,
    // generator is not necessarily a local in Luau
    // it is commonly something like: `generator or __get_builtin("iter")`
    generator: ast::RValue,
    state: ast::RcLocal,
    internal_control: ast::RcLocal,
}

fn simplify_condition(function: &mut Function, node: NodeIndex) -> bool {
    let block = function.block_mut(node).unwrap();
    if let Some(if_stat) = block.last_mut().and_then(|s| s.as_if_mut()) {
        if let Some(unary) = if_stat.condition.as_unary()
            && unary.operation == UnaryOperation::Not
        {
            if_stat.condition = *unary.value.clone();
            let (then_edge, else_edge) = function.conditional_edges(node).unwrap().map(|e| e.id());
            let (then_edge, else_edge) = function.graph_mut().index_twice_mut(then_edge, else_edge);
            then_edge.branch_type = BranchType::Else;
            else_edge.branch_type = BranchType::Then;
            return true;
        } else if let Some(binary) = if_stat.condition.as_binary() {
            if binary.left.as_literal().is_some() && binary.right.as_literal().is_none() {
                if_stat.condition = ast::Binary::new(
                    *binary.right.clone(),
                    *binary.left.clone(),
                    match binary.operation {
                        ast::BinaryOperation::Equal => ast::BinaryOperation::Equal,
                        ast::BinaryOperation::NotEqual => ast::BinaryOperation::NotEqual,
                        ast::BinaryOperation::LessThan => ast::BinaryOperation::GreaterThan,
                        ast::BinaryOperation::LessThanOrEqual => {
                            ast::BinaryOperation::GreaterThanOrEqual
                        }
                        ast::BinaryOperation::GreaterThan => ast::BinaryOperation::LessThan,
                        ast::BinaryOperation::GreaterThanOrEqual => {
                            ast::BinaryOperation::LessThanOrEqual
                        }
                        _ => return false,
                    },
                )
                .into();
                return true;
            }
        }
    }
    false
}

fn single_assign(block: &ast::Block) -> Option<&ast::Assign> {
    if block.len() == 1
        && let Some(assign) = block.last().unwrap().as_assign()
        && assign.left.len() == 1
    {
        Some(assign)
    } else {
        None
    }
}

/// Match edge transports without cloning their expression trees. Collecting
/// into a map preserves the original distinct-key count and last-value-wins
/// behavior even for hand-built edges with repeated destinations.
fn argument_refs(arguments: &[(ast::RcLocal, ast::RValue)]) -> FxHashMap<&ast::RcLocal, &ast::RValue> {
    arguments.iter().map(|(local, value)| (local, value)).collect()
}

fn match_conditional_sequence(
    function: &Function,
    node: NodeIndex,
    captured: &impl Fn(&ast::RcLocal) -> bool,
) -> Option<ConditionalSequencePattern> {
    // TODO: check if len() == 1?
    let block = function.block(node).unwrap();
    if let Some(r#if) = block.last().and_then(|s| s.as_if()) {
        let first_condition = &r#if.condition;
        let test_pattern = |second_conditional, other, other_args: FxHashMap<&ast::RcLocal, &ast::RValue>| {
            let second_conditional_successors = function.edges(second_conditional).collect_vec();
            let second_block = function.block(second_conditional).unwrap();
            if let Some(second_conditional_if) = second_block.last().and_then(|s| s.as_if()) {
                if second_conditional_successors.len() == 2
                    && let Ok(edge_to_other) = second_conditional_successors
                        .iter()
                        .filter(|&s| {
                            s.target() == other
                                && s.weight()
                                    .arguments
                                    .iter()
                                    .all(|(p, _)| other_args.contains_key(p))
                        })
                        .exactly_one()
                {
                    if second_block.len() == 2 {
                        if let ast::Statement::Assign(assign) = &second_block[0] {
                            // Ordinary SSA definitions cannot be read on the
                            // skipped path except through the checked phi edge.
                            // Captured versions share storage: hoisting this
                            // write would change the cell even when skipped.
                            let values_written = assign.values_written();
                            if values_written.len() == 1
                                && !captured(values_written[0])
                                && !assign.reads_own_target()
                                && second_conditional_if.condition
                                    == values_written[0].clone().into()
                            {
                                let valid = if other_args.len() == 1
                                    && let Ok((_, ast::RValue::Local(local))) =
                                        edge_to_other.weight().arguments.iter().exactly_one()
                                    && local == values_written[0]
                                {
                                    true
                                } else {
                                    other_args.is_empty()
                                };
                                if valid {
                                    assert!(assign.right.len() == 1);
                                    return Some((assign.right[0].clone(), true));
                                }
                            }
                        }
                        return None;
                    } else if second_block.len() == 1
                        && edge_to_other
                            .weight()
                            .arguments
                            .iter()
                            .all(|(k, v)| other_args.get(k).is_some_and(|rv| *rv == v))
                    {
                        return Some((second_conditional_if.condition.clone(), false));
                    }
                }
            }
            None
        };
        let first_terminator = function.conditional_edges(node).unwrap();
        let (then_edge, else_edge) = first_terminator;
        if function.predecessor_blocks(then_edge.target()).count() == 1
            && then_edge.weight().arguments.is_empty()
            && let else_args = argument_refs(&else_edge.weight().arguments)
            && let Some((second_condition, assign)) =
                test_pattern(then_edge.target(), else_edge.target(), else_args)
        {
            let second_terminator = function.conditional_edges(then_edge.target()).unwrap();
            if second_terminator.0.target() == else_edge.target() {
                Some(ConditionalSequencePattern {
                    first_node: node,
                    second_node: then_edge.target(),
                    short_circuit: else_edge.target(),
                    assign,
                    inverted: true,
                    final_condition: ast::Binary::new(
                        ast::Unary::new(first_condition.clone(), ast::UnaryOperation::Not).into(),
                        second_condition,
                        ast::BinaryOperation::Or,
                    )
                    .into(),
                })
            } else {
                Some(ConditionalSequencePattern {
                    first_node: node,
                    second_node: then_edge.target(),
                    short_circuit: else_edge.target(),
                    assign,
                    inverted: false,
                    final_condition: ast::Binary::new(
                        first_condition.clone(),
                        second_condition,
                        ast::BinaryOperation::And,
                    )
                    .into(),
                })
            }
        } else if function.predecessor_blocks(else_edge.target()).count() == 1
            && else_edge.weight().arguments.is_empty()
            && let then_args = argument_refs(&then_edge.weight().arguments)
            && let Some((second_condition, assign)) =
                test_pattern(else_edge.target(), then_edge.target(), then_args)
        {
            let second_terminator = function.conditional_edges(else_edge.target()).unwrap();
            if first_terminator.0.target() == second_terminator.0.target() {
                Some(ConditionalSequencePattern {
                    first_node: node,
                    second_node: else_edge.target(),
                    short_circuit: then_edge.target(),
                    assign,
                    inverted: false,
                    final_condition: ast::Binary::new(
                        first_condition.clone(),
                        second_condition,
                        ast::BinaryOperation::Or,
                    )
                    .into(),
                })
            } else {
                Some(ConditionalSequencePattern {
                    first_node: node,
                    second_node: else_edge.target(),
                    short_circuit: then_edge.target(),
                    assign,
                    inverted: true,
                    final_condition: ast::Binary::new(
                        ast::Unary::new(first_condition.clone(), ast::UnaryOperation::Not).into(),
                        second_condition,
                        ast::BinaryOperation::And,
                    )
                    .into(),
                })
            }
        } else {
            None
        }
    } else {
        None
    }
}

pub fn structure_conditionals(function: &mut Function, captured: &impl Fn(&ast::RcLocal) -> bool) -> bool {
    structure_conditionals_with_changes(function, captured).changed
}

#[derive(Clone, Copy, Debug, Default)]
pub struct ConditionalChanges {
    /// Any rewrite: preserves the existing outer fixed-point termination rule.
    pub changed: bool,
    /// A rewrite may have changed graph adjacency, invalidating dominators.
    pub topology_changed: bool,
}

pub fn structure_conditionals_with_changes(function: &mut Function, captured: &impl Fn(&ast::RcLocal) -> bool) -> ConditionalChanges {
    let mut did_structure = false;
    let mut topology_changed = false;
    // TODO: does this need to be in dfs post order?
    let mut dfs = DfsPostOrder::new(function.graph(), function.entry().unwrap());
    while let Some(node) = dfs.next(function.graph()) {
        if simplify_condition(function, node) {
            did_structure = true;
        }
        if structure_bool_conditional(function, node, captured) {
            did_structure = true;
            topology_changed = true;
        }

        if let Some(pattern) = match_conditional_sequence(function, node, captured)
            // TODO: can we continue?
            && &Some(pattern.second_node) != function.entry()
        {
            let second_to_sc_edges = function
                .edges(pattern.second_node)
                .filter(|e| e.target() == pattern.short_circuit)
                .collect::<Vec<_>>();
            assert!(second_to_sc_edges.len() == 1);
            let second_to_sc_args = second_to_sc_edges[0].weight().arguments.clone();
            let first_to_sc_edges = function
                .edges(pattern.first_node)
                .filter(|e| e.target() == pattern.short_circuit)
                .collect::<Vec<_>>();
            assert!(first_to_sc_edges.len() == 1);
            let first_to_sc_edge = first_to_sc_edges[0].id();
            // Merging `first` and `second` collapses both of their edges to the
            // short-circuit node into a single edge, so the merged edge can only
            // carry ONE set of arguments. The rewrite below overwrites `first`'s
            // arguments with `second`'s. That is only sound when `first`'s value
            // for a shared parameter is the same as `second`'s (a genuine
            // short-circuit) — otherwise `first` carried a *distinct* early-exit
            // result that would be silently destroyed.
            //
            // The signature of such a distinct early exit is a constant literal
            // on `first`'s edge that differs from `second`'s value, e.g.
            // `if (A or B) then return true` lifts to `first -> sc(X = true)`
            // while the fall-through computes `X = CanCollide and ...`. Clobbering
            // `X = true` turns `(A or B) or rest` into `not (A or B) and rest`
            // (observed: QuickTeleport `isGroundHit` excluding floor-hitbox parts).
            // When that happens, bail out and leave the conditional for
            // `structure_bool_conditional` / `make_bool_conditional`, which
            // reconstruct it as a correct `or`/`and`.
            let clobber_destroys_value = function
                .graph()
                .edge_weight(first_to_sc_edge)
                .unwrap()
                .arguments
                .iter()
                .any(|(k, v)| {
                    second_to_sc_args
                            .iter()
                            .find(|(k2, _)| k2 == k)
                            .is_some_and(|(_, v2)| v2 != v)
                        // The only differing value an and/or merge can retain
                        // is its own short-circuit operand. An unrelated local
                        // is just as observable as a differing literal.
                        && pattern.final_condition.as_binary()
                            .is_none_or(|binary| binary.left.as_ref() != v)
                });
            if !clobber_destroys_value {
                for arg in &mut function
                    .graph_mut()
                    .edge_weight_mut(first_to_sc_edge)
                    .unwrap()
                    .arguments
                {
                    if let Some(new_arg) = second_to_sc_args.iter().find(|(k, _)| k == &arg.0) {
                        *arg = new_arg.clone();
                    }
                }

                let second_terminator = function.conditional_edges(pattern.second_node).unwrap();
                let other_edge = if second_terminator.0.target() == pattern.short_circuit {
                    second_terminator.1
                } else {
                    second_terminator.0
                };
                let other_edge = other_edge.id();
                assert!(skip_over_node(function, pattern.first_node, other_edge));

                let mut removed_block = function.remove_block(pattern.second_node).unwrap();
                let first_node = pattern.first_node;
                if pattern.assign {
                    let assign = removed_block.first_mut().unwrap().as_assign_mut().unwrap();
                    assign.right = vec![pattern.final_condition.reduce()];
                } else {
                    let removed_if = removed_block.last_mut().unwrap().as_if_mut().unwrap();
                    removed_if.condition = pattern.final_condition.reduce_condition();
                }
                if pattern.inverted {
                    let removed_if = removed_block.last_mut().unwrap().as_if_mut().unwrap();
                    // TODO: unnecessary clone?
                    removed_if.condition =
                        ast::Unary::new(removed_if.condition.clone(), UnaryOperation::Not)
                            .reduce_condition();
                }
                let first_block = function.block_mut(first_node).unwrap();
                first_block.pop();
                first_block.extend(removed_block.0);
                did_structure = true;
                topology_changed = true;
            }
        }

        if try_remove_unnecessary_condition(function, node) {
            did_structure = true;
            topology_changed = true;
        }
    }

    ConditionalChanges { changed: did_structure, topology_changed }
}

/// The value-exact `and`/`or` form of the select ending at `node`'s `if`
/// (`ast::select_value`, shared with the de-inliners).
fn make_bool_conditional(
    function: &mut Function,
    node: NodeIndex,
    then_value: ast::RValue,
    else_value: ast::RValue,
) -> Option<ast::RValue> {
    let block = function.block_mut(node).unwrap();
    let r#if = block.last_mut().unwrap().as_if_mut().unwrap();
    ast::select_value(&mut r#if.condition, then_value, else_value)
}

/// The local a collapsed conditional's value is assigned to in its head. The
/// target's phi parameter itself once the collapsed blocks are all its
/// predecessors: the phi then reads only that parameter and goes. While
/// another predecessor keeps the phi, a second definition of the parameter
/// would leave SSA form, which destruction relies on: it joined a value live
/// across that definition (`c, a = a, c` after `if a then a = ... end`
/// printed as `a = c; c = a`).
fn collapsed_value_local(
    function: &Function,
    param: &ast::RcLocal,
    target: NodeIndex,
    collapsed: &[NodeIndex],
) -> ast::RcLocal {
    if function.predecessor_blocks(target).all(|predecessor| collapsed.contains(&predecessor)) {
        param.clone()
    } else {
        let local = ast::RcLocal::default();
        local.inherit_source_bindings(param);
        local
    }
}

// TODO: `return if g then true else false` in luau?
// local a; if g then a = true else a = false end; return a -> return g and true or false
// local a; if g then a = false else a = true end; return a -> return not g
// local a; if g == 1 then a = true else a = false end; return a -> return g == 1
/// A return value that, in tail/return position, can yield MORE than one value.
/// Collapsing such an arm of a return-diamond through `and`/`or` (which adjust
/// their operands to one value) would truncate it, changing semantics. Mirrors
/// `ast::deinline::is_scalar_return_value` (negated), which is not reachable from
/// the `cfg` crate.
fn is_multret_tail(rv: &ast::RValue) -> bool {
    matches!(
        rv,
        ast::RValue::Call(_)
            | ast::RValue::MethodCall(_)
            | ast::RValue::VarArg(_)
            | ast::RValue::Select(_)
    )
}

/// Collapses an `if` whose arms only choose the value of one phi into a
/// select (`c and x or y`) bound to a local, which the edges pass to the phi.
/// A captured version (`captured`) shares its cell with the other versions
/// of its group: an arm assigning one writes the cell that closures see. The
/// collapse drops the arm, so its write survives only where the phi it
/// feeds is a cell version too (the edge or the select then writes the
/// cell); an arm writing a cell into a plain phi is kept.
fn structure_bool_conditional(
    function: &mut Function,
    node: NodeIndex,
    captured: &impl Fn(&ast::RcLocal) -> bool,
) -> bool {
    let match_triangle = |assigner, next, next_args: FxHashMap<&ast::RcLocal, &ast::RValue>| {
        if let Some(edge_to_next) = function.unconditional_edge(assigner)
            && edge_to_next.target() == next
            && edge_to_next.weight().arguments.iter().all(|(p, _)| next_args.contains_key(p))
            && let Some(assign) = single_assign(function.block(assigner).unwrap())
            // TODO: allow multiple unused (excl. first) locals in left
            && assign.left.len() == 1 && assign.right.len() == 1
            && let ast::LValue::Local(assigned_local) = &assign.left[0]
            // In SSA the only other use the assigned local can have is its own
            // closure's self capture, which pins the value to this block.
            && !assign.reads_own_target()
            && next_args.len() == 1 && let Ok((param, ast::RValue::Local(arg))) = edge_to_next.weight().arguments.iter().exactly_one()
            && arg == assigned_local
            && (!captured(assigned_local) || captured(param))
        {
            // TODO: unnecessary clone
            Some((param, assign.right[0].clone(), (*next_args[param]).clone()))
        } else {
            None
        }
    };

    if let Some(ast::Statement::If(_)) = function.block(node).unwrap().last() {
        let (then_edge, else_edge) = function.conditional_edges(node).unwrap();
        if then_edge.target() == else_edge.target() {
            if let Ok((res_local, then_value, else_value)) = then_edge
                .weight()
                .arguments
                .iter()
                .filter_map(|(p, a)| {
                    else_edge
                        .weight()
                        .arguments
                        .iter()
                        .find(|(p1, _)| p == p1)
                        .map(|(_, a1)| (p, a, a1))
                })
                .exactly_one()
            {
                let res_local = collapsed_value_local(function, res_local, then_edge.target(), &[node]);
                let (then_edge, else_edge) = (then_edge.id(), else_edge.id());
                // TODO: unnecessary clones
                let then_value = then_value.clone();
                let else_value = else_value.clone();

                if let Some(res) = make_bool_conditional(function, node, then_value, else_value) {
                    function
                        .graph_mut()
                        .edge_weight_mut(then_edge)
                        .unwrap()
                        .arguments[0]
                        .1 = res_local.clone().into();
                    function
                        .graph_mut()
                        .edge_weight_mut(else_edge)
                        .unwrap()
                        .arguments[0]
                        .1 = res_local.clone().into();
                    let block = function.block_mut(node).unwrap();
                    let r#if = block.last_mut().unwrap().as_if_mut().unwrap();
                    r#if.condition = res_local.clone().into();
                    let pos = block.len() - 1;
                    block.insert(
                        pos,
                        ast::Assign::new(vec![res_local.into()], vec![res]).into(),
                    );
                    true
                } else {
                    false
                }
            } else {
                false
            }
        } else if then_edge.weight().arguments.is_empty()
            && function
                .predecessor_blocks(then_edge.target())
                .exactly_one()
                .is_ok()
            && let else_args = argument_refs(&else_edge.weight().arguments)
            && let Some((res_local, then_value, else_value)) =
                match_triangle(then_edge.target(), else_edge.target(), else_args)
        {
            let then_block = then_edge.target();
            let res_local = collapsed_value_local(function, res_local, else_edge.target(), &[node, then_block]);
            let (then_edge, else_edge) = (
                function.unconditional_edge(then_block).unwrap().id(),
                else_edge.id(),
            );
            if let Some(res) = make_bool_conditional(function, node, then_value, else_value) {
                function
                    .graph_mut()
                    .edge_weight_mut(then_edge)
                    .unwrap()
                    .arguments[0]
                    .1 = res_local.clone().into();
                function
                    .graph_mut()
                    .edge_weight_mut(else_edge)
                    .unwrap()
                    .arguments[0]
                    .1 = res_local.clone().into();
                skip_over_node(function, node, then_edge);
                if function.predecessor_blocks(then_block).next().is_none() {
                    function.remove_block(then_block);
                }
                let block = function.block_mut(node).unwrap();
                let r#if = block.last_mut().unwrap().as_if_mut().unwrap();
                r#if.condition = res_local.clone().into();
                let pos = block.len() - 1;
                block.insert(
                    pos,
                    ast::Assign::new(vec![res_local.into()], vec![res]).into(),
                );
                true
            } else {
                false
            }
        } else if else_edge.weight().arguments.is_empty()
            && function
                .predecessor_blocks(else_edge.target())
                .exactly_one()
                .is_ok()
            && let then_args = argument_refs(&then_edge.weight().arguments)
            && let Some((res_local, else_value, then_value)) =
                match_triangle(else_edge.target(), then_edge.target(), then_args)
        {
            let else_block = else_edge.target();
            let res_local = collapsed_value_local(function, res_local, then_edge.target(), &[node, else_block]);
            let (then_edge, else_edge) = (
                then_edge.id(),
                function.unconditional_edge(else_block).unwrap().id(),
            );
            if let Some(res) = make_bool_conditional(function, node, then_value, else_value) {
                function
                    .graph_mut()
                    .edge_weight_mut(then_edge)
                    .unwrap()
                    .arguments[0]
                    .1 = res_local.clone().into();
                function
                    .graph_mut()
                    .edge_weight_mut(else_edge)
                    .unwrap()
                    .arguments[0]
                    .1 = res_local.clone().into();
                skip_over_node(function, node, else_edge);
                if function.predecessor_blocks(else_block).next().is_none() {
                    function.remove_block(else_block);
                }
                let block = function.block_mut(node).unwrap();
                let r#if = block.last_mut().unwrap().as_if_mut().unwrap();
                r#if.condition = res_local.clone().into();
                let pos = block.len() - 1;
                block.insert(
                    pos,
                    ast::Assign::new(vec![res_local.into()], vec![res]).into(),
                );
                true
            } else {
                false
            }
        } else if function.predecessor_blocks(then_edge.target()).exactly_one().is_ok()
            && let Ok(then_next) = function.successor_blocks(then_edge.target()).exactly_one()
            && function.predecessor_blocks(else_edge.target()).exactly_one().is_ok()
            && let Ok(else_next) = function.successor_blocks(else_edge.target()).exactly_one()
            && then_next == else_next
            && let Some(then_assign) = single_assign(function.block(then_edge.target()).unwrap())
            // TODO: allow multiple unused (excl. first) locals in left
            && then_assign.left.len() == 1 && then_assign.right.len() == 1
            && let Some(else_assign) = single_assign(function.block(else_edge.target()).unwrap())
            // TODO: allow multiple unused (excl. first) locals in left
            && else_assign.left.len() == 1 && else_assign.right.len() == 1
            && let Ok((then_param, ast::RValue::Local(then_arg))) = then_edge.weight().arguments.iter().exactly_one()
            && let Ok((else_param, ast::RValue::Local(else_arg))) = else_edge.weight().arguments.iter().exactly_one()
            && then_param == else_param
            && then_assign.left[0].as_local() == Some(then_arg)
            && else_assign.left[0].as_local() == Some(else_arg)
            && (captured(then_param) || !captured(then_arg) && !captured(else_arg))
            // As in `match_triangle`: no arm may be a self-capturing closure.
            && !then_assign.reads_own_target()
            && !else_assign.reads_own_target()
        {
            // TODO: make sure then_arg and else_arg arent used outside their respective assigner blocks
            // and the arguments passed to next
            let then_value = then_assign.right[0].clone();
            let else_value = else_assign.right[0].clone();
            let then_block = then_edge.target();
            let else_block = else_edge.target();
            let res_local = collapsed_value_local(function, then_param, then_next, &[node, then_block, else_block]);
            let (then_edge, else_edge) = (
                function.unconditional_edge(then_block).unwrap().id(),
                function.unconditional_edge(else_block).unwrap().id(),
            );
            if let Some(res) = make_bool_conditional(function, node, then_value, else_value) {
                function
                    .graph_mut()
                    .edge_weight_mut(then_edge)
                    .unwrap()
                    .arguments[0]
                    .1 = res_local.clone().into();
                function
                    .graph_mut()
                    .edge_weight_mut(else_edge)
                    .unwrap()
                    .arguments[0]
                    .1 = res_local.clone().into();
                skip_over_node(function, node, then_edge);
                if function.predecessor_blocks(then_block).next().is_none() {
                    function.remove_block(then_block);
                }
                skip_over_node(function, node, else_edge);
                if function.predecessor_blocks(else_block).next().is_none() {
                    function.remove_block(else_block);
                }
                let block = function.block_mut(node).unwrap();
                let r#if = block.last_mut().unwrap().as_if_mut().unwrap();
                r#if.condition = res_local.clone().into();
                let pos = block.len() - 1;
                block.insert(
                    pos,
                    ast::Assign::new(vec![res_local.into()], vec![res]).into(),
                );
                true
            } else {
                false
            }
        } else if let (then_target, else_target) = (then_edge.target(), else_edge.target())
            && function
                .predecessor_blocks(then_target)
                .exactly_one()
                .is_ok()
            && function
                .predecessor_blocks(else_target)
                .exactly_one()
                .is_ok()
            && function.successor_blocks(then_target).next().is_none()
            && function.successor_blocks(else_target).next().is_none()
            && let Ok(ast::Statement::Return(ast::Return {
                values: then_values,
                ..
            })) = function.block(then_target).unwrap().iter().exactly_one()
            && let Ok(then_value) = then_values.iter().exactly_one()
            && let Ok(ast::Statement::Return(ast::Return {
                values: else_values,
                ..
            })) = function.block(else_target).unwrap().iter().exactly_one()
            && let Ok(else_value) = else_values.iter().exactly_one()
        {
            // TODO: unnecessary clones
            let then_value = then_value.clone();
            let else_value = else_value.clone();

            // Both arms are `return <single value>` and the collapsed result is
            // pushed straight into a multret return position below
            // (`block.push(Return::new(vec![res]))`). If either value is a multret
            // tail (a call / method call / vararg / select), the `cond and then or
            // else` form built by `make_bool_conditional` truncates it to ONE
            // value, whereas the original `return tail` propagates ALL of its
            // values (C7: `if flag then return a() end return b()` returned only
            // a()'s first value). Refuse the collapse so the genuine
            // `if c then return a() else return b() end` is preserved. A single-LHS
            // *assignment* (the assign/triangle branches above) truncates anyway,
            // so this guard is scoped to the return-diamond branch only.
            if is_multret_tail(&then_value) || is_multret_tail(&else_value) {
                return false;
            }
            // Two RETURNs are two source `return`s: `return c and a or b`
            // compiles to one. Only `return true` / `return false` arms on a
            // condition that is already a boolean fold, into the plain
            // `return a == b`; other values keep the source's
            // `if c then return a end return b`.
            let condition_is_boolean = function
                .block(node)
                .and_then(|block| block.last())
                .and_then(|statement| statement.as_if())
                .is_some_and(|r#if| ast::is_boolean(&r#if.condition));
            if !condition_is_boolean
                || !matches!(
                    (&then_value, &else_value),
                    (
                        ast::RValue::Literal(ast::Literal::Boolean(_)),
                        ast::RValue::Literal(ast::Literal::Boolean(_))
                    )
                )
            {
                return false;
            }

            if let Some(res) = make_bool_conditional(function, node, then_value, else_value) {
                function.remove_block(then_target);
                function.remove_block(else_target);
                let block = function.block_mut(node).unwrap();
                block.pop();
                block.push(ast::Return::new(vec![res]).into());
                true
            } else {
                false
            }
        } else {
            false
        }
    } else {
        false
    }
    //todo!();
}

// TODO: STYLE: better argument names
// `before -> skip -> after` to `before -> after`.
// multiple `before -> skip` edges can exist.
// multiple `skip -> after` edges can exist, but we decide which to use based on
// the edge index
// updates edges
fn skip_over_node(
    function: &mut Function,
    before_node: NodeIndex,
    skip_to_after: EdgeIndex,
    // params from (skip_node, after_node)
    // parameters: &[(ast::RcLocal, ast::RValue)],
) -> bool {
    let (skip_node, after_node) = function.graph().edge_endpoints(skip_to_after).unwrap();
    let mut did_structure = false;
    let skip_to_after_args = function
        .graph()
        .edge_weight(skip_to_after)
        .unwrap()
        .arguments
        .clone();
    for edge in function
        .graph()
        .edges_directed(before_node, Direction::Outgoing)
        .filter(|e| e.target() == skip_node)
        .map(|e| e.id())
        .collect::<Vec<_>>()
    {
        let mut new_arguments = function
            .graph()
            .edge_weight(edge)
            .unwrap()
            .arguments
            .clone();
        new_arguments.extend(skip_to_after_args.iter().cloned());
        // TODO: eliminate duplicate arguments where possible

        // all arguments in edges to a block must have the same parameters
        // TODO: make arguments a map so order doesnt matter
        if !new_arguments
            .iter()
            .map(|(p, _)| p)
            .eq(skip_to_after_args.iter().map(|(p, _)| p))
        {
            continue;
        }

        let mut edge = function.graph_mut().remove_edge(edge).unwrap();
        edge.arguments = new_arguments.into_iter().collect();
        function.graph_mut().add_edge(before_node, after_node, edge);
        did_structure = true;
    }

    did_structure
}

fn try_remove_unnecessary_condition(function: &mut Function, node: NodeIndex) -> bool {
    let block = function.block(node).unwrap();
    if !block.is_empty()
        && block.last().unwrap().as_if().is_some()
        && let Some((then_edge, else_edge)) = function.conditional_edges(node)
        && then_edge.target() == else_edge.target()
        && then_edge.weight().arguments == else_edge.weight().arguments
    {
        let target = then_edge.target();
        // TODO: check if this works (+ restructuring/src/jump.rs)
        let cond = function
            .block_mut(node)
            .unwrap()
            .pop()
            .unwrap()
            .into_if()
            .unwrap()
            .condition;
        let new_stat = match cond {
            ast::RValue::Call(call) => Some(call.into()),
            ast::RValue::MethodCall(method_call) => Some(method_call.into()),
            // Keep the condition as `local _ = cond` unless it is provably total:
            // a relational/arithmetic/index/length condition still RAISES on a type
            // mismatch even with no side effect, and dropping it loses that error
            // (C11). `is_total_pure` is stricter than `!has_side_effects()`.
            cond if !ast::is_total_pure(&cond) => Some(
                ast::Assign {
                    node_origin: Default::default(),
                    left: vec![ast::RcLocal::default().into()],
                    right: vec![cond],
                    prefix: true,
                    parallel: false, compound: false,
                }
                .into(),
            ),
            _ => None,
        };
        function.block_mut(node).unwrap().extend(new_stat);
        let arguments = function
            .remove_edges(node)
            .into_iter()
            .next()
            .unwrap()
            .1
            .arguments;
        let mut new_edge = BlockEdge::new(BranchType::Unconditional);
        new_edge.arguments = arguments;
        function.set_edges(node, vec![(target, new_edge)]);
        true
    } else {
        false
    }
}

// TODO: same as in structurer
fn is_for_next(function: &Function, node: NodeIndex) -> bool {
    function
        .block(node)
        .unwrap()
        .first()
        .map(|s| {
            matches!(
                s,
                ast::Statement::GenericForNext(_) | ast::Statement::NumForNext(_)
            )
        })
        .unwrap_or(false)
}

fn is_for_body_edge(function: &Function, before: NodeIndex, body: NodeIndex) -> bool {
    function
        .block(before)
        .and_then(|block| block.first())
        .is_some_and(|statement| matches!(statement, ast::Statement::GenericForNext(_) | ast::Statement::NumForNext(_)))
        && function.edges(before).any(|edge| edge.target() == body && edge.weight().branch_type == BranchType::Then)
}

// TODO: REFACTOR: same as match_jump in restructure, maybe can use some common code?
// TODO: STYLE: rename to merge_blocks or something
/// Whether `node` joins a loop's own exit with an exit from inside its body
/// (a `break`): one predecessor is a loop header dominating another.
fn joins_loop_exits(function: &Function, dominators: &crate::dominators::Dominators, node: NodeIndex) -> bool {
    let dominated_by = |node: NodeIndex, by: NodeIndex| {
        dominators.dominators(node).is_some_and(|mut chain| chain.any(|dominator| dominator == by))
    };
    let predecessors = function.predecessor_blocks(node).collect_vec();
    predecessors.len() > 1
        && predecessors.iter().any(|&header| {
            function.predecessor_blocks(header).any(|latch| dominated_by(latch, header))
                && predecessors.iter().any(|&exit| exit != header && dominated_by(exit, header))
        })
}

pub fn structure_jumps(function: &mut Function, dominators: &crate::dominators::Dominators) -> bool {
    let mut did_structure = false;
    for node in function.graph().node_indices().collect_vec() {
        // we call function.remove_block, that might've resulted in node being removed
        if function.block(node).is_some()
            && let Some(jump) = function.unconditional_edge(node)
            && let jump_target = jump.target()
            && jump_target != node
            && !is_for_next(function, jump_target)
        {
            let jump_edge = jump.id();
            let block = function.block(node).unwrap();
            // TODO: block_is_no_op?
            // An empty join of a loop's exits passing values on (`a, c = c, a`
            // or `local n = 0` after `for ... if x then break end end`, folded
            // into the next phi) holds the copies once; skipped, both the
            // `break` and the loop's own exit would carry them, which no
            // structure can place.
            let shared_transfer = !function.graph().edge_weight(jump_edge).unwrap().arguments.is_empty()
                && joins_loop_exits(function, dominators, node);
            if block.is_empty() && !shared_transfer {
                let mut remove = true;
                for pred in function.predecessor_blocks(node).collect_vec() {
                    // An empty block immediately after FORGLOOP/FORNLOOP is the
                    // compiler's unconditional-break body.  Collapsing it
                    // rewires the Then arm to the follow block and erases the
                    // source-level `break` port before provenance-aware loop
                    // structuring sees it.  Keep this adapter intact; the
                    // region pass will consume it as a body-side break.
                    let did = if is_for_body_edge(function, pred, node) {
                        false
                    } else {
                        skip_over_node(function, pred, jump_edge)
                            | try_remove_unnecessary_condition(function, pred)
                    };
                    if did {
                        did_structure = true;
                    }
                    remove &= did;
                }
                if remove && function.entry() != &Some(node) {
                    function.remove_block(node);
                    continue;
                }
            }
            if function.predecessor_blocks(jump_target).count() == 1
                && dominators
                    .dominators(jump_target)
                    .map(|mut d| d.contains(&node))
                    .unwrap_or(false)
                // TODO: remove args or smthn idk
                && function.graph().edge_weight(jump_edge).unwrap().arguments.is_empty()
            {
                // assert!(function.graph().edge_weight(jump_edge).unwrap().arguments.is_empty());
                let edges = function.remove_edges(jump_target);
                let body = function.remove_block(jump_target).unwrap();
                if &Some(jump_target) == function.entry() {
                    function.set_entry(node);
                }
                function.block_mut(node).unwrap().extend(body.0);
                function.set_edges(node, edges);
                did_structure = true;
            }
        }
    }
    did_structure
}



