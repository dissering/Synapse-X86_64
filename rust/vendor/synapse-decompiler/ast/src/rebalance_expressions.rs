//! Recover statement-shaped construction from unreadable scalar expressions.
//!
//! Luau's SSA lowering turns repeated `text = text .. part` updates into one
//! deeply left-associated concat tree. Re-emitting that tree as a single return
//! obscures both intent and evaluation order. This pass splits only long concat
//! spines; other expression kinds remain owned by their original collapse pass.

use rustc_hash::FxHashSet;

use crate::{
    Assign, Binary, BinaryOperation, Block, If, LValue, Literal, LocalRw, RValue, RcLocal,
    Statement, Traverse, UnaryOperation,
};

const MIN_CONCAT_OPERATORS: usize = 4;
const MAX_ACTIVE_LOCALS: usize = 200;

pub fn rebalance_expressions(block: &mut Block) {
    let mut context = FunctionContext::new(block, 0);
    rebalance_block(block, &mut context);
}

struct FunctionContext {
    local_headroom: usize,
    reserved: FxHashSet<String>,
}

impl FunctionContext {
    /// Only a split `return` mints a local, and no rewrite creates one. The
    /// name snapshot precedes nested closure rewrites, so it is taken eagerly,
    /// but only for a function that owns such a `return`.
    fn new(block: &mut Block, parameter_count: usize) -> Self {
        let mut reserved = FxHashSet::default();
        let mut local_headroom = 0;
        if block.any_statement(&mut |statement| return_concat_parts_spine(statement)) {
            crate::rehoist_constants::collect_reserved_identifiers(block, &mut reserved);
            let declared = count_declared_locals(block);
            local_headroom = MAX_ACTIVE_LOCALS.saturating_sub(parameter_count + declared);
        }
        Self { local_headroom, reserved }
    }

    fn fresh_text_local(&mut self) -> Option<RcLocal> {
        if self.local_headroom == 0 {
            return None;
        }
        self.local_headroom -= 1;
        Some(crate::rehoist_constants::unique_local("text", &mut self.reserved))
    }
}

fn count_declared_locals(block: &Block) -> usize {
    block
        .0
        .iter()
        .map(|statement| {
            let direct = match statement {
                Statement::Assign(assign) if assign.prefix => assign
                    .left
                    .iter()
                    .filter(|left| matches!(left, LValue::Local(_)))
                    .count(),
                Statement::NumericFor(_) => 1,
                Statement::GenericFor(node) => node.res_locals.len(),
                _ => 0,
            };
            direct
                + match statement {
                    Statement::If(node) => {
                        count_declared_locals(&node.then_block.lock())
                            + count_declared_locals(&node.else_block.lock())
                    }
                    Statement::While(node) => count_declared_locals(&node.block.lock()),
                    Statement::Repeat(node) => count_declared_locals(&node.block.lock()),
                    Statement::NumericFor(node) => count_declared_locals(&node.block.lock()),
                    Statement::GenericFor(node) => count_declared_locals(&node.block.lock()),
                    _ => 0,
                }
        })
        .sum()
}

fn rebalance_block(block: &mut Block, context: &mut FunctionContext) {
    for statement in &mut block.0 {
        let mut functions = Vec::new();
        statement.post_traverse_rvalues(&mut |value| -> Option<()> {
            if let RValue::Closure(closure) = value {
                functions.push(closure.function.clone());
            }
            None
        });
        for function in functions {
            let mut function = function.lock();
            let parameter_count = function.parameters.len();
            let mut nested_context = FunctionContext::new(&mut function.body, parameter_count);
            rebalance_block(&mut function.body, &mut nested_context);
        }

        match statement {
            Statement::If(node) => {
                rebalance_block(&mut node.then_block.lock(), context);
                rebalance_block(&mut node.else_block.lock(), context);
            }
            Statement::While(node) => rebalance_block(&mut node.block.lock(), context),
            Statement::Repeat(node) => rebalance_block(&mut node.block.lock(), context),
            Statement::NumericFor(node) => rebalance_block(&mut node.block.lock(), context),
            Statement::GenericFor(node) => rebalance_block(&mut node.block.lock(), context),
            _ => {}
        }
    }

    let mut index = 0;
    while index < block.0.len() {
        if let Some((local, prefix, arms, fallback)) = conditional_assignment_parts(&block.0[index])
        {
            let replacement = conditional_assignment_statements(local, prefix, arms, fallback);
            let replacement_len = replacement.len();
            block.0.splice(index..=index, replacement);
            index += replacement_len;
            continue;
        }

        if let Some((local, parts)) = declaration_concat_parts(&block.0[index]) {
            let replacement = concat_statements(local, parts, true);
            let replacement_len = replacement.len();
            block.0.splice(index..=index, replacement);
            index += replacement_len;
            continue;
        }

        let Some(parts) = return_concat_parts(&block.0[index]) else {
            index += 1;
            continue;
        };
        let Some(local) = context.fresh_text_local() else {
            index += 1;
            continue;
        };
        let mut replacement = concat_statements(local.clone(), parts, true);
        replacement.push(crate::Return::new(vec![RValue::Local(local)]).into());
        let replacement_len = replacement.len();
        block.0.splice(index..=index, replacement);
        index += replacement_len;
    }
}

type ConditionalArms = Vec<(RValue, RValue)>;

fn conditional_assignment_parts(
    statement: &Statement,
) -> Option<(RcLocal, bool, ConditionalArms, RValue)> {
    let Statement::Assign(assign) = statement else {
        return None;
    };
    if assign.parallel || assign.left.len() != 1 || assign.right.len() != 1 {
        return None;
    }
    let LValue::Local(local) = &assign.left[0] else {
        return None;
    };
    // At least two selected arms plus a fallback: the root must be `or`.
    if !matches!(&assign.right[0], RValue::Binary(binary) if binary.operation == BinaryOperation::Or) {
        return None;
    }
    if crate::expression_budget::collapse_allowed(&assign.right[0]) {
        return None;
    }

    let mut terms = Vec::new();
    collect_or_terms(&assign.right[0], &mut terms);
    let fallback = terms.pop()?;
    // A single `condition and value or fallback` is still compact and familiar.
    // The readability cliff starts at a chained selection with at least two
    // conditions (the nested-if shape this recovery targets).
    if terms.len() < 2 {
        return None;
    }
    for &term in &terms {
        let RValue::Binary(binary) = term else {
            return None;
        };
        if binary.operation != BinaryOperation::And || !statically_truthy(&binary.right) {
            return None;
        }
    }
    if terms.len() < 3 && crate::expression_budget::expression_cost(fallback) < 10 {
        return None;
    }
    if assign.prefix && reads_rendered_name(&assign.right[0], local) {
        return None;
    }
    // Clone only after every refusal gate has passed. Keep the original
    // accepted-path copy order: fallback, then each condition/value pair.
    let fallback = clone_rebalance_part(fallback);
    let arms = terms.into_iter().map(|term| {
        let RValue::Binary(binary) = term else { unreachable!() };
        (clone_rebalance_part(&binary.left), clone_rebalance_part(&binary.right))
    }).collect();
    Some((local.clone(), assign.prefix, arms, fallback))
}

fn collect_or_terms<'a>(value: &'a RValue, terms: &mut Vec<&'a RValue>) {
    if let RValue::Binary(binary) = value
        && binary.operation == BinaryOperation::Or
    {
        collect_or_terms(&binary.left, terms);
        collect_or_terms(&binary.right, terms);
    } else {
        terms.push(value);
    }
}

fn statically_truthy(value: &RValue) -> bool {
    matches!(
        value,
        RValue::Literal(Literal::Boolean(true) | Literal::Number(_) | Literal::String(_))
            | RValue::Table(_)
            | RValue::Closure(_)
            | RValue::Unary(crate::Unary {
                operation: UnaryOperation::Length,
                ..
            })
    )
}

fn conditional_assignment_statements(
    local: RcLocal,
    prefix: bool,
    arms: ConditionalArms,
    fallback: RValue,
) -> Vec<Statement> {
    let assign = |value| Assign::new(vec![LValue::Local(local.clone())], vec![value]).into();
    let mut else_block = Block(vec![assign(fallback)]);
    for (condition, value) in arms.into_iter().rev() {
        else_block = Block(vec![If::new(
            condition,
            Block(vec![assign(value)]),
            else_block,
        )
        .into()]);
    }
    let branch = else_block.0.pop().unwrap();
    if prefix {
        let mut declaration = Assign::new(vec![LValue::Local(local)], vec![]);
        declaration.prefix = true;
        vec![declaration.into(), branch]
    } else {
        vec![branch]
    }
}

fn declaration_concat_parts(statement: &Statement) -> Option<(RcLocal, Vec<RValue>)> {
    let Statement::Assign(assign) = statement else {
        return None;
    };
    if !assign.prefix || assign.parallel || assign.left.len() != 1 || assign.right.len() != 1 {
        return None;
    }
    let LValue::Local(local) = &assign.left[0] else {
        return None;
    };
    if !long_concat_spine(&assign.right[0]) || reads_rendered_name(&assign.right[0], local) {
        return None;
    }
    long_concat_parts(&assign.right[0]).map(|parts| (local.clone(), parts))
}

fn reads_rendered_name(value: &RValue, destination: &RcLocal) -> bool {
    let Some(destination_name) = destination.0 .0.lock().0.clone() else {
        return false;
    };
    value.values_read().into_iter().any(|read| {
        read.0
             .0
            .lock()
            .0
            .as_ref()
            .is_some_and(|name| name == &destination_name)
    }) || contains_global_rendered_name(value, &destination_name)
}

fn contains_global_rendered_name(value: &RValue, name: &str) -> bool {
    match value {
        RValue::Global(global) => global.0 == name.as_bytes(),
        // Moving a closure initializer below `local name` changes lexical
        // resolution inside its body too: an AST `Global("name")` would render
        // as a capture of the newly introduced local. Traverse function bodies
        // explicitly because `Closure::Traverse` intentionally stops there.
        RValue::Closure(closure) => {
            block_contains_global_rendered_name(&closure.function.lock().body, name)
        }
        _ => value
            .rvalues()
            .into_iter()
            .any(|child| contains_global_rendered_name(child, name)),
    }
}

fn block_contains_global_rendered_name(block: &Block, name: &str) -> bool {
    block.0.iter().any(|statement| {
        matches!(statement, Statement::Assign(assign) if assign.left.iter().any(|left| {
            matches!(left, LValue::Global(global) if global.0 == name.as_bytes())
        })) || crate::deinline::stmt_rvalues(statement)
            .into_iter()
            .any(|value| contains_global_rendered_name(value, name))
            || match statement {
                Statement::If(node) => {
                    block_contains_global_rendered_name(&node.then_block.lock(), name)
                        || block_contains_global_rendered_name(&node.else_block.lock(), name)
                }
                Statement::While(node) => {
                    block_contains_global_rendered_name(&node.block.lock(), name)
                }
                Statement::Repeat(node) => {
                    block_contains_global_rendered_name(&node.block.lock(), name)
                }
                Statement::NumericFor(node) => {
                    block_contains_global_rendered_name(&node.block.lock(), name)
                }
                Statement::GenericFor(node) => {
                    block_contains_global_rendered_name(&node.block.lock(), name)
                }
                _ => false,
            }
    })
}

fn return_concat_parts(statement: &Statement) -> Option<Vec<RValue>> {
    let Statement::Return(return_) = statement else {
        return None;
    };
    let [value] = return_.values.as_slice() else {
        return None;
    };
    long_concat_parts(value)
}

fn return_concat_parts_spine(statement: &Statement) -> bool {
    matches!(statement, Statement::Return(return_)
        if matches!(return_.values.as_slice(), [value] if long_concat_spine(value)))
}

/// The collector yields one part plus one per left-spine concat. Most
/// callers have an unrelated or short RHS: prove eligibility without
/// cloning any of their subtrees, stopping after four operators.
fn long_concat_spine(value: &RValue) -> bool {
    let mut spine = value;
    for _ in 0..MIN_CONCAT_OPERATORS {
        let RValue::Binary(binary) = spine else { return false; };
        if binary.operation != BinaryOperation::Concat { return false; }
        spine = &binary.left;
    }
    true
}

fn long_concat_parts(value: &RValue) -> Option<Vec<RValue>> {
    if !long_concat_spine(value) {
        return None;
    }
    let mut parts = Vec::new();
    collect_left_concat_parts(value, &mut parts);
    (parts.len() > MIN_CONCAT_OPERATORS).then_some(parts)
}

#[cfg(test)]
thread_local! { static PART_CLONES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) }; }

#[inline]
fn clone_rebalance_part(value: &RValue) -> RValue {
    #[cfg(test)]
    PART_CLONES.with(|count| count.set(count.get() + 1));
    value.clone()
}

fn collect_left_concat_parts(value: &RValue, parts: &mut Vec<RValue>) {
    if let RValue::Binary(binary) = value
        && binary.operation == BinaryOperation::Concat
    {
        collect_left_concat_parts(&binary.left, parts);
        parts.push(clone_rebalance_part(&binary.right));
    } else {
        parts.push(clone_rebalance_part(value));
    }
}

fn concat_statements(local: RcLocal, mut parts: Vec<RValue>, prefix: bool) -> Vec<Statement> {
    debug_assert!(parts.len() > MIN_CONCAT_OPERATORS);
    let first = parts.remove(0);
    let mut declaration = Assign::new(vec![LValue::Local(local.clone())], vec![first]);
    declaration.prefix = prefix;

    let mut statements = Vec::with_capacity(parts.len() + 1);
    statements.push(declaration.into());
    statements.extend(parts.into_iter().map(|part| {
        Assign::new(
            vec![LValue::Local(local.clone())],
            vec![Binary::new(RValue::Local(local.clone()), part, BinaryOperation::Concat).into()],
        )
        .into()
    }));
    statements
}

