use std::collections::{BTreeSet, HashMap};

use rustc_hash::{FxHashMap, FxHashSet};

use crate::{
    inline_temps::{collect_usage, is_generated_temp, Usage},
    replace_locals::replace_locals_in_statement,
    Block, LValue, LocalRw, RValue, RcLocal, Statement, Traverse,
};

/// Remove redundant local copies: `local dst = src` where `dst` is a generated
/// temporary that only aliases another local `src`. The declaration is deleted
/// and every read of `dst` is rewritten to `src` (§2.9 A).
///
/// `-O2` introduces these copies all over the corpus (e.g. FloorVfxLod's
/// `addRecordStats` has 19 `local vN = v9`). They are pure aliases: removing the
/// copy and substituting the source is value-identical because `RcLocal`
/// equality is id-based, so only the exact `dst` handle is rewritten.
///
/// The pass is deliberately conservative; a copy is collapsed only when every
/// gate in [`cleanup_once`] holds. The hard cases it must reject are the SWAP
/// idiom (`local v3 = v1; v1 = v2; v2 = v3`) and the STALE-COPY idiom
/// (`local dst = src; ...; src = nil; ... use dst`), both of which reassign
/// `src` while `dst` is still live and so are caught by the src-not-rewritten
/// gate.
pub fn copy_cleanup(block: &mut Block) {
    // Every rewrite starts at a `local dst = src` alias.
    if !block.any_statement_deep(&mut |statement| candidate_copy(statement).is_some()) {
        return;
    }
    // Whole-program capture set, computed ONCE (the per-block usage recomputed
    // during recursion is blind to a closure that captures a local but lives in a
    // sibling/enclosing scope — the C10 family). Mirrors `inline_temps`.
    let mut captured: FxHashSet<RcLocal> = collect_usage(block)
        .into_iter()
        .filter(|(_, u)| u.captured)
        .map(|(l, _)| l)
        .collect();
    cleanup_in_block(block, &mut captured, true, &FxHashSet::default());
}

/// `upvalues`: the stable ids of the upvalues of the function `block` belongs
/// to; any other local it reads is one of its registers.
fn cleanup_in_block(block: &mut Block, captured: &mut FxHashSet<RcLocal>, function_root: bool, upvalues: &FxHashSet<u64>) {
    cleanup_nested_blocks(block, captured, upvalues);
    cleanup_current_block(block, captured, function_root, upvalues);
}

/// `local y = x; ...; x = y`, where what runs between only copies locals
/// and constants into other locals: the last store gives `x` the value it
/// holds, so it is dropped, which leaves `y` a plain alias of `x`.
fn drop_restoring_copies(block: &mut Block) {
    fn copy(statement: &Statement) -> Option<(&RcLocal, &RcLocal)> {
        let Statement::Assign(assign) = statement else { return None };
        match (assign.left.as_slice(), assign.right.as_slice()) {
            ([LValue::Local(to)], [RValue::Local(from)]) if !assign.parallel && !assign.compound && to != from => Some((to, from)),
            _ => None,
        }
    }
    // Copies into other locals, which run no code.
    let inert = |statement: &Statement, x: &RcLocal, y: &RcLocal| matches!(statement, Statement::Assign(assign)
        if !assign.compound
            && assign.left.iter().all(|left| matches!(left, LValue::Local(local) if local != x && local != y))
            && assign.right.iter().all(|value| matches!(value, RValue::Local(_) | RValue::Literal(_))));
    let mut index = 1;
    while index < block.len() {
        let restores = matches!(&block[index], Statement::Assign(assign) if !assign.prefix)
            && copy(&block[index]).is_some_and(|(x, y)| {
                let before = (0..index).rev().find(|&at| !inert(&block[at], x, y));
                before.and_then(|at| copy(&block[at])).is_some_and(|(to, from)| to == y && from == x)
            });
        if restores {
            block.0.remove(index);
        } else {
            index += 1;
        }
    }
}

/// Alias substitution changes counts only for the two bindings. Preserve
/// source-order decisions with an ordered queue, and replace only statements
/// indexed under the removed binding, keeping positions stable until the end.
fn cleanup_current_block(block: &mut Block, captured: &mut FxHashSet<RcLocal>, function_root: bool,
    upvalues: &FxHashSet<u64>) {
    drop_restoring_copies(block);
    let mut pending: BTreeSet<_> = block.iter().enumerate()
        .filter_map(|(index, statement)| candidate_copy(statement).map(|_| index)).collect();
    if pending.is_empty() { return; }
    let mut usage = FxHashMap::<RcLocal, Usage>::default();
    let mut sites = FxHashMap::<RcLocal, BTreeSet<usize>>::default();
    let mut runtime_reads = FxHashMap::<RcLocal, BTreeSet<usize>>::default();
    let mut last_writes = FxHashMap::default();
    let mut declarations = FxHashMap::default();
    for (index, statement) in block.iter().enumerate() {
        let mut local_usage = FxHashMap::default();
        crate::inline_temps::collect_usage_in_statement(statement, &mut local_usage);
        for (local, counts) in local_usage {
            let total = usage.entry(local.clone()).or_default();
            total.reads += counts.reads;
            total.writes += counts.writes;
            total.captured |= counts.captured;
            sites.entry(local).or_default().insert(index);
        }
        index_runtime_sites(statement, index, &mut runtime_reads, &mut last_writes);
        if let Statement::Assign(assign) = statement && assign.prefix {
            for local in assign.left.iter().filter_map(LValue::as_local) {
                declarations.entry(local.clone()).or_insert(index);
            }
        }
    }
    let mut removed = vec![false; block.len()];
    while let Some(index) = pending.pop_first() {
        let Some((dst, src)) = candidate_copy(&block[index]) else { continue; };
        if !copy_is_removable(&dst, &src, &usage)
            || last_writes.get(&src).is_some_and(|&written| written > index) { continue; }
        let dst_was_captured = usage[&dst].captured;
        if dst_was_captured && (captured.contains(&src)
            || (!function_root && !declarations.get(&src).is_some_and(|&at| at < index))) { continue; }
        if captured.contains(&src)
            && captured_src_mutated_before_indexed_use(block, index, &dst, &runtime_reads,
                !upvalues.contains(&src.stable_id())) { continue; }

        removed[index] = true;
        block[index] = crate::Empty {}.into();
        let affected = sites.remove(&dst).unwrap_or_default();
        let mut map = FxHashMap::default();
        map.insert(dst.clone(), src.clone());
        for &site in &affected {
            if site == index { continue; }
            replace_locals_in_statement(&mut block[site], &map);
            // Only aliases whose initializer changed can acquire a different
            // source-write/capture proof. All unrelated refusals remain valid.
            if candidate_copy(&block[site]).is_some() { pending.insert(site); }
        }
        let source_sites = sites.entry(src.clone()).or_default();
        source_sites.extend(affected);
        source_sites.remove(&index);
        let read_sites = runtime_reads.remove(&dst).unwrap_or_default();
        let source_reads = runtime_reads.entry(src.clone()).or_default();
        source_reads.extend(read_sites);
        source_reads.remove(&index);
        let destination = usage.remove(&dst).unwrap();
        let source = usage.entry(src.clone()).or_default();
        // Remove `local dst = src`, then redirect every remaining read of dst.
        source.reads = source.reads - 1 + destination.reads;
        source.captured |= destination.captured;
        last_writes.remove(&dst);
        declarations.remove(&dst);
        if let Some(&source_declaration) = declarations.get(&src) {
            pending.insert(source_declaration);
        }
        if dst_was_captured { captured.insert(src); }
    }
    let mut index = 0;
    block.0.retain(|_| { let keep = !removed[index]; index += 1; keep });
}

/// Position facts follow executed control-flow blocks, not closure bodies:
/// closure cell captures are direct reads, while execution of the body is
/// handled by the separate whole-function capture proofs above.
fn index_runtime_sites(
    statement: &Statement,
    index: usize,
    reads: &mut FxHashMap<RcLocal, BTreeSet<usize>>,
    writes: &mut FxHashMap<RcLocal, usize>,
) {
    statement.visit_local_reads(&mut |local| { reads.entry(local.clone()).or_default().insert(index); true });
    for local in statement.values_written() { writes.insert(local.clone(), index); }
    let mut child = |block: &Block| {
        for statement in &block.0 { index_runtime_sites(statement, index, reads, writes); }
    };
    match statement {
        Statement::If(node) => { child(&node.then_block.lock()); child(&node.else_block.lock()); }
        Statement::While(node) => child(&node.block.lock()),
        Statement::Repeat(node) => child(&node.block.lock()),
        Statement::NumericFor(node) => child(&node.block.lock()),
        Statement::GenericFor(node) => child(&node.block.lock()),
        _ => {}
    }
}

fn captured_src_mutated_before_indexed_use(
    block: &Block,
    decl_index: usize,
    dst: &RcLocal,
    reads: &FxHashMap<RcLocal, BTreeSet<usize>>,
    register: bool,
) -> bool {
    let Some(&bound) = reads.get(dst).and_then(BTreeSet::last).filter(|&&at| at > decl_index) else {
        return false;
    };
    block.0[decl_index + 1..bound].iter().any(crate::statement_is_observable)
        || reads_local_nested(&block[bound], dst)
        || !crate::evaluation_order::can_reuse_capture(&block[bound], dst, register)
}

/// Recurse into nested blocks and closures first (mirrors
/// `inline_temps::inline_single_use_temps`), so the fixpoint at every level only
/// has to consider its own statement list.
fn cleanup_nested_blocks(block: &mut Block, captured: &mut FxHashSet<RcLocal>, upvalues: &FxHashSet<u64>) {
    for statement in &mut block.0 {
        cleanup_nested_in_statement(statement, captured, upvalues);
    }
}

fn cleanup_nested_in_statement(statement: &mut Statement, captured: &mut FxHashSet<RcLocal>, upvalues: &FxHashSet<u64>) {
    cleanup_closures_in_statement(statement, captured);
    match statement {
        Statement::If(r#if) => {
            cleanup_in_block(&mut r#if.then_block.lock(), captured, false, upvalues);
            cleanup_in_block(&mut r#if.else_block.lock(), captured, false, upvalues);
        }
        Statement::While(r#while) => cleanup_in_block(&mut r#while.block.lock(), captured, false, upvalues),
        Statement::Repeat(repeat) => cleanup_in_block(&mut repeat.block.lock(), captured, false, upvalues),
        Statement::NumericFor(numeric_for) => {
            cleanup_in_block(&mut numeric_for.block.lock(), captured, false, upvalues)
        }
        Statement::GenericFor(generic_for) => {
            cleanup_in_block(&mut generic_for.block.lock(), captured, false, upvalues)
        }
        _ => {}
    }
}

fn cleanup_closures_in_statement(statement: &mut Statement, captured: &mut FxHashSet<RcLocal>) {
    let mut functions = Vec::new();
    statement.post_traverse_rvalues(&mut |rvalue| -> Option<()> {
        if let RValue::Closure(closure) = rvalue {
            let upvalues = closure.upvalues.iter().map(|upvalue| {
                let (crate::Upvalue::Copy(local) | crate::Upvalue::Ref(local)) = upvalue;
                local.stable_id()
            }).collect::<FxHashSet<_>>();
            functions.push((closure.function.clone(), upvalues));
        }
        None
    });
    for (function, upvalues) in functions {
        cleanup_in_block(&mut function.lock().body, captured, true, &upvalues);
    }
}

#[cfg(test)]
fn cleanup_once(block: &mut Block, captured: &mut FxHashSet<RcLocal>, function_root: bool) -> bool {
    let usage = collect_usage(block);
    for index in 0..block.0.len() {
        let Some((dst, src)) = candidate_copy(&block.0[index]) else {
            continue;
        };
        if !copy_is_removable(&dst, &src, &usage) {
            continue;
        }
        if src_written_after(block, index, &src) {
            continue;
        }
        let dst_was_captured = usage.get(&dst).is_some_and(|usage| usage.captured);
        // A captured alias is removable when its source was not already an
        // externally mutable cell and is never written after the snapshot.
        // Rewriting the closure's upvalue from `dst` to `src` then preserves the
        // exact stable binding (Thunderstorm's `local v3 = sound` pattern).
        if dst_was_captured && captured.contains(&src) {
            continue;
        }
        // A nested block cannot see writes in its enclosing continuation or on
        // an enclosing-loop back-edge. Only extend a captured destination's
        // lifetime onto `src` when either this is the whole function body (whose
        // suffix `src_written_after` scans), or `src` is a binding declared in
        // this exact lexical block before the snapshot. The latter is recreated
        // on every block activation and covers Thunderstorm's body-local
        // `sound`; it deliberately excludes outer loop cells and the snapshots
        // minted by `materialize_value_captures`.
        if dst_was_captured && !function_root && !source_declared_before(block, index, &src) {
            continue;
        }
        // A captured `src` may be mutated by a closure invoked by a side-effecting
        // statement that sits BETWEEN the decl and a later read of `dst`; collapsing
        // `dst -> src` would then read the post-mutation value instead of the
        // snapshot (C10). The per-block `usage` is blind to a mutating closure in a
        // sibling/enclosing scope, so use the whole-program `captured` set. Made
        // window-aware so a captured `src` with NO intervening side effect (e.g. a
        // closure's own `local v = upvalue; print(v.x)`) still collapses.
        // `src_written_after` already covers DIRECT writes of `src`.
        if captured.contains(&src) && captured_src_mutated_before_use(block, index, &dst) {
            continue;
        }

        // Remove the declaration FIRST, then rewrite `dst -> src` across the
        // whole block (recurses into nested blocks/closures). The decl index is
        // not reused after the remove.
        block.0.remove(index);
        let mut map: FxHashMap<RcLocal, RcLocal> = FxHashMap::default();
        map.insert(dst, src);
        crate::replace_locals::replace_locals(block, &map);
        if dst_was_captured {
            // The replacement made `src` captured. Thread this monotone fact
            // through the remaining fixed point so a later alias cannot treat
            // the newly captured cell as an ordinary local.
            captured.extend(map.into_values());
        }
        return true;
    }
    false
}

#[cfg(test)]
fn source_declared_before(block: &Block, index: usize, source: &RcLocal) -> bool {
    block.0[..index].iter().any(|statement| {
        matches!(
            statement,
            Statement::Assign(assign)
                if assign.prefix
                    && assign
                        .left
                        .iter()
                        .any(|left| matches!(left, LValue::Local(local) if local == source))
        )
    })
}

/// Detect `local dst = src` where the RHS is a bare local. Returns `(dst, src)`.
fn candidate_copy(statement: &Statement) -> Option<(RcLocal, RcLocal)> {
    let Statement::Assign(assign) = statement else {
        return None;
    };
    if !assign.prefix || assign.parallel || assign.left.len() != 1 || assign.right.len() != 1 {
        return None;
    }
    let LValue::Local(dst) = &assign.left[0] else {
        return None;
    };
    let RValue::Local(src) = &assign.right[0] else {
        return None;
    };
    Some((dst.clone(), src.clone()))
}

/// Gates that depend only on usage counts and capture flags (everything except
/// the positional src-write check, which needs the statement window).
fn copy_is_removable(
    dst: &RcLocal,
    src: &RcLocal,
    usage: &HashMap<RcLocal, Usage, impl std::hash::BuildHasher>,
) -> bool {
    // 1. A self-copy `local v = v` carries no information; nothing to do (and
    //    rewriting `v -> v` would loop). Also it would never be `prefix`-real.
    if dst == src {
        return false;
    }
    // 2. Never collapse a meaningfully-named local — substituting it away would
    //    lose a real name the user wrote.
    if !is_generated_temp(dst) {
        return false;
    }
    let Some(dst_usage) = usage.get(dst) else {
        return false;
    };
    // 3. The decl must be the ONLY write to `dst` and there must be at least one
    //    read (otherwise it is dead, handled elsewhere, and `reads >= 1` keeps
    //    this pass focused on real aliases).
    if dst_usage.writes != 1 || dst_usage.reads < 1 {
        return false;
    }
    // Captured destinations are decided in `cleanup_once`, which has both the
    // whole-function capture set and the positional source-write proof.
    let _ = src;
    true
}

/// True when reading `local` is observable in `statement` directly OR inside a
/// nested control-flow block. `LocalRw::values_read` does NOT recurse into nested
/// blocks (`If::values_read` returns only the condition), so a plain
/// `values_read` scan would miss a read inside an `if`/`while`/`for` body. (A read
/// inside a CLOSURE is represented by the separate capture gates, so closures
/// need no recursion here.)
fn reads_local_deep(statement: &Statement, local: &RcLocal) -> bool {
    if statement.any_local_read(&mut |read| read == local) {
        return true;
    }
    reads_local_nested(statement, local)
}

fn reads_local_nested(statement: &Statement, local: &RcLocal) -> bool {
    let any = |block: &Block| block.0.iter().any(|s| reads_local_deep(s, local));
    match statement {
        Statement::If(r#if) => any(&r#if.then_block.lock()) || any(&r#if.else_block.lock()),
        Statement::While(r#while) => any(&r#while.block.lock()),
        Statement::Repeat(repeat) => any(&repeat.block.lock()),
        Statement::NumericFor(numeric_for) => any(&numeric_for.block.lock()),
        Statement::GenericFor(generic_for) => any(&generic_for.block.lock()),
        _ => false,
    }
}

/// True when, for `local dst = src` at `decl_index`, a side-effecting statement
/// sits between the decl and the LAST read of `dst`. That is the window in which a
/// call could invoke a closure that mutates the (captured) `src` cell, so
/// collapsing `dst -> src` would read the mutated value instead of the snapshot.
#[cfg(test)]
fn captured_src_mutated_before_use(block: &Block, decl_index: usize, dst: &RcLocal) -> bool {
    // The last top-level statement that reads `dst`, directly OR in a nested block.
    let Some(bound) = (decl_index + 1..block.0.len())
        .rev()
        .find(|&i| reads_local_deep(&block.0[i], dst))
    else {
        return false;
    };
    // A side effect strictly before that statement is unsafe.
    if (decl_index + 1..bound).any(|i| crate::statement_is_observable(&block.0[i])) {
        return true;
    }
    // Check every read in the terminal statement, including reads after calls,
    // indexing and operator metamethods. Direct and nested reads can coexist;
    // the direct order model does not prove safety across a nested region.
    reads_local_nested(&block.0[bound], dst)
        || !crate::evaluation_order::can_reuse_capture(&block.0[bound], dst, true)
}

/// Gate 6 — anti-swap / anti-stale-copy: `src` must NOT be reassigned anywhere
/// after the decl. Recurses into If/While/Repeat/For blocks via
/// `statement_writes_any_local`. Given gate 5 (`!src.captured`) this
/// whole-remainder check is sound (a closure can no longer hide a write to
/// `src`).
#[cfg(test)]
fn src_written_after(block: &Block, decl_index: usize, src: &RcLocal) -> bool {
    let mut set = FxHashSet::default();
    set.insert(src.clone());
    block.0[decl_index + 1..]
        .iter()
        .any(|statement| crate::inline_temps::statement_writes_any_local(statement, &set))
}

