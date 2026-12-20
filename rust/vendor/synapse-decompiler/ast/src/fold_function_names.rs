//! The late half of the SSA inliner's function-name fold. A function whose
//! binder only feeds the store of its own name (`local function F ... end;
//! ...; M.F = F`) prints as `function M.F`. The SSA inliner proves that move
//! and marks the closure ([`crate::Function::named_store_fold`]) but leaves
//! both statements, since Luau `-O2` may have inlined every call of `F`: the
//! statement de-inliner rebuilds those calls from the binder first. This pass
//! makes the move for each marked binder that gained no other read, so a
//! helper without a rebuilt call prints exactly as the SSA fold printed it.
//!
//! The move is the SSA inliner's own, proven there. It is checked once more
//! on the final block: the store must still be the binder's only read, in the
//! same block after it, and no statement in between may write a local the
//! closure captures by value, whose value it would otherwise take at the
//! store (`local x = 1; local function F() return x end; x = 2; M.F = F`).
//! A capture by reference reads the cell when the function runs, which it
//! cannot before the store.

use rustc_hash::FxHashMap;

use crate::{
    deinline::collect_written,
    Block, LValue, LocalRw, RValue, RcLocal, Statement, Traverse, Upvalue,
};

pub fn fold_function_names(body: &mut Block) {
    // Each marked binder, with the reads of it the module has.
    let mut reads: FxHashMap<RcLocal, usize> = FxHashMap::default();
    collect_binders(&body.0, &mut reads);
    if reads.is_empty() {
        return;
    }
    count_reads(&body.0, &mut reads);
    if crate::telemetry::enabled() {
        crate::telemetry::count("named_store_binders", reads.len() as u64);
        crate::telemetry::count("named_store_binders_called", reads.values().filter(|&&n| n > 1).count() as u64);
    }
    fold_block(&mut body.0, &reads);
}

/// `local F = function ... end` of a closure the SSA inliner marked.
fn marked_binder(statement: &Statement) -> Option<&RcLocal> {
    let Statement::Assign(assign) = statement else { return None };
    match (assign.left.as_slice(), assign.right.as_slice()) {
        ([LValue::Local(binder)], [RValue::Closure(closure)])
            if assign.prefix && !assign.parallel && closure.function.lock().named_store_fold =>
        {
            Some(binder)
        }
        _ => None,
    }
}

/// Calls `visit` on every block nested in `statement`, closure bodies aside.
fn each_nested_block(statement: &Statement, visit: &mut impl FnMut(&[Statement])) {
    match statement {
        Statement::If(branch) => {
            visit(&branch.then_block.lock().0);
            visit(&branch.else_block.lock().0);
        }
        Statement::While(node) => visit(&node.block.lock().0),
        Statement::Repeat(node) => visit(&node.block.lock().0),
        Statement::NumericFor(node) => visit(&node.block.lock().0),
        Statement::GenericFor(node) => visit(&node.block.lock().0),
        _ => {}
    }
}

/// Calls `visit` on the body of every closure `statement` creates, at any
/// depth of its values.
fn each_closure_body(statement: &Statement, visit: &mut impl FnMut(&[Statement])) {
    statement.traverse_rvalues_ref(&mut |value| {
        if let RValue::Closure(closure) = value {
            visit(&closure.function.0.lock().body.0);
        }
    });
}

fn collect_binders(stmts: &[Statement], reads: &mut FxHashMap<RcLocal, usize>) {
    for statement in stmts {
        if let Some(binder) = marked_binder(statement) {
            reads.insert(binder.clone(), 0);
        }
        each_nested_block(statement, &mut |block| collect_binders(block, reads));
        each_closure_body(statement, &mut |block| collect_binders(block, reads));
    }
}

/// Every read of a binder in `stmts`, nested blocks and closure bodies
/// included. A capture counts too, and again for each read in the body
/// capturing it: any capture is a read besides the store.
fn count_reads(stmts: &[Statement], reads: &mut FxHashMap<RcLocal, usize>) {
    for statement in stmts {
        statement.visit_local_reads(&mut |local| {
            if let Some(count) = reads.get_mut(local) {
                *count += 1;
            }
            true
        });
        each_nested_block(statement, &mut |block| count_reads(block, reads));
        each_closure_body(statement, &mut |block| count_reads(block, reads));
    }
}

fn fold_block(stmts: &mut Vec<Statement>, reads: &FxHashMap<RcLocal, usize>) {
    for statement in stmts.iter_mut() {
        match statement {
            Statement::If(branch) => {
                fold_block(&mut branch.then_block.lock().0, reads);
                fold_block(&mut branch.else_block.lock().0, reads);
            }
            Statement::While(node) => fold_block(&mut node.block.lock().0, reads),
            Statement::Repeat(node) => fold_block(&mut node.block.lock().0, reads),
            Statement::NumericFor(node) => fold_block(&mut node.block.lock().0, reads),
            Statement::GenericFor(node) => fold_block(&mut node.block.lock().0, reads),
            _ => {}
        }
        statement.traverse_rvalues(&mut |value| {
            if let RValue::Closure(closure) = value {
                fold_block(&mut closure.function.0.lock().body.0, reads);
            }
        });
    }
    // The moves of this block, last first so earlier indices stay valid.
    let mut moves: Vec<(usize, usize)> = Vec::new();
    for (at, statement) in stmts.iter().enumerate() {
        let Some(binder) = marked_binder(statement) else { continue };
        if reads.get(binder) != Some(&1) {
            continue;
        }
        let Some(store) = (at + 1..stmts.len()).find(|&k| {
            let mut found = false;
            stmts[k].visit_local_reads(&mut |local| {
                found |= local == binder;
                !found
            });
            found
        }) else {
            continue;
        };
        if !crate::assignment_preserves_function_name(&stmts[store], binder) && !named_field_of(&stmts[store], binder) {
            continue;
        }
        let Statement::Assign(declaration) = statement else { unreachable!() };
        let RValue::Closure(closure) = &declaration.right[0] else { unreachable!() };
        let mut written = rustc_hash::FxHashSet::default();
        collect_written(&stmts[at + 1..=store], &mut written);
        let copied_written = closure.upvalues.iter().any(|upvalue| matches!(upvalue, Upvalue::Copy(local) if written.contains(local)));
        if !copied_written {
            moves.push((at, store));
        }
    }
    // Each closure goes into its store first; the declarations go after,
    // last first, so no index moves before it is used.
    for &(at, store) in &moves {
        let Statement::Assign(declaration) = std::mem::replace(&mut stmts[at], crate::Empty {}.into()) else { unreachable!() };
        let LValue::Local(binder) = &declaration.left[0] else { unreachable!() };
        let mut closure = declaration.right.into_iter().next();
        match &mut stmts[store] {
            Statement::Assign(assign) if assign.right.len() == 1 && assign.right[0].as_local() == Some(binder) => {
                assign.right[0] = closure.take().unwrap();
            }
            target => target.traverse_rvalues(&mut |value| {
                if let RValue::Table(table) = value {
                    for (_, field) in &mut table.0 {
                        if field.as_local() == Some(binder) && let Some(closure) = closure.take() {
                            *field = closure;
                        }
                    }
                }
            }),
        }
        debug_assert!(closure.is_none());
    }
    for &(at, _) in moves.iter().rev() {
        stmts.remove(at);
    }
}

/// Whether `statement` builds a table holding `binder` in the field of the
/// function's own name (`{ F = F }`): the SSA inliner's store `t.F = F`,
/// which its table pass then wrote into the constructor of `t`.
fn named_field_of(statement: &Statement, binder: &RcLocal) -> bool {
    let name = {
        let local = binder.0.lock();
        if local.2.is_empty() || local.2.iter().any(|b| !matches!(b.origin, crate::BindingOrigin::Function { .. })) {
            return false;
        }
        let Some(name) = local.source_name() else { return false };
        name.to_owned()
    };
    let mut found = false;
    statement.traverse_rvalues_ref(&mut |value| {
        if let RValue::Table(table) = value {
            found |= table.0.iter().any(|(key, field)| {
                field.as_local() == Some(binder)
                    && matches!(key, Some(RValue::Literal(crate::Literal::String(key))) if key == name.as_bytes())
            });
        }
    });
    found
}

