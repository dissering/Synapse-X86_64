//! Value-exact return reconstruction, without expression-style conditionals.
//! Only terminal writes to unobserved inferred bindings may disappear. This is
//! not local coalescing: parameters and compiler-recorded bindings stay intact.
use rustc_hash::FxHashSet;

use crate::{Binary, BinaryOperation, Block, LValue, Literal, RValue, RcLocal,
    Return, Select, Statement, Traverse, Unary, UnaryOperation};

const MAX_DEPTH: usize = 64;
const MAX_NODES: usize = 100_000;
const MAX_REWRITES: usize = 10_000;

#[derive(Default)]
struct Facts {
    captured: FxHashSet<RcLocal>,
    parameters: FxHashSet<RcLocal>,
    declared: FxHashSet<RcLocal>,
    nodes: usize,
}

/// Refuse the entire tree if capture/control inspection is incomplete. The
/// immutable capture set remains conservative as terminal statements disappear.
pub fn reconstruct_terminal_returns(block: &mut Block) {
    let mut facts = Facts::default();
    if !inspect_block(block, &mut facts, 0) { return; }
    let mut removed = FxHashSet::default();
    let mut budget = MAX_REWRITES;
    rewrite_block(block, &facts, &mut removed, &mut budget, 0);
    if removed.is_empty() { return; }
    let usage = crate::inline_temps::collect_usage(block);
    removed.retain(|local| usage.get(local).is_some_and(|u|
        u.reads == 0 && u.writes == 1 && !u.captured));
    remove_orphan_declarations(block, &removed);
}

fn inspect_block(block: &Block, facts: &mut Facts, depth: usize) -> bool {
    if depth > MAX_DEPTH { return false; }
    for statement in &block.0 {
        facts.nodes += 1;
        if facts.nodes > MAX_NODES || matches!(statement, Statement::Goto(_) | Statement::Label(_)) {
            return false;
        }
        if !statement.visit_rvalues(&mut |value| inspect_value(value, facts, depth + 1)) {
            return false;
        }
        if let Statement::Assign(assign) = statement {
            if assign.prefix {
                facts.declared.extend(assign.left.iter().filter_map(|left| left.as_local().cloned()));
            }
            for left in &assign.left {
                if !left.visit_rvalues(&mut |value| inspect_value(value, facts, depth + 1)) {
                    return false;
                }
            }
        }
        let mut valid = true;
        visit_blocks(statement, &mut |block| valid &= inspect_block(block, facts, depth + 1));
        if !valid { return false; }
    }
    true
}

fn inspect_value(value: &RValue, facts: &mut Facts, depth: usize) -> bool {
    facts.nodes += 1;
    if depth > MAX_DEPTH || facts.nodes > MAX_NODES { return false; }
    if let RValue::Closure(closure) = value {
        for upvalue in &closure.upvalues {
            let (crate::Upvalue::Copy(local) | crate::Upvalue::Ref(local)) = upvalue;
            facts.captured.insert(local.clone());
        }
        let function = closure.function.lock();
        facts.parameters.extend(function.parameters.iter().cloned());
        if !inspect_block(&function.body, facts, depth + 1) { return false; }
    }
    value.visit_rvalues(&mut |child| inspect_value(child, facts, depth + 1))
}

fn visit_blocks(statement: &Statement, f: &mut impl FnMut(&mut Block)) {
    match statement {
        Statement::If(v) => { f(&mut v.then_block.lock()); f(&mut v.else_block.lock()); }
        Statement::While(v) => f(&mut v.block.lock()),
        Statement::Repeat(v) => f(&mut v.block.lock()),
        Statement::NumericFor(v) => f(&mut v.block.lock()),
        Statement::GenericFor(v) => f(&mut v.block.lock()),
        _ => {}
    }
}

fn eligible(local: &RcLocal, facts: &Facts) -> bool {
    // The lifter can invoke this pass on a child function by itself. An external
    // upvalue need not appear in any nested closure's capture list in that body.
    if !facts.declared.contains(local) || facts.captured.contains(local) || facts.parameters.contains(local) { return false; }
    let evidence = local.0.lock();
    if !evidence.2.is_empty() || evidence.4.parameter { return false; }
    // A conditional result is a presentation role, not a recorded source name.
    // Never merge it into a parameter; remove only its terminal, unobserved write.
    evidence.4.conditional_result || evidence.0.as_deref().is_some_and(|name|
        name == "v" || name.strip_prefix('v').is_some_and(|n|
            !n.is_empty() && n.bytes().all(|c| c.is_ascii_digit())))
}

fn rewrite_block(block: &mut Block, facts: &Facts, removed: &mut FxHashSet<RcLocal>,
    budget: &mut usize, depth: usize)
{
    if depth > MAX_DEPTH || *budget == 0 { return; }
    for statement in &block.0 {
        crate::inline_temps::collect_closures_in_statement(statement, &mut |closure|
            rewrite_block(&mut closure.function.lock().body, facts, removed, budget, depth + 1));
        visit_blocks(statement, &mut |child| rewrite_block(child, facts, removed, budget, depth + 1));
    }
    // Every successful iteration removes syntax; the additional per-block cap
    // prevents long generated chains from consuming the whole function budget.
    for _ in 0..32 {
        if *budget == 0 { break; }
        if direct_return(block, facts, removed, budget, depth) { continue; }
        if fold_guard(block) { *budget -= 1; continue; }
        break;
    }
}

fn tail_local(block: &Block) -> Option<RcLocal> {
    let Statement::Return(ret) = block.0.last()? else { return None; };
    let [RValue::Local(local)] = ret.values.as_slice() else { return None; };
    Some(local.clone())
}

fn writes_result(statement: &Statement, local: &RcLocal) -> bool {
    matches!(statement, Statement::Assign(a) if !a.parallel
        && matches!(a.left.as_slice(), [LValue::Local(target)] if target == local)
        && a.right.len() == 1)
}

fn scalar(value: RValue) -> RValue {
    match value {
        RValue::Call(call) => Select::Call(call).into(),
        RValue::MethodCall(call) => Select::MethodCall(call).into(),
        RValue::VarArg(value) => Select::VarArg(value).into(),
        value => value,
    }
}

fn take_assignment_value(statement: Statement) -> RValue {
    let Statement::Assign(mut assign) = statement else { unreachable!() };
    let mut value = scalar(assign.right.remove(0));
    crate::node_origins::inlined(&mut value);
    value
}

fn direct_return(block: &mut Block, facts: &Facts, removed: &mut FxHashSet<RcLocal>,
    budget: &mut usize, depth: usize) -> bool
{
    let Some(local) = tail_local(block) else { return false; };
    if block.0.len() < 2 || !eligible(&local, facts) { return false; }
    let index = block.0.len() - 2;
    if writes_result(&block.0[index], &local) {
        let value = take_assignment_value(block.0.remove(index));
        let Statement::Return(ret) = &mut block.0[index] else { unreachable!() };
        ret.values = vec![value];
        removed.insert(local);
        *budget -= 1;
        return true;
    }
    let Statement::If(branch) = &block.0[index] else { return false; };
    let (then_done, then_changed) = return_from_branch(&mut branch.then_block.lock(), &local, budget, depth + 1);
    let (else_done, else_changed) = return_from_branch(&mut branch.else_block.lock(), &local, budget, depth + 1);
    if then_changed || else_changed { removed.insert(local); }
    if then_done && else_done {
        block.0.pop();
        return true;
    }
    then_changed || else_changed
}

/// Propagate a return only into branch tails. A loop, close, or any intervening
/// statement stops propagation. Paths already returning keep their own arity.
fn return_from_branch(block: &mut Block, local: &RcLocal, budget: &mut usize, depth: usize) -> (bool, bool) {
    if depth > MAX_DEPTH || *budget == 0 { return (false, false); }
    let Some(last) = block.0.last() else { return (false, false); };
    if writes_result(last, local) {
        let value = take_assignment_value(block.0.pop().unwrap());
        block.0.push(Return::new(vec![value]).into());
        *budget -= 1;
        return (true, true);
    }
    match last {
        Statement::Return(_) => (true, false),
        Statement::If(branch) => {
            let (a, x) = return_from_branch(&mut branch.then_block.lock(), local, budget, depth + 1);
            let (b, y) = return_from_branch(&mut branch.else_block.lock(), local, budget, depth + 1);
            (a && b, x || y)
        }
        _ => (false, false),
    }
}

fn one_scalar_return(block: &Block) -> Option<&RValue> {
    let [Statement::Return(ret)] = block.0.as_slice() else { return None; };
    let [value] = ret.values.as_slice() else { return None; };
    (!matches!(value, RValue::Call(_) | RValue::MethodCall(_) | RValue::VarArg(_))).then_some(value)
}

enum Chain { Condition, Not, And, Or, NotAnd, NotOr, LocalAnd, LocalOr }

fn chain_kind(condition: &RValue, yes: &RValue, no: &RValue) -> Option<Chain> {
    // Prefer the direct local idiom over a boolean-coercion spelling such as
    // `not input and input`. Both are exact, but `input and false` reads better.
    let guard = match condition {
        RValue::Local(local) => Some((local, false)),
        RValue::Unary(v) if v.operation == UnaryOperation::Not => v.value.as_local().map(|local| (local, true)),
        _ => None,
    };
    if let Some((local, negated)) = guard {
        if yes.as_local() == Some(local) {
            return Some(if negated { Chain::LocalAnd } else { Chain::LocalOr });
        }
        if no.as_local() == Some(local) {
            return Some(if negated { Chain::LocalOr } else { Chain::LocalAnd });
        }
    }
    let is_bool = |v: &RValue, b| matches!(v, RValue::Literal(Literal::Boolean(x)) if *x == b);
    let falsy = |v: &RValue| matches!(v, RValue::Literal(Literal::Nil | Literal::Boolean(false)));
    // `not condition and nil` hides the deliberate false/nil distinction.
    if falsy(yes) && falsy(no) { return None; }
    if is_bool(yes, false) && is_bool(no, true) { return Some(Chain::Not); }
    if is_bool(yes, false) { return Some(Chain::NotAnd); }
    if is_bool(no, true) { return Some(Chain::NotOr); }
    if crate::binary::is_boolean(condition) {
        if is_bool(yes, true) && is_bool(no, false) { return Some(Chain::Condition); }
        if is_bool(no, false) { return Some(Chain::And); }
        if is_bool(yes, true) { return Some(Chain::Or); }
    }
    None
}

fn compact_chain(condition: &RValue, yes: &RValue, no: &RValue) -> bool {
    use std::fmt::Write;
    struct Preview { remaining: usize }
    impl std::fmt::Write for Preview {
        fn write_str(&mut self, s: &str) -> std::fmt::Result {
            if s.contains(['\n', '\r']) || s.len() > self.remaining { return Err(std::fmt::Error); }
            self.remaining -= s.len();
            Ok(())
        }
    }
    // Read-only, bounded preview: stop formatting at the first newline or width
    // overflow. Leave room for return, operators and parentheses. This is a
    // presentation refusal, never an effect/type certificate.
    write!(&mut Preview { remaining: 100 }, "{condition} {yes} {no}").is_ok()
}

fn take_return(block: &mut Block) -> RValue {
    let Statement::Return(mut ret) = block.0.pop().unwrap() else { unreachable!() };
    ret.values.remove(0)
}

fn build_chain(kind: Chain, condition: RValue, yes: RValue, no: RValue) -> RValue {
    let not = |value| Unary::new(value, UnaryOperation::Not).into();
    let binary = |left, right, op| Binary::new(left, right, op).into();
    match kind {
        Chain::Condition => condition,
        Chain::Not => not(condition),
        Chain::And => binary(condition, yes, BinaryOperation::And),
        Chain::Or => binary(condition, no, BinaryOperation::Or),
        Chain::NotAnd => binary(not(condition), no, BinaryOperation::And),
        Chain::NotOr => binary(not(condition), yes, BinaryOperation::Or),
        Chain::LocalAnd | Chain::LocalOr => {
            let local = match condition { RValue::Unary(v) => *v.value, v => v };
            let other = if yes.as_local() == local.as_local() { no } else { yes };
            binary(local, other, if matches!(kind, Chain::LocalAnd) { BinaryOperation::And } else { BinaryOperation::Or })
        }
    }
}

fn fold_guard(block: &mut Block) -> bool {
    let len = block.0.len();
    if len == 0 { return false; }
    let (index, outer) = if matches!(block.0.last(), Some(Statement::Return(_))) && len >= 2 {
        (len - 2, true)
    } else { (len - 1, false) };
    let Statement::If(branch) = &block.0[index] else { return false; };
    let kind = {
        let then_block = branch.then_block.lock();
        let else_block = branch.else_block.lock();
        let Some(yes) = one_scalar_return(&then_block) else { return false; };
        let no = if outer && else_block.0.is_empty() {
            let Statement::Return(ret) = &block.0[len - 1] else { unreachable!() };
            let [value] = ret.values.as_slice() else { return false; };
            if matches!(value, RValue::Call(_) | RValue::MethodCall(_) | RValue::VarArg(_)) { return false; }
            value
        } else if !outer {
            let Some(value) = one_scalar_return(&else_block) else { return false; };
            value
        } else { return false; };
        let Some(kind) = chain_kind(&branch.condition, yes, no) else { return false; };
        if !compact_chain(&branch.condition, yes, no) { return false; }
        kind
    };
    let outer_value = outer.then(|| take_return(block));
    let Statement::If(branch) = block.0.pop().unwrap() else { unreachable!() };
    let yes = take_return(&mut branch.then_block.lock());
    let no = outer_value.unwrap_or_else(|| take_return(&mut branch.else_block.lock()));
    let mut value = build_chain(kind, branch.condition, yes, no);
    // `local v = a; return v and b`, `v` read nowhere else: `return a and b`,
    // `a` still evaluated first.
    if let RValue::Binary(chain) = &mut value
        && matches!(chain.operation, BinaryOperation::And | BinaryOperation::Or)
        && let RValue::Local(head) = chain.left.as_ref()
        && let Some(Statement::Assign(declaration)) = block.0.last()
        && declaration.prefix
        && !declaration.parallel
        && matches!((declaration.left.as_slice(), declaration.right.as_slice()), ([LValue::Local(declared)], [_]) if declared == head)
        && !head.preserve_binding()
        && !crate::LocalRw::any_local_read(chain.right.as_ref(), &mut |read| read == head)
    {
        let Some(Statement::Assign(declaration)) = block.0.pop() else { unreachable!() };
        *chain.left = scalar(declaration.right.into_iter().next().unwrap());
    }
    block.0.push(Return::new(vec![value]).into());
    true
}

fn remove_orphan_declarations(block: &mut Block, removed: &FxHashSet<RcLocal>) {
    block.0.retain(|s| !matches!(s, Statement::Assign(a) if a.prefix && !a.parallel
        && matches!(a.left.as_slice(), [LValue::Local(local)] if removed.contains(local))
        && (a.right.is_empty() || matches!(a.right.as_slice(), [RValue::Literal(Literal::Nil)]))));
    for statement in &block.0 {
        crate::inline_temps::collect_closures_in_statement(statement, &mut |closure|
            remove_orphan_declarations(&mut closure.function.lock().body, removed));
        visit_blocks(statement, &mut |child| remove_orphan_declarations(child, removed));
    }
}

