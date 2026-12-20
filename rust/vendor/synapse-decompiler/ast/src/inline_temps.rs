use rustc_hash::{FxHashMap, FxHashSet};
use std::collections::BTreeSet;

mod usage;
use usage::SubtreeUsage;

use crate::{
    Block, Call, LValue, LocalRw, MethodCall, RValue, RcLocal, Select, SideEffects, Statement,
    Traverse,
};

#[derive(Default)]
pub(crate) struct Usage {
    pub(crate) reads: usize,
    pub(crate) writes: usize,
    pub(crate) captured: bool,
}

struct MotionFacts {
    captured: FxHashSet<RcLocal>,
    /// Captured locals written only by their declaration (or a recursive
    /// function's installation): the same value at every read.
    stable_captured: FxHashSet<RcLocal>,
    /// Captured locals no write reaches once a closure captures them
    /// (`settled_before_capture`): a call cannot change them, not even by
    /// resuming a suspended coroutine of the declaring function.
    callback_stable: FxHashSet<RcLocal>,
    numbers: FxHashSet<RcLocal>,
    rebuild_call_chains: bool,
}

impl MotionFacts {
    /// A captured cell written after its capture: any call may change it.
    fn callback_may_write(&self, local: &RcLocal) -> bool {
        self.captured.contains(local) && !self.callback_stable.contains(local)
    }

    fn total_numeric(&self, value: &RValue) -> bool {
        self.rebuild_call_chains && crate::numeric_facts::total(value, &self.numbers)
    }

    fn candidate_effects(&self, value: &RValue) -> crate::effects::Summary {
        let capture = |local: &RcLocal| self.callback_may_write(local);
        if self.total_numeric(value) {
            crate::effects::Summary {
                effects: if value.any_local_read(&mut |local| capture(local)) { crate::effects::Effects::CAPTURE_READ }
                    else { crate::effects::Effects::default() },
                nodes: 0, exhausted: false,
            }
        } else { crate::effects::summarize(value, &capture) }
    }
}

/// Inline generated, single-use local temporaries back into their use sites.
///
/// This pass is intentionally conservative. It only removes locals named like
/// `v`, `v2`, ... and only moves expressions that are single-value and cheap to
/// relocate. Calls, method calls, varargs, selects, indexes, and closures are
/// left alone because inlining them can alter multi-return behavior, evaluation
/// order, capture semantics, or error behavior.
pub fn inline_single_use_temps(block: &mut Block) -> bool {
    // Set of locals captured by ANY closure, computed ONCE over the whole tree
    // (`collect_usage` already recurses into every nested block + closure). A
    // snapshot of a captured local must not be moved past a side-effecting
    // statement — the call may invoke a closure that mutates the cell (C10:
    // `local captured = source; bump(); return captured` -> `bump(); return
    // source` returned 99 not 1, because `bump` mutates the upvalue `source`).
    // The per-block usage recomputed during recursion is BLIND to a capturing
    // closure in a sibling/enclosing scope, so the whole-program set is threaded
    // down (mirrors `eliminate_nil`). The existing `does_not_move_captured_*`
    // tests pin this captured-dependency protection.
    let facts = collect_motion_facts(block, false);
    inline_in_block(block, &facts)
}

/// Joint leaf-to-root fixed point for declarative UI trees. The capture and
/// single-write facts are invariant under these monotone statement removals, so
/// compute them once instead of rescanning the whole function between every
/// table-rebuild layer.
pub fn rebuild_ui_expression_trees(block: &mut Block) -> bool {
    let facts = collect_motion_facts(block, true);
    let mut any_changed = false;
    loop {
        #[cfg(test)]
        chain_probe::record_round();
        let rebuilt = crate::rebuild_table_literals::rebuild_with_captured(block, &facts.captured, &facts.stable_captured);
        let inlined = inline_in_block(block, &facts);
        // A key folded from a temp can repeat a listed one; merged, the
        // constructor may absorb the stores that follow it.
        let merged = inlined && crate::rebuild_table_literals::merge_repeated_keys(block);
        any_changed |= rebuilt | inlined;
        if !rebuilt && !inlined && !merged {
            return any_changed;
        }
    }
}

/// Captured locals of `stmts` (and `parameters`, declared before them) whose
/// every write precedes the first statement capturing them: `local scope; if
/// c then scope = a else scope = b end; local function f() ... scope ... end`.
/// Once captured such a cell never changes, so no call can change it, not
/// even one resuming the declaring function suspended in a coroutine. The
/// capturing statement itself may only install a closure (`f = function`).
/// Needs a function tree without `goto`, which could repeat an earlier write.
fn settled_before_capture(
    stmts: &[Statement],
    parameters: &[RcLocal],
    captured: &FxHashSet<RcLocal>,
    out: &mut FxHashSet<RcLocal>,
) {
    // One pass: where each local is first captured and last written.
    let mut first_capture: FxHashMap<RcLocal, usize> = FxHashMap::default();
    let mut last_write: FxHashMap<RcLocal, usize> = FxHashMap::default();
    let mut written = FxHashSet::default();
    for (index, statement) in stmts.iter().enumerate() {
        statement_captures(statement, &mut |local| {
            if captured.contains(local) {
                first_capture.entry(local.clone()).or_insert(index);
            }
        });
        crate::deinline::collect_written(std::slice::from_ref(statement), &mut written);
        for local in written.drain() {
            last_write.insert(local, index);
        }
    }
    let settled = |local: &RcLocal| {
        let Some(&capture) = first_capture.get(local) else { return false };
        match last_write.get(local) {
            None => true,
            Some(&write) if write < capture => true,
            // The capturing statement may only install the closure, which
            // itself must not write the local (`recurse = function ... f(function(v)
            // recurse = v end) ... end`).
            Some(&write) => write == capture && matches!(&stmts[capture], Statement::Assign(assign)
                if matches!(assign.left.as_slice(), [LValue::Local(target)] if target == local)
                    && matches!(assign.right.as_slice(), [RValue::Closure(closure)] if {
                        let mut inner = FxHashSet::default();
                        crate::deinline::collect_written(&closure.function.lock().body.0, &mut inner);
                        !inner.contains(local)
                    })),
        }
    };
    let declared = stmts.iter().filter_map(|statement| match statement {
        Statement::Assign(assign) if assign.prefix => Some(assign.left.iter()),
        _ => None,
    });
    for local in parameters.iter().chain(declared.flatten().filter_map(LValue::as_local)) {
        if captured.contains(local) && settled(local) {
            out.insert(local.clone());
        }
    }
    for statement in stmts {
        collect_closures_in_statement(statement, &mut |closure| {
            let function = closure.function.lock();
            settled_before_capture(&function.body.0, &function.parameters, captured, out);
        });
        match statement {
            Statement::If(node) => {
                settled_before_capture(&node.then_block.lock().0, &[], captured, out);
                settled_before_capture(&node.else_block.lock().0, &[], captured, out);
            }
            Statement::While(node) => settled_before_capture(&node.block.lock().0, &[], captured, out),
            Statement::Repeat(node) => settled_before_capture(&node.block.lock().0, &[], captured, out),
            Statement::NumericFor(node) => settled_before_capture(&node.block.lock().0, &[], captured, out),
            Statement::GenericFor(node) => settled_before_capture(&node.block.lock().0, &[], captured, out),
            _ => {}
        }
    }
}

/// The locals closures created by `statement` capture, at any depth of its
/// blocks (a nested closure captures through its parent).
fn statement_captures(statement: &Statement, visit: &mut impl FnMut(&RcLocal)) {
    collect_closures_in_statement(statement, &mut |closure| {
        for upvalue in &closure.upvalues {
            let (crate::Upvalue::Copy(local) | crate::Upvalue::Ref(local)) = upvalue;
            visit(local);
        }
    });
    let mut nested = |block: &Block| block.0.iter().for_each(|statement| statement_captures(statement, visit));
    match statement {
        Statement::If(node) => {
            nested(&node.then_block.lock());
            nested(&node.else_block.lock());
        }
        Statement::While(node) => nested(&node.block.lock()),
        Statement::Repeat(node) => nested(&node.block.lock()),
        Statement::NumericFor(node) => nested(&node.block.lock()),
        Statement::GenericFor(node) => nested(&node.block.lock()),
        _ => {}
    }
}

fn collect_motion_facts(block: &Block, rebuild_call_chains: bool) -> MotionFacts {
    let usage = collect_usage(block);
    let captured: FxHashSet<RcLocal> = usage
        .iter()
        .filter(|(_, usage)| usage.captured)
        .map(|(local, _)| local.clone())
        .collect();
    let mut stable_captured = FxHashSet::default();
    collect_stable_declared_locals(block, &usage, &mut stable_captured, false);
    let mut callback_stable = stable_captured.clone();
    // Only declarative UI rebuilding moves calls past captured reads often
    // enough to pay for the census.
    if rebuild_call_chains
        && captured.iter().any(|local| !stable_captured.contains(local))
        && !crate::simplify_gotos::function_tree_has_goto_or_label(block)
    {
        settled_before_capture(&block.0, &[], &captured, &mut callback_stable);
    }
    MotionFacts {
        captured,
        stable_captured,
        callback_stable,
        numbers: if rebuild_call_chains { crate::numeric_facts::collect(block, &usage) }
            else { FxHashSet::default() },
        rebuild_call_chains,
    }
}

fn collect_stable_declared_locals(
    block: &Block,
    usage: &FxHashMap<RcLocal, Usage>,
    stable: &mut FxHashSet<RcLocal>,
    known_goto_free: bool,
) {
    // A recursive function has a nil predeclaration followed immediately by
    // closure installation. There is no executed expression between the two
    // writes, and constructing the closure does not run its body. With no
    // further writes, every later read sees that installed function. Keep
    // non-adjacent, conditional, loop-carried and reassigned cells unknown.
    // A negative tree query proves the same fact for every descendant reached
    // by that query. Propagate it instead of rescanning each ancestor subtree.
    // Positive queries keep the original per-scope check and refusal behavior.
    let goto_free = known_goto_free || {
        #[cfg(test)]
        STABLE_GOTO_QUERIES.with(|queries| queries.set(queries.get() + 1));
        !crate::simplify_gotos::function_tree_has_goto_or_label(block)
    };
    if goto_free {
        for pair in block.0.windows(2) {
            let (Statement::Assign(decl), Statement::Assign(init)) = (&pair[0], &pair[1]) else { continue; };
            if !decl.prefix || decl.parallel || decl.left.len() != 1
                || !(decl.right.is_empty() || matches!(decl.right.as_slice(), [RValue::Literal(crate::Literal::Nil)]))
                || init.prefix || init.parallel || init.left.len() != 1
                || !matches!(init.right.as_slice(), [RValue::Closure(_)]) { continue; }
            let LValue::Local(local) = &decl.left[0] else { continue; };
            if init.left[0].as_local() == Some(local) && usage.get(local).is_some_and(|u| u.writes == 2) {
                stable.insert(local.clone());
            }
        }
    }
    for statement in &block.0 {
        if let Statement::Assign(assign) = statement
            && assign.prefix
        {
            stable.extend(assign.left.iter().filter_map(|left| {
                let LValue::Local(local) = left else {
                    return None;
                };
                usage
                    .get(local)
                    .is_some_and(|usage| usage.writes == 1)
                    .then(|| local.clone())
            }));
        }

        let mut functions = Vec::new();
        collect_closures_in_statement(statement, &mut |closure| {
            functions.push(closure.function.clone())
        });
        for function in functions {
            // The final-tree goto scanner intentionally ignores transient loop
            // protocol expressions. Their closures need an independent query.
            let inherited = goto_free && !matches!(statement, Statement::NumForInit(_)
                | Statement::NumForNext(_) | Statement::GenericForInit(_) | Statement::GenericForNext(_));
            collect_stable_declared_locals(&function.lock().body, usage, stable, inherited);
        }

        match statement {
            Statement::If(node) => {
                collect_stable_declared_locals(&node.then_block.lock(), usage, stable, goto_free);
                collect_stable_declared_locals(&node.else_block.lock(), usage, stable, goto_free);
            }
            Statement::While(node) => {
                collect_stable_declared_locals(&node.block.lock(), usage, stable, goto_free)
            }
            Statement::Repeat(node) => {
                collect_stable_declared_locals(&node.block.lock(), usage, stable, goto_free)
            }
            Statement::NumericFor(node) => {
                collect_stable_declared_locals(&node.block.lock(), usage, stable, goto_free)
            }
            Statement::GenericFor(node) => {
                collect_stable_declared_locals(&node.block.lock(), usage, stable, goto_free)
            }
            _ => {}
        }
    }
}

#[cfg(test)]
thread_local! { static STABLE_GOTO_QUERIES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) }; }

#[cfg(test)]
fn collect_stable_declared_locals_reference(
    block: &Block,
    usage: &FxHashMap<RcLocal, Usage>,
    stable: &mut FxHashSet<RcLocal>,
) {
    // A recursive function has a nil predeclaration followed immediately by
    // closure installation. There is no executed expression between the two
    // writes, and constructing the closure does not run its body. With no
    // further writes, every later read sees that installed function. Keep
    // non-adjacent, conditional, loop-carried and reassigned cells unknown.
    if !crate::simplify_gotos::function_tree_has_goto_or_label(block) {
        for pair in block.0.windows(2) {
            let (Statement::Assign(decl), Statement::Assign(init)) = (&pair[0], &pair[1]) else { continue; };
            if !decl.prefix || decl.parallel || decl.left.len() != 1
                || !(decl.right.is_empty() || matches!(decl.right.as_slice(), [RValue::Literal(crate::Literal::Nil)]))
                || init.prefix || init.parallel || init.left.len() != 1
                || !matches!(init.right.as_slice(), [RValue::Closure(_)]) { continue; }
            let LValue::Local(local) = &decl.left[0] else { continue; };
            if init.left[0].as_local() == Some(local) && usage.get(local).is_some_and(|u| u.writes == 2) {
                stable.insert(local.clone());
            }
        }
    }
    for statement in &block.0 {
        if let Statement::Assign(assign) = statement
            && assign.prefix
        {
            stable.extend(assign.left.iter().filter_map(|left| {
                let LValue::Local(local) = left else {
                    return None;
                };
                usage
                    .get(local)
                    .is_some_and(|usage| usage.writes == 1)
                    .then(|| local.clone())
            }));
        }

        let mut functions = Vec::new();
        collect_closures_in_statement(statement, &mut |closure| {
            functions.push(closure.function.clone())
        });
        for function in functions {
            collect_stable_declared_locals_reference(&function.lock().body, usage, stable);
        }

        match statement {
            Statement::If(node) => {
                collect_stable_declared_locals_reference(&node.then_block.lock(), usage, stable);
                collect_stable_declared_locals_reference(&node.else_block.lock(), usage, stable);
            }
            Statement::While(node) => {
                collect_stable_declared_locals_reference(&node.block.lock(), usage, stable)
            }
            Statement::Repeat(node) => {
                collect_stable_declared_locals_reference(&node.block.lock(), usage, stable)
            }
            Statement::NumericFor(node) => {
                collect_stable_declared_locals_reference(&node.block.lock(), usage, stable)
            }
            Statement::GenericFor(node) => {
                collect_stable_declared_locals_reference(&node.block.lock(), usage, stable)
            }
            _ => {}
        }
    }
}


/// `block` is the body of the chunk, whose function has no upvalues.
fn inline_in_block(block: &mut Block, facts: &MotionFacts) -> bool {
    let mut usage = if cfg!(feature = "reference-temp-census") { None } else { SubtreeUsage::new(block) };
    inline_in_block_with_usage(block, facts, &mut usage, &FxHashSet::default())
}

/// `upvalues`: the locals the function owning `block` reads as upvalues;
/// any other local it reads is one of its registers.
fn inline_in_block_with_usage(block: &mut Block, facts: &MotionFacts, usage: &mut Option<SubtreeUsage>,
    upvalues: &FxHashSet<u64>) -> bool {
    let mut changed = inline_nested_blocks(block, facts, usage, upvalues);
    changed |= inline_current_block_with_usage(block, facts, usage.as_mut(), upvalues);
    changed
}

/// Stable statement positions let us update the sole use without renumbering
/// every later statement. A successful substitution moves its initializer
/// exactly once: all *other* locals retain their read/write counts, including
/// reads/captures inside a moved closure. Only the removed binder disappears.
#[cfg(test)]
fn inline_current_block(block: &mut Block, facts: &MotionFacts) -> bool {
    inline_current_block_with_usage(block, facts, None, &FxHashSet::default())
}

fn inline_current_block_with_usage(block: &mut Block, facts: &MotionFacts, mut usage: Option<&mut SubtreeUsage>,
    upvalues: &FxHashSet<u64>) -> bool {
    // Descendant usage is irrelevant when this block cannot remove a binder.
    if !block.iter().any(|statement| candidate_decl(statement)
        .is_some_and(|(local, _)| !facts.captured.contains(local))) { return false; }
    let scope = usage.as_ref().map(|usage| usage.scope(block));
    let fallback = usage.is_none().then(|| collect_usage(block));
    let mut declarations = FxHashMap::default();
    for (index, statement) in block.iter().enumerate() {
        if let Some((local, _)) = candidate_decl(statement)
            && !facts.captured.contains(local)
            && match usage.as_deref_mut() {
                Some(usage) => usage.single_use(scope.unwrap(), local),
                None => fallback.as_ref().unwrap().get(local).is_some_and(|u| u.reads == 1 && u.writes == 1),
            }
        {
            declarations.insert(local.clone(), index);
        }
    }
    if declarations.is_empty() { return false; }
    let mut uses = FxHashMap::default();
    for (index, statement) in block.iter().enumerate() {
        for_each_inlineable_direct_rvalue(statement, &mut |value| {
            collect_candidate_uses(value, index, &declarations, &mut uses);
        });
        if facts.rebuild_call_chains
            && let Statement::Assign(assign) = statement
            && !assign.prefix && !assign.parallel && assign.left.len() == 1 && assign.right.len() == 1
            && let LValue::Index(indexed) = &assign.left[0]
            && let RValue::Local(local) = indexed.right.as_ref()
            && declarations.contains_key(local)
        {
            uses.insert(local.clone(), index);
        }
    }
    let mut work = InlineWorklist::new(block.len());
    for &index in declarations.values() { work.pending.insert(index); }
    let mut removed = vec![false; block.len()];
    let mut changed = false;
    let mut motion = MotionQueries::new(block.len());
    while let Some(index) = work.pending.pop_first() {
        let Some((local, replacement)) = candidate_decl(&block[index]) else { continue; };
        let local = local.clone();
        let Some(&use_index) = uses.get(&local).filter(|&&at| at > index) else { continue; };
        // Only sole-use candidate dependencies need a position update. Gather
        // before mutating the destination; other reads retain their indices.
        let mut moved = Vec::new();
        replacement.visit_local_reads(&mut |read| {
            if declarations.contains_key(read) && uses.get(read) == Some(&index) { moved.push(read.clone()); }
            true
        });
        if !inline_at(block, index, use_index, facts, &mut motion, upvalues) {
            work.set_use(index, Some(use_index));
            continue;
        }
        changed = true;
        if let Some(usage) = usage.as_deref_mut() { usage.remove(scope.unwrap(), &local); }
        removed[index] = true;
        block[index] = crate::Empty {}.into();
        motion.after_inline(block, index, use_index, &local, facts);
        declarations.remove(&local);
        uses.remove(&local);
        work.set_use(index, None);
        for read in moved {
            uses.insert(read.clone(), use_index);
            if let Some(&declaration) = declarations.get(&read) {
                work.set_use(declaration, None);
                work.pending.insert(declaration);
            }
        }
        // A failed candidate can change only when its initializer, sole use,
        // or intervening motion window changes. Query both touched positions,
        // then retry in source order just like the former restart-from-zero.
        work.changed_at(index);
        work.changed_at(use_index);
    }
    if changed {
        let mut index = 0;
        block.0.retain(|_| { let keep = !removed[index]; index += 1; keep });
    }
    changed
}

fn collect_candidate_uses(
    value: &RValue,
    index: usize,
    declarations: &FxHashMap<RcLocal, usize>,
    uses: &mut FxHashMap<RcLocal, usize>,
) {
    if let RValue::Local(local) = value && declarations.contains_key(local) {
        uses.insert(local.clone(), index);
    }
    value.visit_rvalues(&mut |child| { collect_candidate_uses(child, index, declarations, uses); true });
}

/// Max-endpoint segment tree over parked (previously refused) declarations.
/// Pending candidates already observe the latest tree when they run, so they
/// must not be enumerated again for every earlier rewrite. Point invalidation
/// visits only refused declarations whose [declaration, use] interval covers the edit,
/// rather than repeatedly rescanning every earlier, permanently refused temp.
struct InlineWorklist {
    pending: BTreeSet<usize>,
    max_use: Vec<usize>,
    size: usize,
}

impl InlineWorklist {
    fn new(len: usize) -> Self {
        let size = len.next_power_of_two();
        Self { pending: BTreeSet::new(), max_use: vec![0; size * 2], size }
    }

    fn set_use(&mut self, declaration: usize, use_index: Option<usize>) {
        let mut node = self.size + declaration;
        let endpoint = use_index.filter(|&index| index > declaration).map_or(0, |index| index + 1);
        if self.max_use[node] == endpoint { return; }
        self.max_use[node] = endpoint;
        while node > 1 {
            node /= 2;
            self.max_use[node] = self.max_use[node * 2].max(self.max_use[node * 2 + 1]);
        }
    }

    fn changed_at(&mut self, index: usize) { self.visit(1, 0, self.size, index); }

    fn visit(&mut self, node: usize, start: usize, end: usize, index: usize) {
        if start > index || self.max_use[node] <= index { return; }
        if end - start == 1 {
            self.pending.insert(start);
            self.max_use[node] = 0;
            return;
        }
        let middle = (start + end) / 2;
        self.visit(node * 2, start, middle, index);
        self.visit(node * 2 + 1, middle, end, index);
        self.max_use[node] = self.max_use[node * 2].max(self.max_use[node * 2 + 1]);
    }
}

fn inline_nested_blocks(block: &mut Block, facts: &MotionFacts, usage: &mut Option<SubtreeUsage>,
    upvalues: &FxHashSet<u64>) -> bool {
    let mut changed = false;
    for statement in &mut block.0 {
        changed |= inline_nested_in_statement(statement, facts, usage, upvalues);
    }
    changed
}

fn inline_nested_in_statement(statement: &mut Statement, facts: &MotionFacts, usage: &mut Option<SubtreeUsage>,
    upvalues: &FxHashSet<u64>) -> bool {
    let closures_changed = inline_closures_in_statement(statement, facts, usage);
    let blocks_changed = match statement {
        Statement::If(r#if) => {
            // A shallow-cloned branch can share its body with the other arm.
            // End each lock's temporary lifetime before entering the next arm.
            let then_changed = inline_in_block_with_usage(&mut r#if.then_block.lock(), facts, usage, upvalues);
            let else_changed = inline_in_block_with_usage(&mut r#if.else_block.lock(), facts, usage, upvalues);
            then_changed | else_changed
        }
        Statement::While(r#while) => inline_in_block_with_usage(&mut r#while.block.lock(), facts, usage, upvalues),
        Statement::Repeat(repeat) => inline_in_block_with_usage(&mut repeat.block.lock(), facts, usage, upvalues),
        Statement::NumericFor(numeric_for) => inline_in_block_with_usage(&mut numeric_for.block.lock(), facts, usage, upvalues),
        Statement::GenericFor(generic_for) => inline_in_block_with_usage(&mut generic_for.block.lock(), facts, usage, upvalues),
        _ => false,
    };
    closures_changed | blocks_changed
}

fn inline_closures_in_statement(statement: &mut Statement, facts: &MotionFacts, usage: &mut Option<SubtreeUsage>) -> bool {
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
    functions.into_iter().fold(false, |changed, (function, upvalues)| {
        inline_in_block_with_usage(&mut function.lock().body, facts, usage, &upvalues) | changed
    })
}

fn inline_at(block: &mut Block, index: usize, use_index: usize, facts: &MotionFacts, motion: &mut MotionQueries,
    upvalues: &FxHashSet<u64>) -> bool {
    let Some((local, replacement)) = candidate_decl(&block[index]) else { return false; };
    #[cfg(test)]
    chain_probe::record_attempt(replacement);
    if replacement.nests_deeper_than(crate::MAX_INLINED_DEPTH) {
        return false;
    }
    let local = local.clone();
    let generated = is_generated_temp(&local);
    let named_table = !generated && matches!(&replacement, RValue::Table(_));
    if replacement.any_local_read(&mut |read| *read == local) {
        return false;
    }

    // A call used as another call's callee is always adjusted to one
    // result, just like its original single-local initializer. Reuse the
    // ordinary motion/order/conditional guards; never inline it into a
    // multret argument or a branch that may not execute.
    let call_callee = facts.rebuild_call_chains
        && !is_service_or_require_handle(&replacement)
        && matches!(
            &replacement,
            RValue::Call(_)
                | RValue::MethodCall(_)
                | RValue::Select(Select::Call(_) | Select::MethodCall(_))
        )
        && is_call_callee_use(&block.0[use_index], &local);
    // Field aliases and scalar calls need the same evaluation-position
    // proof as curried callees. Recorded bindings stay protected.
    let ordered_alias = facts.rebuild_call_chains && !is_service_or_require_handle(&replacement) && matches!(&replacement,
        RValue::Index(_) | RValue::Select(Select::Call(_) | Select::MethodCall(_)));
    // Operators may throw or dispatch metamethods. A generated snapshot
    // can still fold into its original evaluation position, using the same
    // motion and conditional proofs as call/field aliases below. Meaningful
    // names and recorded source bindings remain declarations.
    let ordered_operator = facts.rebuild_call_chains && generated
        && matches!(&replacement, RValue::Binary(_) | RValue::Unary(_));
    // A generated table built for one place (`scope:PrimaryButton({ ...,
    // [OnEvent("Activated")] = fn })`) may hold calls of its own; it folds
    // under the same motion and evaluation-position proofs as a call.
    let ordered_table = facts.rebuild_call_chains && generated && matches!(&replacement, RValue::Table(_));
    // A sole-use import forwarded into a named table field gains no
    // readable role from an extra alias: the destination already names it.
    // This only admits a candidate; the ordinary source-binding, capture,
    // motion and evaluation-position checks below still decide legality.
    let import_field_store = facts.rebuild_call_chains
        && is_service_or_require_handle(&replacement)
        && is_named_field_store_use(&block.0[use_index], &local);
    let named_function = crate::assignment_preserves_function_name(&block.0[use_index], &local)
        || (matches!(&replacement, RValue::Closure(_))
            && crate::local::constructor_preserves_function_name(&block.0[use_index], &local));
    if local.preserve_binding() && !named_function {
        crate::telemetry::count("inline_refused_source_binding", 1);
        return false;
    }
    if !call_callee && !ordered_alias && !ordered_operator && !ordered_table && !import_field_store
        && ((!generated && !named_table && !named_function) || !is_movable_single_value(&replacement))
    {
        crate::telemetry::count("inline_refused_expression_role", 1);
        return false;
    }
    if named_table && !is_declarative_table_use(&block.0[use_index], &local) {
        return false;
    }
    if forwards_table_into_prefix(replacement, &block.0[use_index], &local) {
        return false;
    }
    if spreads_into_iterator(&block.0[use_index], &local, replacement) {
        return false;
    }
    if !motion.allows(block, replacement, index + 1, use_index, facts) {
        crate::telemetry::count("inline_refused_intervening_statement", 1);
        return false;
    }
    if !crate::evaluation_order::can_sink_with_summary(&block.0[use_index], &local, &replacement, &|l| {
        facts.callback_may_write(l)
    }, &|l| !upvalues.contains(&l.stable_id()), facts.candidate_effects(&replacement)) {
        crate::telemetry::count("inline_refused_evaluation_position", 1);
        return false;
    }
    let numeric = facts.total_numeric(replacement);
    let (prefix, suffix) = block.0.split_at_mut(use_index);
    let replacement = &mut prefix[index].as_assign_mut().unwrap().right[0];
    let statement = &mut suffix[0];
    if facts.rebuild_call_chains
        && matches!(&replacement, RValue::Local(_) | RValue::Literal(_))
        && replace_single_index_key_use(statement, &local, replacement, facts)
    {
        return true;
    }
    #[cfg(test)]
    let replaced = if legacy_clone::enabled() {
        legacy_clone::replace_direct_rvalue_use(statement, &local, replacement, facts)
    } else {
        replace_direct_rvalue_use(statement, &local, replacement, facts, upvalues)
    };
    #[cfg(not(test))]
    let replaced = replace_direct_rvalue_use(statement, &local, replacement, facts, upvalues);
    if replaced {
        crate::telemetry::count("inline_accepted", 1);
        if numeric { crate::telemetry::count("inline_accepted_numeric_proof", 1); }
        return true;
    }
    crate::telemetry::count("inline_refused_arity_or_context", 1);
    false
}

#[cfg(test)]
fn inline_once_full_rescan(block: &mut Block, facts: &MotionFacts) -> bool {
    let mut motion = MotionQueries::new(0);
    motion.reference = true;
    let usage = collect_usage(block);
    for index in 0..block.len() {
        let Some((local, _)) = candidate_decl(&block[index]) else { continue; };
        if !usage.get(local).is_some_and(|u| u.reads == 1 && u.writes == 1)
            || facts.captured.contains(local) { continue; }
        let Some(use_index) = (index + 1..block.len()).find(|&use_index|
            inlineable_direct_rvalue_read_count(&block[use_index], local) > 0
                || (facts.rebuild_call_chains && is_single_index_key_use(&block[use_index], local)))
        else { continue; };
        if inline_at(block, index, use_index, facts, &mut motion, &FxHashSet::default()) { block.0.remove(index); return true; }
    }
    false
}

fn is_declarative_table_use(statement: &Statement, local: &RcLocal) -> bool {
    match statement {
        Statement::Return(return_) => return_.values.iter().any(|value| {
            matches!(value, RValue::Local(read) if read == local)
                || declarative_table_use_in_value(value, local)
        }),
        Statement::Call(call) => call.arguments.iter().any(|value| {
            matches!(value, RValue::Local(read) if read == local)
                || declarative_table_use_in_value(value, local)
        }),
        Statement::MethodCall(call) => call.arguments.iter().any(|value| {
            matches!(value, RValue::Local(read) if read == local)
                || declarative_table_use_in_value(value, local)
        }),
        Statement::Assign(assign) => assign
            .right
            .iter()
            .any(|value| declarative_table_use_in_value(value, local)),
        Statement::SetList(set_list) => {
            set_list
                .values
                .iter()
                .chain(set_list.tail.iter())
                .any(|value| {
                    matches!(value, RValue::Local(read) if read == local)
                        || declarative_table_use_in_value(value, local)
                })
        }
        _ => false,
    }
}

fn declarative_table_use_in_value(value: &RValue, local: &RcLocal) -> bool {
    match value {
        RValue::Call(call) => call.arguments.iter().any(|argument| {
            matches!(argument, RValue::Local(read) if read == local)
                || declarative_table_use_in_value(argument, local)
        }),
        RValue::MethodCall(call) => call.arguments.iter().any(|argument| {
            matches!(argument, RValue::Local(read) if read == local)
                || declarative_table_use_in_value(argument, local)
        }),
        RValue::Table(table) => table.0.iter().any(|(key, table_value)| {
            key.as_ref().is_some_and(|key| {
                matches!(key, RValue::Local(read) if read == local)
                    || declarative_table_use_in_value(key, local)
            }) || matches!(table_value, RValue::Local(read) if read == local)
                || declarative_table_use_in_value(table_value, local)
        }),
        RValue::IfExpression(if_expression) => {
            declarative_table_use_in_value(&if_expression.then_value, local)
                || declarative_table_use_in_value(&if_expression.else_value, local)
        }
        RValue::Select(Select::Call(call)) => call.arguments.iter().any(|argument| {
            matches!(argument, RValue::Local(read) if read == local)
                || declarative_table_use_in_value(argument, local)
        }),
        RValue::Select(Select::MethodCall(call)) => call.arguments.iter().any(|argument| {
            matches!(argument, RValue::Local(read) if read == local)
                || declarative_table_use_in_value(argument, local)
        }),
        _ => false,
    }
}

fn candidate_decl(statement: &Statement) -> Option<(&RcLocal, &RValue)> {
    let Statement::Assign(assign) = statement else {
        return None;
    };
    if !assign.prefix || assign.parallel || assign.left.len() != 1 || assign.right.len() != 1 {
        return None;
    }
    let LValue::Local(local) = &assign.left[0] else {
        return None;
    };
    Some((local, &assign.right[0]))
}

/// The last iterator expression of a generic `for` is adjusted to the
/// generator/state/control triple: a call moved there from `local t = f()`
/// would spread every result of `f` where the local held only the first.
fn spreads_into_iterator(statement: &Statement, local: &RcLocal, replacement: &RValue) -> bool {
    matches!(replacement, RValue::Call(_) | RValue::MethodCall(_) | RValue::VarArg(_) | RValue::Select(_))
        && matches!(statement, Statement::GenericFor(generic_for)
            if matches!(generic_for.right.last(), Some(RValue::Local(read)) if read == local))
}

/// `x.Name = local`, or `{ Name = local }` in a constructor: the field names
/// the value.
fn is_named_field_store_use(statement: &Statement, local: &RcLocal) -> bool {
    fn is_name_key(key: &RValue) -> bool {
        matches!(key, RValue::Literal(crate::Literal::String(key))
            if std::str::from_utf8(key).ok().is_some_and(crate::valid_source_name))
    }
    fn in_constructor(value: &RValue, local: &RcLocal) -> bool {
        let RValue::Table(table) = value else { return false };
        table.0.iter().any(|(key, value)| {
            (matches!(value, RValue::Local(read) if read == local) && key.as_ref().is_some_and(is_name_key))
                || in_constructor(value, local)
        })
    }
    let store = matches!(statement, Statement::Assign(assign)
        if !assign.prefix && !assign.parallel && assign.left.len() == 1 && assign.right.len() == 1
            && matches!(&assign.right[0], RValue::Local(read) if read == local)
            && matches!(&assign.left[0], LValue::Index(index) if is_name_key(&index.right)));
    let mut field = false;
    for_each_inlineable_direct_rvalue(statement, &mut |value| field |= in_constructor(value, local));
    store || field
}

/// Whether moving `replacement` into `statement` puts a table constructor
/// where it reads badly or breaks: the base of an index write (`local t =
/// {}; t.k = v` -> `({}).k = v`) stores to a temporary nobody can read,
/// deleting the field (the `t = {} t.a = 1` -> `t = { a = 1 }` fold builds
/// the constructor instead); a callee or receiver, also through one of its
/// fields, reads worse than the binding (`({ Init = function() ... end
/// }).Init()`). A lookup stays (`({ Gold = "G", Exp = "E" })[kind]`).
pub fn forwards_table_into_prefix(replacement: &RValue, statement: &Statement, local: &RcLocal) -> bool {
    if !matches!(replacement, RValue::Table(_)) {
        return false;
    }
    let read = |value: &RValue| matches!(value, RValue::Local(read) if read == local);
    let called = |callee: &RValue| read(callee) || matches!(callee, RValue::Index(index) if read(&index.left));
    let mut found = match statement {
        Statement::Call(call) => called(&call.value),
        Statement::MethodCall(call) => read(&call.value),
        _ => false,
    } || statement.lvalues().iter().any(|left| matches!(left, LValue::Index(index) if read(&index.left)));
    statement.traverse_rvalues_ref(&mut |value| {
        found |= match value {
            RValue::Call(call) | RValue::Select(Select::Call(call)) => called(&call.value),
            RValue::MethodCall(call) | RValue::Select(Select::MethodCall(call)) => read(&call.value),
            _ => false,
        };
    });
    found
}

fn is_call_callee_use(statement: &Statement, local: &RcLocal) -> bool {
    fn in_value(value: &RValue, local: &RcLocal) -> bool {
        let is_callee = match value {
            RValue::Call(call) | RValue::Select(Select::Call(call)) => {
                matches!(call.value.as_ref(), RValue::Local(read) if read == local)
            }
            _ => false,
        };
        is_callee || !value.visit_rvalues(&mut |child| !in_value(child, local))
    }
    let mut found = matches!(statement, Statement::Call(call)
        if matches!(call.value.as_ref(), RValue::Local(read) if read == local));
    for_each_inlineable_direct_rvalue(statement, &mut |value| found |= in_value(value, local));
    found
}

fn is_single_index_key_use(statement: &Statement, local: &RcLocal) -> bool {
    matches!(statement, Statement::Assign(assign)
        if !assign.prefix && !assign.parallel && assign.left.len() == 1 && assign.right.len() == 1
            && matches!(&assign.left[0], LValue::Index(index)
                if matches!(index.right.as_ref(), RValue::Local(read) if read == local)))
}

fn replace_single_index_key_use(
    statement: &mut Statement,
    local: &RcLocal,
    replacement: &RValue,
    facts: &MotionFacts,
) -> bool {
    if !is_single_index_key_use(statement, local) {
        return false;
    }
    let Statement::Assign(assign) = statement else {
        unreachable!()
    };
    let LValue::Index(index) = &mut assign.left[0] else {
        unreachable!()
    };
    if !can_replace_after_prior_effects(
        replacement,
        rvalue_evaluation_order_barrier(&index.left, facts),
        facts,
    ) {
        return false;
    }
    #[cfg(test)]
    chain_probe::record_copy(replacement);
    *index.right = replacement.clone();
    true
}

pub(crate) fn collect_usage(block: &Block) -> FxHashMap<RcLocal, Usage> {
    let mut usage = FxHashMap::default();
    collect_usage_in_block(block, &mut usage);
    usage
}

fn collect_usage_in_block(block: &Block, usage: &mut FxHashMap<RcLocal, Usage>) {
    for statement in &block.0 {
        collect_usage_in_statement(statement, usage);
    }
}

pub(crate) fn collect_usage_in_statement(statement: &Statement, usage: &mut FxHashMap<RcLocal, Usage>) {
    statement.visit_local_reads(&mut |local| {
        usage.entry(local.clone()).or_default().reads += 1;
        true
    });
    statement.visit_local_writes(&mut |local| {
        usage.entry(local.clone()).or_default().writes += 1;
        true
    });

    let mut functions = Vec::new();
    collect_closures_in_statement(statement, &mut |closure| {
        for upvalue in &closure.upvalues {
            let local = match upvalue {
                crate::Upvalue::Copy(local) | crate::Upvalue::Ref(local) => local,
            };
            usage.entry(local.clone()).or_default().captured = true;
        }
        functions.push(closure.function.clone());
    });
    for function in functions {
        collect_usage_in_block(&function.lock().body, usage);
    }

    match statement {
        Statement::If(r#if) => {
            collect_usage_in_block(&r#if.then_block.lock(), usage);
            collect_usage_in_block(&r#if.else_block.lock(), usage);
        }
        Statement::While(r#while) => collect_usage_in_block(&r#while.block.lock(), usage),
        Statement::Repeat(repeat) => collect_usage_in_block(&repeat.block.lock(), usage),
        Statement::NumericFor(numeric_for) => {
            collect_usage_in_block(&numeric_for.block.lock(), usage)
        }
        Statement::GenericFor(generic_for) => {
            collect_usage_in_block(&generic_for.block.lock(), usage)
        }
        _ => {}
    }
}

#[cfg(test)]
fn inlineable_direct_rvalue_read_count(statement: &Statement, local: &RcLocal) -> usize {
    let mut count = 0;
    for_each_inlineable_direct_rvalue(statement, &mut |rvalue| {
        count += rvalue_read_count(rvalue, local);
    });
    count
}

#[cfg(test)]
fn rvalue_read_count(rvalue: &RValue, local: &RcLocal) -> usize {
    let mut count = usize::from(matches!(rvalue, RValue::Local(read) if read == local));
    rvalue.visit_rvalues(&mut |child| { count += rvalue_read_count(child, local); true });
    count
}

/// Every closure a statement creates, store addresses included
/// (`handlers[function() x = 5 end] = true`): a census, unlike the
/// positions [`for_each_direct_rvalue`] offers for inlining.
pub(crate) fn collect_closures_in_statement(statement: &Statement, f: &mut impl FnMut(&crate::Closure)) {
    for_each_direct_rvalue(statement, &mut |rvalue| {
        collect_closures_in_rvalue(rvalue, f)
    });
    statement.visit_lvalues(&mut |lvalue| {
        lvalue.visit_rvalues(&mut |rvalue| {
            collect_closures_in_rvalue(rvalue, f);
            true
        })
    });
}

fn collect_closures_in_rvalue(rvalue: &RValue, f: &mut impl FnMut(&crate::Closure)) {
    if let RValue::Closure(closure) = rvalue {
        f(closure);
    }
    rvalue.visit_rvalues(&mut |child| { collect_closures_in_rvalue(child, f); true });
}

/// `upvalues`: the locals the statement's function reads as upvalues.
fn replace_direct_rvalue_use(
    statement: &mut Statement,
    local: &RcLocal,
    replacement: &mut RValue,
    facts: &MotionFacts,
    upvalues: &FxHashSet<u64>,
) -> bool {
    let mut before_side_effects = match &*statement {
        Statement::Assign(assign) => assign
            .left
            .iter()
            .any(|left| lvalue_evaluation_order_barrier(left, facts, &|local| !upvalues.contains(&local.stable_id()))),
        _ => false,
    };
    let mut replaced = false;
    for_each_inlineable_direct_rvalue_mut(statement, &mut |rvalue| {
        if replaced {
            return;
        }
        if replace_first_rvalue_use(
            rvalue,
            local,
            replacement,
            facts,
            &mut before_side_effects,
            false,
        ) {
            replaced = true;
        } else if rvalue_evaluation_order_barrier(rvalue, facts) {
            before_side_effects = true;
        }
    });
    replaced
}

fn replace_first_rvalue_use(
    rvalue: &mut RValue,
    local: &RcLocal,
    replacement: &mut RValue,
    facts: &MotionFacts,
    before_side_effects: &mut bool,
    conditionally_evaluated: bool,
) -> bool {
    #[cfg(test)]
    chain_probe::record_destination_visit();
    if matches!(rvalue, RValue::Local(read) if read == local) {
        // The caller has already proved this exact use with can_sink_with_summary.
        // Closure construction does not execute its body: captures can commute
        // with earlier capture reads. The older boolean barrier below cannot
        // distinguish those reads from callbacks/writes, which the position
        // proof still rejects. Keep the independent conditional-use refusal.
        if (!matches!(&replacement, RValue::Closure(_))
            && !can_replace_after_prior_effects(&replacement, *before_side_effects, facts))
            || (conditionally_evaluated && rvalue_evaluation_order_barrier(&replacement, facts))
        {
            return false;
        }
        // All eligibility, motion and exact-use guards have succeeded.
        // The caller removes this declaration before its next analysis;
        // rejected searches never detach or mutate the initializer.
        // Moving retains descendant ancestry; only this root is inlined.
        #[cfg(test)]
        chain_probe::record_transfer(replacement);
        *rvalue = std::mem::replace(replacement, crate::Literal::Nil.into());
        crate::node_origins::inlined(rvalue);
        return true;
    }

    // A declaration initializer is evaluated unconditionally. Moving it into
    // the right arm of `and`/`or`, or either value arm of an if-expression,
    // must not make calls/global reads/captured-cell reads conditional. Keep the
    // ordinary left-to-right barrier accounting, but explicitly carry whether
    // the current subtree may be skipped.
    if let RValue::Binary(binary) = rvalue
        && matches!(
            binary.operation,
            crate::BinaryOperation::And | crate::BinaryOperation::Or
        )
    {
        if replace_first_rvalue_use(
            &mut binary.left,
            local,
            replacement,
            facts,
            before_side_effects,
            conditionally_evaluated,
        ) {
            return true;
        }
        if rvalue_evaluation_order_barrier(&binary.left, facts) {
            *before_side_effects = true;
        }
        return replace_first_rvalue_use(
            &mut binary.right,
            local,
            replacement,
            facts,
            before_side_effects,
            true,
        );
    }

    if let RValue::IfExpression(if_expression) = rvalue {
        if replace_first_rvalue_use(
            &mut if_expression.condition,
            local,
            replacement,
            facts,
            before_side_effects,
            conditionally_evaluated,
        ) {
            return true;
        }
        if rvalue_evaluation_order_barrier(&if_expression.condition, facts) {
            *before_side_effects = true;
        }

        // At most one read exists globally for an inline candidate. Scanning
        // the then arm first can therefore only make the else-arm check more
        // conservative; it cannot move two copies of the initializer.
        if replace_first_rvalue_use(
            &mut if_expression.then_value,
            local,
            replacement,
            facts,
            before_side_effects,
            true,
        ) {
            return true;
        }
        if rvalue_evaluation_order_barrier(&if_expression.then_value, facts) {
            *before_side_effects = true;
        }
        return replace_first_rvalue_use(
            &mut if_expression.else_value,
            local,
            replacement,
            facts,
            before_side_effects,
            true,
        );
    }

    for child in rvalue.rvalues_mut() {
        if replace_first_rvalue_use(
            child,
            local,
            replacement,
            facts,
            before_side_effects,
            conditionally_evaluated,
        ) {
            return true;
        }
        if rvalue_evaluation_order_barrier(child, facts) {
            *before_side_effects = true;
        }
    }
    false
}

fn for_each_direct_rvalue(statement: &Statement, f: &mut impl FnMut(&RValue)) {
    match statement {
        Statement::Call(call) => for_each_call_rvalue(call, f),
        Statement::MethodCall(method_call) => for_each_method_call_rvalue(method_call, f),
        Statement::Assign(assign) => assign.right.iter().for_each(f),
        Statement::If(r#if) => f(&r#if.condition),
        Statement::While(r#while) => f(&r#while.condition),
        Statement::Repeat(repeat) => f(&repeat.condition),
        Statement::NumForInit(init) => {
            f(&init.counter.1);
            f(&init.limit.1);
            f(&init.step.1);
        }
        Statement::NumForNext(next) => {
            f(&next.counter.1);
            f(&next.limit);
            f(&next.step);
        }
        Statement::NumericFor(numeric_for) => {
            f(&numeric_for.initial);
            f(&numeric_for.limit);
            f(&numeric_for.step);
        }
        Statement::GenericForInit(init) => init.0.right.iter().for_each(f),
        Statement::GenericForNext(next) => {
            f(&next.generator);
            f(&next.state);
        }
        Statement::GenericFor(generic_for) => generic_for.right.iter().for_each(f),
        Statement::Return(return_) => return_.values.iter().for_each(f),
        Statement::SetList(set_list) => {
            set_list.values.iter().for_each(&mut *f);
            if let Some(tail) = &set_list.tail {
                f(tail);
            }
        }
        Statement::Empty(_)
        | Statement::Goto(_)
        | Statement::Label(_)
        | Statement::Continue(_)
        | Statement::Break(_)
        | Statement::Close(_)
        | Statement::Comment(_) => {}
    }
}

fn for_each_direct_rvalue_mut(statement: &mut Statement, f: &mut impl FnMut(&mut RValue)) {
    match statement {
        Statement::Call(call) => for_each_call_rvalue_mut(call, f),
        Statement::MethodCall(method_call) => for_each_method_call_rvalue_mut(method_call, f),
        Statement::Assign(assign) => assign.right.iter_mut().for_each(f),
        Statement::If(r#if) => f(&mut r#if.condition),
        Statement::While(r#while) => f(&mut r#while.condition),
        Statement::Repeat(repeat) => f(&mut repeat.condition),
        Statement::NumForInit(init) => {
            f(&mut init.counter.1);
            f(&mut init.limit.1);
            f(&mut init.step.1);
        }
        Statement::NumForNext(next) => {
            f(&mut next.counter.1);
            f(&mut next.limit);
            f(&mut next.step);
        }
        Statement::NumericFor(numeric_for) => {
            f(&mut numeric_for.initial);
            f(&mut numeric_for.limit);
            f(&mut numeric_for.step);
        }
        Statement::GenericForInit(init) => init.0.right.iter_mut().for_each(f),
        Statement::GenericForNext(next) => {
            f(&mut next.generator);
            f(&mut next.state);
        }
        Statement::GenericFor(generic_for) => generic_for.right.iter_mut().for_each(f),
        Statement::Return(return_) => return_.values.iter_mut().for_each(f),
        Statement::SetList(set_list) => {
            set_list.values.iter_mut().for_each(&mut *f);
            if let Some(tail) = &mut set_list.tail {
                f(tail);
            }
        }
        Statement::Empty(_)
        | Statement::Goto(_)
        | Statement::Label(_)
        | Statement::Continue(_)
        | Statement::Break(_)
        | Statement::Close(_)
        | Statement::Comment(_) => {}
    }
}

fn for_each_inlineable_direct_rvalue(statement: &Statement, f: &mut impl FnMut(&RValue)) {
    match statement {
        Statement::While(_) | Statement::Repeat(_) => {}
        _ => for_each_direct_rvalue(statement, f),
    }
}

fn for_each_inlineable_direct_rvalue_mut(
    statement: &mut Statement,
    f: &mut impl FnMut(&mut RValue),
) {
    match statement {
        Statement::While(_) | Statement::Repeat(_) => {}
        _ => for_each_direct_rvalue_mut(statement, f),
    }
}

fn for_each_call_rvalue(call: &Call, f: &mut impl FnMut(&RValue)) {
    f(&call.value);
    call.arguments.iter().for_each(f);
}

fn for_each_call_rvalue_mut(call: &mut Call, f: &mut impl FnMut(&mut RValue)) {
    f(&mut call.value);
    call.arguments.iter_mut().for_each(f);
}

fn for_each_method_call_rvalue(method_call: &MethodCall, f: &mut impl FnMut(&RValue)) {
    f(&method_call.value);
    method_call.arguments.iter().for_each(f);
}

fn for_each_method_call_rvalue_mut(method_call: &mut MethodCall, f: &mut impl FnMut(&mut RValue)) {
    f(&mut method_call.value);
    method_call.arguments.iter_mut().for_each(f);
}

pub(crate) fn is_generated_temp(local: &RcLocal) -> bool {
    if local.preserve_binding() { return false; }
    let Some(name) = local.0 .0.lock().0.clone() else {
        return false;
    };
    name == "v"
        || name
            .strip_prefix('v')
            .is_some_and(|rest| !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit()))
}

pub(crate) fn is_movable_single_value(rvalue: &RValue) -> bool {
    match rvalue {
        RValue::Local(_) | RValue::Literal(_) => true,
        // A constructor or closure always produces exactly one value. Its
        // children/body do not need to be individually "movable": the complete
        // object is relocated as one evaluation, with ordering and captured-cell
        // dependencies checked by the gates below.
        RValue::Table(_) | RValue::Closure(_) => true,
        RValue::Unary(unary) => !rvalue.has_side_effects() && is_movable_single_value(&unary.value),
        RValue::IfExpression(if_expression) => {
            !rvalue.has_side_effects()
                && is_movable_single_value(&if_expression.condition)
                && is_movable_single_value(&if_expression.then_value)
                && is_movable_single_value(&if_expression.else_value)
        }
        RValue::Global(_)
        | RValue::Index(_)
        | RValue::Binary(_)
        | RValue::Call(_)
        | RValue::MethodCall(_)
        | RValue::VarArg(_)
        | RValue::Select(_) => false,
    }
}

/// Readability protection shared with SSA: module/service handles retain their
/// named header declaration. This is a refusal, never an API purity assumption.
pub fn is_service_or_require_handle(rvalue: &RValue) -> bool {
    match rvalue {
        RValue::MethodCall(call) | RValue::Select(Select::MethodCall(call)) =>
            call.method == "GetService" && matches!(call.arguments.first(), Some(RValue::Literal(crate::Literal::String(_)))),
        RValue::Call(call) | RValue::Select(Select::Call(call)) =>
            matches!(&*call.value, RValue::Global(global) if global.0.as_slice() == b"require"),
        _ => false,
    }
}

#[cfg(test)]
thread_local! {
    static MOTION_STATEMENTS_SCANNED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static MOTION_INDEX_STATEMENTS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

const MUTATES_ENVIRONMENT: u8 = 1;
const OBSERVABLE_STATEMENT: u8 = 2;
const EVALUATION_BARRIER: u8 = 4;

struct MotionRequirements {
    reads: FxHashSet<RcLocal>,
    barriers: u8,
}

impl MotionRequirements {
    fn new(value: &RValue, facts: &MotionFacts) -> Self {
        let mut reads = FxHashSet::default();
        value.visit_local_reads(&mut |local| { reads.insert(local.clone()); true });
        let barriers = u8::from(contains_global(value)) * MUTATES_ENVIRONMENT
            | u8::from(reads_motion_sensitive_capture(value, facts)) * OBSERVABLE_STATEMENT
            | u8::from(!facts.total_numeric(value) && crate::is_observable(value)) * EVALUATION_BARRIER;
        Self { reads, barriers }
    }

    fn allows_scan(&self, statements: &[Statement], facts: &MotionFacts) -> bool {
        statements.iter().all(|statement| {
            #[cfg(test)]
            MOTION_STATEMENTS_SCANNED.with(|count| count.set(count.get() + 1));
            !statement_writes_any_local(statement, &self.reads)
                && (self.barriers & MUTATES_ENVIRONMENT == 0 || !statement_may_mutate_global_or_environment(statement))
                && (self.barriers & OBSERVABLE_STATEMENT == 0 || !crate::statement_is_observable(statement))
                && (self.barriers & EVALUATION_BARRIER == 0 || !statement_evaluation_order_barrier(statement, facts))
        })
    }
}

/// Pay at most two block-lengths of direct motion scans before constructing
/// indexes. Adjacent/short windows stay cheap; many distant aliases cannot
/// restart quadratic scans. Index predicates are exactly the legacy guards.
struct MotionQueries {
    remaining_scan: usize,
    index: Option<MotionIndex>,
    #[cfg(test)]
    reference: bool,
}

impl MotionQueries {
    fn new(len: usize) -> Self {
        Self { remaining_scan: len.saturating_mul(2), index: None,
            #[cfg(test)] reference: false }
    }

    fn allows(&mut self, block: &Block, value: &RValue, start: usize, end: usize, facts: &MotionFacts) -> bool {
        #[cfg(test)]
        if self.reference { return can_move_between_reference(value, &block.0[start..end], facts); }
        if start == end { return true; }
        let requirements = MotionRequirements::new(value, facts);
        if requirements.reads.is_empty() && requirements.barriers == 0 { return true; }
        if self.index.is_none() && end - start <= self.remaining_scan {
            self.remaining_scan -= end - start;
            return requirements.allows_scan(&block.0[start..end], facts);
        }
        self.index.get_or_insert_with(|| MotionIndex::new(block, facts)).allows(&requirements, start, end)
    }

    fn after_inline(&mut self, block: &Block, declaration: usize, use_index: usize, local: &RcLocal, facts: &MotionFacts) {
        if let Some(index) = &mut self.index {
            // A candidate has one write, its removed declaration. Inlining an
            // RValue never introduces a runtime local write; closure bodies
            // are separate execution scopes in both the old and indexed proof.
            index.writes.remove(local);
            index.set(declaration, 0);
            index.set(use_index, MotionIndex::statement_barriers(&block[use_index], facts));
        }
    }
}

struct MotionIndex {
    writes: FxHashMap<RcLocal, BTreeSet<usize>>,
    barriers: Vec<u8>,
    size: usize,
}

impl MotionIndex {
    fn new(block: &Block, facts: &MotionFacts) -> Self {
        let size = block.len().next_power_of_two();
        let mut index = Self { writes: FxHashMap::default(), barriers: vec![0; size * 2], size };
        for (position, statement) in block.iter().enumerate() {
            index.record_writes(statement, position);
            index.barriers[size + position] = Self::statement_barriers(statement, facts);
        }
        for node in (1..size).rev() { index.barriers[node] = index.barriers[node * 2] | index.barriers[node * 2 + 1]; }
        index
    }

    fn record_writes(&mut self, statement: &Statement, position: usize) {
        for local in statement.values_written() { self.writes.entry(local.clone()).or_default().insert(position); }
        let mut child = |block: &Block| { for statement in &block.0 { self.record_writes(statement, position); } };
        match statement {
            Statement::If(node) => { child(&node.then_block.lock()); child(&node.else_block.lock()); }
            Statement::While(node) => child(&node.block.lock()),
            Statement::Repeat(node) => child(&node.block.lock()),
            Statement::NumericFor(node) => child(&node.block.lock()),
            Statement::GenericFor(node) => child(&node.block.lock()),
            _ => {}
        }
    }

    fn statement_barriers(statement: &Statement, facts: &MotionFacts) -> u8 {
        #[cfg(test)]
        MOTION_INDEX_STATEMENTS.with(|count| count.set(count.get() + 1));
        u8::from(statement_may_mutate_global_or_environment(statement)) * MUTATES_ENVIRONMENT
            | u8::from(crate::statement_is_observable(statement)) * OBSERVABLE_STATEMENT
            | u8::from(statement_evaluation_order_barrier(statement, facts)) * EVALUATION_BARRIER
    }

    fn set(&mut self, position: usize, flags: u8) {
        let mut node = self.size + position;
        if self.barriers[node] == flags { return; }
        self.barriers[node] = flags;
        while node > 1 {
            node /= 2;
            self.barriers[node] = self.barriers[node * 2] | self.barriers[node * 2 + 1];
        }
    }

    fn allows(&self, requirements: &MotionRequirements, start: usize, end: usize) -> bool {
        if requirements.reads.iter().any(|local| self.writes.get(local)
            .is_some_and(|sites| sites.range(start..end).next().is_some())) { return false; }
        if requirements.barriers == 0 { return true; }
        let mut left = self.size + start;
        let mut right = self.size + end;
        while left < right {
            if left & 1 != 0 {
                if self.barriers[left] & requirements.barriers != 0 { return false; }
                left += 1;
            }
            if right & 1 != 0 {
                right -= 1;
                if self.barriers[right] & requirements.barriers != 0 { return false; }
            }
            left /= 2; right /= 2;
        }
        true
    }
}

#[cfg(test)]
fn can_move_between_reference(replacement: &RValue, statements: &[Statement], facts: &MotionFacts) -> bool {
    if statements.is_empty() { return true; }
    let read_locals = replacement
        .values_read()
        .into_iter()
        .cloned()
        .collect::<FxHashSet<_>>();
    let reads_global = contains_global(replacement);
    let reads_captured_local = reads_motion_sensitive_capture(replacement, facts);
    // A replacement can be observable without being marked as side-effecting:
    // for example, `{[nil] = 1}` raises while evaluating the constructor. Such
    // expressions must not cross another evaluation barrier or their error is
    // reordered (and may be swallowed by a later control-flow path).
    let has_effects = !facts.total_numeric(replacement) && crate::is_observable(replacement);
    if read_locals.is_empty() && !reads_global && !reads_captured_local && !has_effects { return true; }
    for statement in statements {
        #[cfg(test)]
        MOTION_STATEMENTS_SCANNED.with(|count| count.set(count.get() + 1));
        if statement_writes_any_local(statement, &read_locals) {
            return false;
        }
        if reads_global && statement_may_mutate_global_or_environment(statement) {
            return false;
        }
        if reads_captured_local && crate::statement_is_observable(statement) {
            return false;
        }
        if has_effects && statement_evaluation_order_barrier(statement, facts) {
            return false;
        }
    }
    true
}

fn can_replace_after_prior_effects(
    replacement: &RValue,
    before_side_effects: bool,
    facts: &MotionFacts,
) -> bool {
    !before_side_effects
        || !((!facts.total_numeric(replacement) && crate::is_observable(replacement))
            || contains_global(replacement)
            || reads_motion_sensitive_capture(replacement, facts))
}

fn reads_motion_sensitive_capture(rvalue: &RValue, facts: &MotionFacts) -> bool {
    rvalue.any_local_read(&mut |local| {
        facts.captured.contains(local)
            && !(facts.rebuild_call_chains && facts.callback_stable.contains(local))
    })
}

fn contains_global(rvalue: &RValue) -> bool {
    if matches!(rvalue, RValue::Global(_)) {
        return true;
    }
    !rvalue.visit_rvalues(&mut |child| !contains_global(child))
}

fn rvalue_evaluation_order_barrier(rvalue: &RValue, facts: &MotionFacts) -> bool {
    (!facts.total_numeric(rvalue) && crate::is_observable(rvalue))
        || contains_global(rvalue)
        || rvalue.any_local_read(&mut |local| facts.callback_may_write(local))
}

/// `register`: whether a local is a register of the statement's function.
fn lvalue_evaluation_order_barrier(lvalue: &LValue, facts: &MotionFacts, register: &dyn Fn(&RcLocal) -> bool) -> bool {
    match lvalue {
        // SETGLOBAL, like a local store, evaluates nothing before the values.
        LValue::Local(_) | LValue::Global(_) => false,
        LValue::Index(index) => {
            index_component_order_barrier(&index.left, facts, register)
                || index_component_order_barrier(&index.right, facts, register)
        }
    }
}

fn index_component_order_barrier(value: &RValue, facts: &MotionFacts, register: &dyn Fn(&RcLocal) -> bool) -> bool {
    match value {
        // A register is read when the store runs, after the values; an
        // upvalue is fetched before them.
        RValue::Local(local) => {
            !register(local) && facts.callback_may_write(local)
        }
        RValue::Literal(_) => false,
        // The outer LValue index stores after the RHS, but an index inside
        // its base/key executes before it. Even local/literal children may
        // invoke __index, mutate captured state, yield or raise here.
        RValue::Index(_) => true,
        _ => true,
    }
}

fn statement_evaluation_order_barrier(statement: &Statement, facts: &MotionFacts) -> bool {
    let mut barrier = false;
    for_each_direct_rvalue(statement, &mut |rvalue| {
        barrier |= rvalue_evaluation_order_barrier(rvalue, facts);
    });
    barrier
        || statement_may_mutate_global_or_environment(statement)
        // A store into a cell a closure shares: a call moved past it would
        // read the new value (`local before = get(); count = 0; log(before)`).
        || matches!(statement, Statement::Assign(assign) if !assign.prefix
            && assign.left.iter().any(|left| matches!(left, LValue::Local(local) if facts.captured.contains(local))))
        || match statement {
            Statement::If(r#if) => {
                block_evaluation_order_barrier(&r#if.then_block.lock(), facts)
                    || block_evaluation_order_barrier(&r#if.else_block.lock(), facts)
            }
            Statement::While(r#while) => {
                block_evaluation_order_barrier(&r#while.block.lock(), facts)
            }
            Statement::Repeat(repeat) => {
                block_evaluation_order_barrier(&repeat.block.lock(), facts)
            }
            Statement::NumericFor(numeric_for) => {
                block_evaluation_order_barrier(&numeric_for.block.lock(), facts)
            }
            Statement::GenericFor(generic_for) => {
                block_evaluation_order_barrier(&generic_for.block.lock(), facts)
            }
            _ => false,
        }
}

fn block_evaluation_order_barrier(block: &Block, facts: &MotionFacts) -> bool {
    block
        .0
        .iter()
        .any(|statement| statement_evaluation_order_barrier(statement, facts))
}

pub(crate) fn statement_writes_any_local(
    statement: &Statement,
    locals: &FxHashSet<RcLocal>,
) -> bool {
    if locals.is_empty() { return false; }
    statement
        .values_written()
        .into_iter()
        .any(|written| locals.contains(written))
        || match statement {
            Statement::If(r#if) => {
                block_writes_any_local(&r#if.then_block.lock(), locals)
                    || block_writes_any_local(&r#if.else_block.lock(), locals)
            }
            Statement::While(r#while) => block_writes_any_local(&r#while.block.lock(), locals),
            Statement::Repeat(repeat) => block_writes_any_local(&repeat.block.lock(), locals),
            Statement::NumericFor(numeric_for) => {
                block_writes_any_local(&numeric_for.block.lock(), locals)
            }
            Statement::GenericFor(generic_for) => {
                block_writes_any_local(&generic_for.block.lock(), locals)
            }
            _ => false,
        }
}

fn block_writes_any_local(block: &Block, locals: &FxHashSet<RcLocal>) -> bool {
    block
        .0
        .iter()
        .any(|statement| statement_writes_any_local(statement, locals))
}

fn statement_may_mutate_global_or_environment(statement: &Statement) -> bool {
    if crate::statement_is_observable(statement) {
        return true;
    }
    match statement {
        Statement::Assign(assign) => assign.left.iter().any(lvalue_may_mutate_global_or_index),
        Statement::If(r#if) => {
            block_may_mutate_global_or_environment(&r#if.then_block.lock())
                || block_may_mutate_global_or_environment(&r#if.else_block.lock())
        }
        Statement::While(r#while) => block_may_mutate_global_or_environment(&r#while.block.lock()),
        Statement::Repeat(repeat) => block_may_mutate_global_or_environment(&repeat.block.lock()),
        Statement::NumericFor(numeric_for) => {
            block_may_mutate_global_or_environment(&numeric_for.block.lock())
        }
        Statement::GenericFor(generic_for) => {
            block_may_mutate_global_or_environment(&generic_for.block.lock())
        }
        _ => false,
    }
}

fn block_may_mutate_global_or_environment(block: &Block) -> bool {
    block
        .0
        .iter()
        .any(statement_may_mutate_global_or_environment)
}

fn lvalue_may_mutate_global_or_index(lvalue: &LValue) -> bool {
    matches!(lvalue, LValue::Global(_) | LValue::Index(_))
}

