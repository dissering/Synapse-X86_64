//! A callee read into a local before the arguments run, because they may
//! run code: `local new = Vector2.new; ...; return new(f(x), g(y))`. Luau
//! resolves a global path the script never assigns once, when it loads
//! (`deinline_safety::CaptureSafety::constant_import`), so the call may name
//! it in place: `Vector2.new(f(x), g(y))`. Other builtin imports fold only at
//! an adjacent call whose evaluation-order proof preserves their lookup.
use crate::{Block, LValue, RValue, RcLocal, Select, Statement, Traverse};

pub fn fold_import_callees(body: &mut Block) {
    let census = crate::deinline_safety::CaptureSafety::new(body);
    if census.dynamic_environment() {
        return;
    }
    block(&mut body.0, &census, true, false);
}

/// Normalize only imports newly admitted by the caller's exact-number spelling
/// proof before helper patterns and candidate window lengths are cached.
pub(crate) fn fold_literal_number_import_callees(body: &mut Block,
    census: &crate::deinline_safety::CaptureSafety) -> bool {
    if !census.literal_numbers() || !census.unique_function_bodies() || census.dynamic_environment() {
        return false;
    }
    block(&mut body.0, census, true, true)
}

/// A specialized matching pattern owns its statement blocks, but closure
/// literals still share their Function bodies with the real tree. Keep those
/// untouched, and use the full module census for its remaining captured reads.
pub(crate) fn fold_specialized_import_callees(stmts: &mut Vec<Statement>, census: &crate::deinline_safety::CaptureSafety) -> bool {
    if census.dynamic_environment() { return false; }
    block(stmts, census, false, false)
}

fn block(stmts: &mut Vec<Statement>, census: &crate::deinline_safety::CaptureSafety,
    descend_functions: bool, literal_only: bool) -> bool {
    let mut changed = false;
    for statement in stmts.iter_mut() {
        nested_blocks(statement, &mut |nested| { changed |= block(nested, census, descend_functions, literal_only); });
        if descend_functions {
            statement.traverse_rvalues(&mut |value| {
                if let RValue::Closure(closure) = value {
                    changed |= block(&mut closure.function.0.lock().body.0, census, true, literal_only);
                }
            });
        }
    }
    let mut i = 0;
    while i < stmts.len() {
        if let Some((alias, path)) = import_alias(&stmts[i])
            && (!literal_only || !alias.preserve_binding())
            && crate::deinline::count_local_reads(&stmts[i + 1..], &alias) == 1
            && !written(&stmts[i + 1..], &alias)
            && if !literal_only && census.constant_import(&path) {
                // Resolved once when the script loads, it names the same value at any later call.
                stmts[i + 1..].iter_mut().any(|statement| name_callee(statement, &alias, &path))
            } else {
                // shortcut: only cross comments/empty statements; extend with an explicit intervening-motion proof.
                (i + 1..stmts.len()).find(|&at| !matches!(stmts[at], Statement::Comment(_) | Statement::Empty(_)))
                    .is_some_and(|next| can_fold(&stmts[next], &alias, &path, census, literal_only)
                        && name_callee(&mut stmts[next], &alias, &path))
            }
        {
            stmts.remove(i);
            changed = true;
            continue;
        }
        i += 1;
    }
    changed
}

fn can_fold(statement: &Statement, alias: &RcLocal, path: &RValue,
    census: &crate::deinline_safety::CaptureSafety, literal_only: bool) -> bool {
    let captured = |local: &RcLocal| !census.uncaptured(local);
    let ordinary = crate::evaluation_order::can_sink(statement, alias, path, &captured);
    if literal_only {
        !ordinary && crate::evaluation_order::can_sink_with_literal_numbers(statement, alias, path, &captured)
    } else { ordinary }
}

/// Restrict this presentation pass to builtin names; this is no purity proof.
fn import_alias(statement: &Statement) -> Option<(RcLocal, RValue)> {
    let Statement::Assign(assign) = statement else { return None };
    let ([LValue::Local(alias)], [path]) = (assign.left.as_slice(), assign.right.as_slice()) else {
        return None;
    };
    (assign.prefix && crate::deinline_safety::library_import(path)).then(|| (alias.clone(), path.clone()))
}

fn written(stmts: &[Statement], local: &RcLocal) -> bool {
    let mut written = rustc_hash::FxHashSet::default();
    crate::deinline::collect_written(stmts, &mut written);
    written.contains(local)
}

/// Replaces the call of `alias` outside closures with a call of `path`;
/// false if `alias` is not called there.
fn name_callee(statement: &mut Statement, alias: &RcLocal, path: &RValue) -> bool {
    let rename = |call: &mut crate::Call| {
        let calls_alias = matches!(&*call.value, RValue::Local(local) if local == alias);
        if calls_alias {
            *call.value = path.clone();
        }
        calls_alias
    };
    let mut done = match statement {
        Statement::Call(call) => rename(call),
        _ => false,
    };
    if !done {
        statement.traverse_rvalues(&mut |value| {
            if !done && let RValue::Call(call) | RValue::Select(Select::Call(call)) = value {
                done = rename(call);
            }
        });
    }
    done
}

fn nested_blocks(statement: &mut Statement, visit: &mut impl FnMut(&mut Vec<Statement>)) {
    match statement {
        Statement::If(branch) => {
            visit(&mut branch.then_block.lock().0);
            visit(&mut branch.else_block.lock().0);
        }
        Statement::While(node) => visit(&mut node.block.lock().0),
        Statement::Repeat(node) => visit(&mut node.block.lock().0),
        Statement::NumericFor(node) => visit(&mut node.block.lock().0),
        Statement::GenericFor(node) => visit(&mut node.block.lock().0),
        _ => {}
    }
}

