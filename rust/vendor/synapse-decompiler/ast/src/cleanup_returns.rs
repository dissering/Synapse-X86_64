//! Remove redundant trailing void `return` statements from function bodies.
//!
//! The Luau lifter materialises the implicit return at the end of every function
//! as an explicit value-less `return`. Source code almost never writes that — a
//! function simply falls off its end — so the machine-shaped tail reads worse
//! than the original:
//!
//! ```luau
//! local function onDone()
//!     setState(false)
//!     return        -- <- redundant; the function returns nothing either way
//! end
//! ```
//!
//! This pass strips that trailing value-less return from every closure/function
//! body so the output matches idiomatic source.
//!
//! Scope: only the *function/chunk tail* — the last statement of a body. Returns
//! inside nested branches / loop tails are deliberately left untouched: a `return` there is a real
//!     early exit (it skips the rest of the enclosing function), not a
//!     fall-through no-op, so removing it would change control flow.
//!
//! Dropping a value-less tail return is always semantics-preserving: in Luau a
//! function ending in `return` (no values) returns exactly the same zero values
//! as one that simply runs off its end.

use crate::{Block, RValue, Statement, Traverse};

/// Entry point. Falling off the end of a chunk and `return` with zero values are
/// equivalent, so the root tail is cleaned just like every nested function tail.
pub fn cleanup_redundant_returns(block: &mut Block) {
    clean_same_function_block(block);
    strip_trailing_void_return(block);
}

/// Recurse through control-flow blocks belonging to one function without
/// mistaking a branch tail for the function tail.
fn clean_same_function_block(block: &mut Block) {
    truncate_after_unconditional_transfer(block);
    for statement in &mut block.0 {
        clean_nested_in_statement(statement);
    }
}

/// Luau's grammar requires `return` to be the last statement in its block, and
/// anything after an unconditional return/break/continue is unreachable anyway.
/// Preserve legacy low-level blocks containing labels: an external goto may
/// enter their suffix, so ordinary fallthrough reasoning is insufficient there.
fn truncate_after_unconditional_transfer(block: &mut Block) {
    let Some(terminal) = block.0.iter().position(|statement| {
        matches!(
            statement,
            Statement::Return(_) | Statement::Break(_) | Statement::Continue(_)
        )
    }) else {
        return;
    };
    if block.0[terminal + 1..]
        .iter()
        .any(|statement| matches!(statement, Statement::Label(_)))
    {
        return;
    }
    block.0.truncate(terminal + 1);
}

fn clean_nested_in_statement(statement: &mut Statement) {
    // 1. Closures defined directly in this statement's rvalues (assign RHS, call
    //    arguments, table values, ...) are full function bodies of their own:
    //    strip their tail and recurse. `post_traverse_rvalues` stops at the
    //    closure boundary, so nested-in-nested closures are handled by the
    //    recursive `cleanup_redundant_returns` call inside `clean_function_body`.
    let mut functions = Vec::new();
    crate::deinline::visit_stmt_rvalues_mut(statement, &mut |rvalue| {
        rvalue.post_traverse_rvalues(&mut |nested| -> Option<()> {
            if let RValue::Closure(closure) = nested {
                functions.push(closure.function.clone());
            }
            None
        });
        if let RValue::Closure(closure) = rvalue {
            functions.push(closure.function.clone());
        }
        true
    });
    for function in functions {
        clean_function_body(&mut function.lock().body);
    }

    // 2. Nested control-flow blocks belong to the SAME function, so their tails
    //    are NOT function tails — recurse to reach deeper closures, but never
    //    strip a return there (phase 1: function-tail only).
    match statement {
        Statement::If(r#if) => {
            clean_same_function_block(&mut r#if.then_block.lock());
            clean_same_function_block(&mut r#if.else_block.lock());
        }
        Statement::While(r#while) => clean_same_function_block(&mut r#while.block.lock()),
        Statement::Repeat(repeat) => clean_same_function_block(&mut repeat.block.lock()),
        Statement::NumericFor(numeric_for) => {
            clean_same_function_block(&mut numeric_for.block.lock())
        }
        Statement::GenericFor(generic_for) => {
            clean_same_function_block(&mut generic_for.block.lock())
        }
        _ => {}
    }
}

/// Clean one function/closure body: strip its trailing value-less return, then
/// recurse to clean every closure nested within it.
fn clean_function_body(body: &mut Block) {
    clean_same_function_block(body);
    strip_trailing_void_return(body);
}

fn strip_trailing_void_return(body: &mut Block) {
    strip_tail(body, true);
}

/// Drop a value-less return that ends a block in tail position: the function
/// body, and every arm of an `if` that is itself in tail position, where the
/// return skips nothing either. A then-arm keeps its only statement so no
/// empty arm is left behind (`if c then return end` is a real guard shape).
fn strip_tail(block: &mut Block, may_empty: bool) {
    // Skip trailing `Empty` placeholders (they render to nothing) to find the
    // real last statement.
    let Some(pos) = block.0.iter().rposition(|s| !matches!(s, Statement::Empty(_))) else {
        return;
    };
    let real = block.0.iter().filter(|s| !matches!(s, Statement::Empty(_))).count();
    if matches!(&block.0[pos], Statement::Return(r) if r.values.is_empty()) {
        if !may_empty && real == 1 {
            return;
        }
        block.0.remove(pos);
    }
    merge_tail_guards(block);
    if let Some(pos) = block.0.iter().rposition(|s| !matches!(s, Statement::Empty(_)))
        && let Statement::If(r#if) = &block.0[pos]
    {
        strip_if_arms(r#if);
    }
}

/// In tail position, `if c then A return end` followed only by an `if` is
/// that `if` as the guard's `elseif`: the return merely skipped it
/// (`if c then A elseif d then B end`). A value return stays a guard, and so
/// does a guard with no other statement.
fn merge_tail_guards(block: &mut Block) {
    loop {
        let real: Vec<usize> = (0..block.0.len())
            .filter(|&i| !matches!(block.0[i], Statement::Empty(_)))
            .collect();
        let [.., guard_at, tail_at] = real[..] else { return };
        if !matches!(block.0[tail_at], Statement::If(_)) {
            return;
        }
        let Statement::If(guard) = &block.0[guard_at] else { return };
        if !guard.else_block.lock().0.is_empty() {
            return;
        }
        let then = guard.then_block.lock().0.clone();
        let mut body = then.iter().filter(|s| !matches!(s, Statement::Empty(_)));
        let (Some(_), Some(Statement::Return(r))) = (body.next(), body.last()) else { return };
        if !r.values.is_empty() {
            return;
        }
        let condition = guard.condition.clone();
        let tail = block.0.remove(tail_at);
        block.0[guard_at] = crate::If::new(condition, Block(then), Block(vec![tail])).into();
    }
}

fn strip_if_arms(r#if: &crate::If) {
    strip_tail(&mut r#if.then_block.lock(), false);
    strip_tail(&mut r#if.else_block.lock(), true);
}

