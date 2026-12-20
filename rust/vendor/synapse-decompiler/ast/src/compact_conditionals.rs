//! `--style compact`: write a scalar select as a Luau if-expression.
//!
//! ```lua
//! local mode                          local mode = if flag then "a" else "b"
//! if flag then mode = "a" else    =>
//!     mode = "b" end
//! ```
//!
//! Every arm of the `if` chain must be exactly one assignment of one value to
//! the same local. A select with a value-exact boolean idiom is written as that
//! idiom (`c and t`, `not c or t`) instead. The expression evaluates the conditions in the same order
//! and then exactly one arm, which the assignment truncates to one value just
//! like each arm's own assignment did, so `false`/`nil` and every effect keep
//! their order. A chain without a final `else` only folds into the local's
//! declaration, where the missing arm is the declared `nil`.
//!
//! Arms stay statements when a value is a function or table literal, or when
//! the expression would not fit on one readable line.

use crate::{Block, LValue, Literal, LocalRw, RValue, RcLocal, Statement, Traverse};
use crate::deinline_safety::CaptureSafety;

/// Longest one-line if-expression (condition and arms) this style writes.
const MAX_WIDTH: usize = 90;
/// Longest `if ... elseif ...` chain folded into one expression.
const MAX_ARMS: usize = 4;

pub fn compact_conditionals(block: &mut Block) {
    rewrite(block, true, 0, None);
}

/// Default presentation: two atomic arms in a value position, at most 72
/// columns including the assignment/return and four columns per indent.
pub fn readable_conditionals(block: &mut Block) {
    let safety = CaptureSafety::captures(block);
    rewrite(block, false, 0, Some(&safety));
}

fn rewrite(block: &mut Block, compact: bool, depth: usize, safety: Option<&CaptureSafety>) {
    for statement in &mut block.0 {
        compact_nested(statement, compact, depth, safety);
    }
    compact_block(block, compact, depth, safety);
}

fn compact_nested(statement: &Statement, compact: bool, depth: usize, safety: Option<&CaptureSafety>) {
    // shortcut: charge possible multiline groups even when they stay flat;
    // use the formatter's exact layout if these conservative skips matter.
    let value_depth = depth + usize::from(!compact && match statement {
        Statement::Call(call) => call.arguments.len() > 1,
        Statement::MethodCall(call) => call.arguments.len() > 1,
        Statement::Return(ret) => ret.values.len() > 1,
        _ => false,
    });
    statement.visit_rvalues(&mut |value| { compact_nested_value(value, compact, value_depth, safety); true });
    statement.visit_lvalues(&mut |left| left.visit_rvalues(&mut |value| {
        compact_nested_value(value, compact, value_depth, safety); true
    }));
    // Shared blocks can print at different depths, just like shared function bodies.
    let rewrite_child = |child: &triomphe::Arc<parking_lot::Mutex<Block>>| {
        if compact || triomphe::Arc::strong_count(child) == 1 {
            rewrite(&mut child.lock(), compact, depth + 1, safety);
        }
    };
    match statement {
        Statement::If(r#if) => {
            rewrite_child(&r#if.then_block);
            rewrite_child(&r#if.else_block);
        }
        Statement::While(r#while) => rewrite_child(&r#while.block),
        Statement::Repeat(repeat) => rewrite_child(&repeat.block),
        Statement::NumericFor(numeric_for) => rewrite_child(&numeric_for.block),
        Statement::GenericFor(generic_for) => rewrite_child(&generic_for.block),
        _ => {}
    }
}

fn compact_nested_value(value: &RValue, compact: bool, depth: usize, safety: Option<&CaptureSafety>) {
    if let RValue::Closure(closure) = value {
        // shortcut: shared bodies keep statements; use a maximum-depth census if more compaction is needed.
        if !compact && triomphe::Arc::strong_count(&closure.function.0) > 1 { return; }
        rewrite(&mut closure.function.lock().body, compact, depth + 1, safety);
        return;
    }
    let child_depth = depth + usize::from(!compact && match value {
        // Tables increase the formatter's indentation even when their fields stay flat.
        RValue::Table(_) => true,
        RValue::Call(call) | RValue::Select(crate::Select::Call(call)) => call.arguments.len() > 1,
        RValue::MethodCall(call) | RValue::Select(crate::Select::MethodCall(call)) => call.arguments.len() > 1,
        RValue::Binary(binary) => matches!(binary.operation, crate::BinaryOperation::And | crate::BinaryOperation::Or),
        _ => false,
    });
    value.visit_rvalues(&mut |child| { compact_nested_value(child, compact, child_depth, safety); true });
}

fn compact_block(block: &mut Block, compact: bool, depth: usize, safety: Option<&CaptureSafety>) {
    let mut index = 0;
    while index < block.0.len() {
        let Statement::If(_) = &block.0[index] else {
            index += 1;
            continue;
        };
        if !compact && let Some((value, consumes_next)) = returned_select(&block.0[index], block.0.get(index + 1)) {
            let replacement: Statement = crate::Return::new(vec![value]).into();
            if readable_width(&replacement, depth) {
                block.0[index] = replacement;
                if consumes_next { block.0.remove(index + 1); }
                index += 1;
                continue;
            }
        }
        // `local x` directly before the chain: the missing arm is its `nil`.
        let declared = index
            .checked_sub(1)
            .and_then(|previous| bare_declaration(&block.0[previous]));
        // After freshness repair, removing a captured local's writes could make its closure shared.
        if declared.as_ref().is_some_and(|target| safety.is_some_and(|safety| !safety.uncaptured(target))) {
            index += 1;
            continue;
        }
        let target = declared.clone().or_else(|| first_assigned_local(&block.0[index]));
        let Some(target) = target else {
            index += 1;
            continue;
        };
        let Some(value) = select_value(&block.0[index], &target, declared.is_some(), 0, compact) else {
            index += 1;
            continue;
        };
        let mut assign = crate::Assign::new(vec![LValue::Local(target)], vec![value]);
        assign.prefix = declared.is_some();
        if if compact { !fits_one_line(&assign.right[0]) }
            else { !readable_width(&assign.clone().into(), depth) }
        {
            index += 1;
            continue;
        }
        if declared.is_some() {
            let declaration = block.0[index - 1].as_assign_mut().unwrap();
            declaration.right = assign.right;
            block.0.remove(index);
        } else {
            block.0[index] = assign.into();
            index += 1;
        }
    }
}

/// `local x` or `local x = nil`, one target.
fn bare_declaration(statement: &Statement) -> Option<RcLocal> {
    let Statement::Assign(assign) = statement else { return None };
    if !assign.prefix || assign.parallel || assign.left.len() != 1 {
        return None;
    }
    if !(assign.right.is_empty() || matches!(assign.right.as_slice(), [RValue::Literal(Literal::Nil)])) {
        return None;
    }
    assign.left[0].as_local().cloned()
}

fn first_assigned_local(statement: &Statement) -> Option<RcLocal> {
    let Statement::If(r#if) = statement else { return None };
    let then_block = r#if.then_block.lock();
    let [Statement::Assign(assign)] = then_block.0.as_slice() else { return None };
    assign.left.first().and_then(LValue::as_local).cloned()
}

/// The if-expression equivalent to this `if` chain assigning `target`, or
/// `None` when any arm is not exactly `target = value`.
fn select_value(statement: &Statement, target: &RcLocal, else_is_nil: bool, depth: usize, compact: bool) -> Option<RValue> {
    let Statement::If(r#if) = statement else { return None };
    if depth >= if compact { MAX_ARMS } else { 1 }
        || else_is_nil && r#if.condition.values_read().contains(&target)
    {
        return None;
    }
    // `else_is_nil`: the chain folds into the target's declaration.
    let then_value = arm_value(&r#if.then_block.lock(), target, else_is_nil, compact)?;
    let else_block = r#if.else_block.lock();
    let else_value = match else_block.0.as_slice() {
        [] if else_is_nil && compact => RValue::Literal(Literal::Nil),
        [] => return None,
        [nested @ Statement::If(_)] => select_value(nested, target, else_is_nil, depth + 1, compact)?,
        _ => arm_value(&else_block, target, else_is_nil, compact)?,
    };
    Some(crate::conditional_expressions::select_expression(r#if.condition.clone(), then_value, else_value))
}

/// The value of an arm that is exactly `target = value`. Folded into the
/// declaration `local target = ...`, a value reading `target` would read an
/// outer binding instead (`Assign::reads_own_target`).
fn arm_value(block: &Block, target: &RcLocal, into_declaration: bool, compact: bool) -> Option<RValue> {
    let [Statement::Assign(assign)] = block.0.as_slice() else { return None };
    if assign.prefix || assign.parallel || assign.left.len() != 1 || assign.right.len() != 1 {
        return None;
    }
    if assign.left[0].as_local() != Some(target) || into_declaration && assign.reads_own_target() {
        return None;
    }
    let value = &assign.right[0];
    (if compact { !contains_multiline_literal(value) } else { atomic(value) }).then(|| value.clone())
}

fn atomic(value: &RValue) -> bool {
    match value {
        RValue::Literal(_) | RValue::Local(_) | RValue::Global(_) => true,
        RValue::Index(index) => atomic(&index.left) && matches!(*index.right, RValue::Literal(_)),
        _ => false,
    }
}

fn returned_select(statement: &Statement, following: Option<&Statement>) -> Option<(RValue, bool)> {
    let Statement::If(branch) = statement else { return None; };
    let arm = |block: &Block| {
        let [Statement::Return(ret)] = block.0.as_slice() else { return None; };
        let [value] = ret.values.as_slice() else { return None; };
        atomic(value).then(|| value.clone())
    };
    let yes = arm(&branch.then_block.lock())?;
    let otherwise = branch.else_block.lock();
    let (no, consumes_next) = if otherwise.0.is_empty() {
        let Statement::Return(ret) = following? else { return None; };
        let [value] = ret.values.as_slice() else { return None; };
        if !atomic(value) { return None; }
        (value.clone(), true)
    } else { (arm(&otherwise)?, false) };
    Some((crate::conditional_expressions::select_expression(branch.condition.clone(), yes, no), consumes_next))
}

fn readable_width(statement: &Statement, depth: usize) -> bool {
    // A block preview also emits the mandatory inferred-call site comment.
    let text = Block(vec![statement.clone()]).to_string();
    !text.contains('\n') && text.chars().count() + depth * 4 <= 72
}

fn contains_multiline_literal(value: &RValue) -> bool {
    match value {
        RValue::Closure(_) => true,
        RValue::Table(table) if !table.0.is_empty() => true,
        _ => !value.visit_rvalues(&mut |child| !contains_multiline_literal(child)),
    }
}

fn fits_one_line(value: &RValue) -> bool {
    let text = value.to_string();
    text.len() <= MAX_WIDTH && !text.contains('\n')
}

