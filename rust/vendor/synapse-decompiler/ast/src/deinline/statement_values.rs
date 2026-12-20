//! Allocation-free counterparts of the de-inliner's shallow statement lists.
//! Assignment RHS comes before indexed LHS operands. Internal loop markers,
//! nested blocks and closure bodies deliberately remain outside this selector.
use crate::{LValue, RValue, Statement, Traverse};

pub(crate) fn visit_stmt_rvalues<'a>(
    statement: &'a Statement,
    visit: &mut dyn FnMut(&'a RValue) -> bool,
) -> bool {
    match statement {
        Statement::Assign(assign) => {
            assign.right.iter().all(&mut *visit)
                && assign.left.iter().all(|left| match left {
                    LValue::Index(index) => visit(&index.left) && visit(&index.right),
                    _ => true,
                })
        }
        Statement::Call(_)
        | Statement::MethodCall(_)
        | Statement::Return(_)
        | Statement::If(_)
        | Statement::While(_)
        | Statement::Repeat(_)
        | Statement::NumericFor(_)
        | Statement::GenericFor(_)
        | Statement::SetList(_) => statement.visit_rvalues(visit),
        _ => true,
    }
}

pub(crate) fn visit_stmt_rvalues_mut<'a>(
    statement: &'a mut Statement,
    visit: &mut dyn FnMut(&'a mut RValue) -> bool,
) -> bool {
    match statement {
        Statement::Assign(assign) => {
            assign.right.iter_mut().all(&mut *visit)
                && assign.left.iter_mut().all(|left| match left {
                    LValue::Index(index) => visit(&mut index.left) && visit(&mut index.right),
                    _ => true,
                })
        }
        Statement::Call(_)
        | Statement::MethodCall(_)
        | Statement::Return(_)
        | Statement::If(_)
        | Statement::While(_)
        | Statement::Repeat(_)
        | Statement::NumericFor(_)
        | Statement::GenericFor(_)
        | Statement::SetList(_) => statement.visit_rvalues_mut(visit),
        _ => true,
    }
}

