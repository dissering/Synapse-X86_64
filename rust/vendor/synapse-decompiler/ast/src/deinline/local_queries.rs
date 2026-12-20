//! Presence queries used by matching. Counting every occurrence or collecting
//! all locals allocates even when the first operand answers the question.
//! These borrow the tree and stop at that operand. Closure bodies participate,
//! just as in `count_local_reads` and `collect_written`, including closures in
//! assignment addresses. In particular, SETLIST counts as a write here.

use crate::{LValue, LocalRw, RValue, RcLocal, Statement, Traverse};

pub(super) fn reads(statements: &[Statement], local: &RcLocal) -> bool {
    statements.iter().any(|statement| {
        statement.any_local_read(&mut |read| read == local)
            || child_blocks(statement, local, reads)
            || !super::visit_stmt_rvalues(statement, &mut |value| !closures(value, local, reads))
    })
}

pub(super) fn value_reads(value: &RValue, local: &RcLocal) -> bool {
    value.any_local_read(&mut |read| read == local) || closures(value, local, reads)
}

pub(super) fn writes(statements: &[Statement], local: &RcLocal) -> bool {
    statements.iter().any(|statement| {
        let own = match statement {
            Statement::Assign(assign) => assign.left.iter().any(|left| matches!(left, LValue::Local(written) if written == local)),
            Statement::NumericFor(node) => &node.counter == local,
            Statement::GenericFor(node) => node.res_locals.contains(local),
            Statement::SetList(node) => &node.object_local == local,
            _ => false,
        };
        own || child_blocks(statement, local, writes)
            || !super::visit_stmt_rvalues(statement, &mut |value| !closures(value, local, writes))
    })
}

fn child_blocks(statement: &Statement, local: &RcLocal, query: fn(&[Statement], &RcLocal) -> bool) -> bool {
    match statement {
        Statement::If(node) => query(&node.then_block.lock().0, local) || query(&node.else_block.lock().0, local),
        Statement::While(node) => query(&node.block.lock().0, local),
        Statement::Repeat(node) => query(&node.block.lock().0, local),
        Statement::NumericFor(node) => query(&node.block.lock().0, local),
        Statement::GenericFor(node) => query(&node.block.lock().0, local),
        _ => false,
    }
}

fn closures(value: &RValue, local: &RcLocal, query: fn(&[Statement], &RcLocal) -> bool) -> bool {
    match value {
        RValue::Closure(closure) => query(&closure.function.lock().body.0, local),
        _ => !value.visit_rvalues(&mut |child| !closures(child, local, query)),
    }
}

