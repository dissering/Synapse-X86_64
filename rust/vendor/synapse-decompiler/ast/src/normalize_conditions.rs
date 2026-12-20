//! Normalizes boolean / condition shapes into idiomatic, source-like Luau
//! (proposal §10 and §2.4). Three independent, value-exact rewrites applied
//! bottom-up over every expression in the module (a post-order rewrite walk per
//! statement, plus a separate descent into closure bodies and nested statement
//! blocks):
//!
//! ## Part A — collapse reconstructed `IfExpression` ternaries
//!
//! ```text
//! if C then false else true   ->  not C            (always)
//! if C then true  else false  ->  C                (only if C is boolean)
//! if C then V     else false  ->  C and V          (only if C is boolean)
//! if C then true  else V      ->  C or V           (only if C is boolean)
//! ```
//!
//! The `if C then V else false` case is the §10 flagship: `return if
//! typeof(lock) == "table" then lock.IsBlocked == true else false` becomes
//! `return typeof(lock) == "table" and lock.IsBlocked == true`.
//!
//! ## Part B — value-safe `not (...)` normalization
//!
//! ```text
//! not (a == b)   ->  a ~= b                         (always — comparators are boolean)
//! not (a ~= b)   ->  a == b
//! not (not X)    ->  X                              (only if X is boolean)
//! not (a and b)  ->  not a or not b                 (De Morgan, gated for readability)
//! not (a or b)   ->  not a and not b
//! ```
//!
//! This realizes the other §10 flagship: `if not (typeof(p) == "table" and
//! #p ~= 0) then` becomes `if typeof(p) ~= "table" or #p == 0 then`.
//!
//! ## Part C — left-reassociate same-operator `and`/`or` spines (§2.4)
//!
//! ```text
//! a or (b or (c or d))   ->  ((a or b) or c) or d   (printed `a or b or c or d`)
//! ```
//!
//! Luau parses `a or b or c` left-associatively, but the decompiler builds the
//! spine right-leaning, so the formatter's right-group rule emits redundant
//! parens (`a or (b or c)`). Rotating the maximal same-operator spine leftward
//! drops those parens while reusing its storage. `and`/`or` are fully
//! associative in Lua including short-circuit and side-effect order, so this is
//! value-exact; operators are never mixed (those parens are required).
//!
//! ## Why this is correct (and why it does NOT use `flatten_guards::negate`)
//!
//! Every rewrite preserves the concrete *value*, not merely truthiness, so it is
//! safe in value context as well as condition context:
//!
//! * The `and`/`or` collapses are gated on `C` being provably boolean
//!   ([`crate::binary::is_boolean`]). With `C ∈ {true, false}`, `if C then V else
//!   false` and `C and V` agree on both branches (the falsy branch yields the
//!   literal `false` either way); a non-boolean `C` could make `C and V` surface
//!   `C`'s own falsy value (e.g. `nil`) where the ternary yields `false`, so we
//!   refuse it. `if C then false else true -> not C` needs no gate because `not`
//!   already booleanizes.
//! * De Morgan `not (a and b) ≡ not a or not b` is an exact Lua identity (both
//!   sides are always boolean). We build the negated operands with literal `not`
//!   wrapping via the recursive [`normalize_not`] — NOT via
//!   `flatten_guards::negate`, which strips `not (not X) -> X` *unconditionally*
//!   and would de-booleanize a non-boolean `X` in value context (`not (not 0)` is
//!   `true`, but `0` is not). The double-`not` strip here is gated on
//!   `is_boolean(X)` for exactly that reason.
//! * Relational operators (`< <= > >=`) are flipped only when both operands are
//!   proven non-NaN, because `a >= b` differs from `not (a < b)` if either side
//!   is NaN. The opt-in `assume_no_nan` mode deliberately relaxes that gate for
//!   source-like output when callers accept the semantic tradeoff. This pass
//!   still avoids `reduce`/`reduce_condition`, whose unconditional flips are not
//!   safe in the default mode, and runs before `recover_guard_continue`.
//!
//! Rewrites are positional (operands keep their order; `and`/`or` short-circuit
//! exactly like the ternary), so no side-effect / evaluation-order analysis is
//! needed. Each Part A collapse removes an `IfExpression`; Part B strips one
//! boolean-operator level per recursion — so a single post-order pass converges
//! with no fixpoint loop.

use rustc_hash::FxHashSet;

mod writes;
use writes::{FunctionWrites, WriteIndex};

use crate::{
    binary::is_boolean, Binary, BinaryOperation, Block, IfExpression,
    LValue, Literal, RValue, RcLocal, Statement, Traverse, Unary, UnaryOperation,
};

#[derive(Clone, Default)]
struct NonNanFacts {
    locals: FxHashSet<RcLocal>,
    allow_if_expressions: bool,
}

impl NonNanFacts {
    fn proves(&self, value: &RValue) -> bool {
        proves_non_nan(value, &self.locals)
    }
}

fn record_non_nan_assignments(
    statement: &Statement,
    facts: &mut NonNanFacts,
    usage: &FunctionWrites<'_>,
) {
    let Statement::Assign(assign) = statement else {
        return;
    };
    // Evaluate every RHS against the facts that existed before this parallel
    // assignment, then publish the proven destinations together. This mirrors
    // Luau's simultaneous-assignment semantics.
    let additions: Vec<_> = assign
        .left
        .iter()
        .zip(&assign.right)
        .filter_map(|(left, right)| {
            let LValue::Local(local) = left else {
                return None;
            };
            (usage.single(local) && facts.proves(right))
                .then(|| local.clone())
        })
        .collect();
    for left in &assign.left {
        if let LValue::Local(local) = left {
            facts.locals.remove(local);
        }
    }
    for local in additions {
        facts.locals.insert(local);
    }
}

fn proves_non_nan(value: &RValue, locals: &FxHashSet<RcLocal>) -> bool {
    match value {
        RValue::Literal(Literal::Number(number)) => !number.is_nan(),
        RValue::Local(local) => locals.contains(local),
        RValue::Unary(unary) if unary.operation == UnaryOperation::Negate => {
            proves_non_nan(&unary.value, locals)
        }
        _ => false,
    }
}

/// See module docs. Walks `block`, every nested block, and every closure body.
pub fn normalize_conditions(block: &mut Block) {
    normalize_conditions_with_options(block, false);
}

pub fn normalize_conditions_with_options(block: &mut Block, assume_no_nan: bool) {
    normalize_with_style(block, assume_no_nan, true);
}

/// Normalize value/boolean semantics without introducing expression-form
/// conditionals. Existing IfExpression nodes still retain their exact semantics.
pub fn normalize_for_statement_output(block: &mut Block, assume_no_nan: bool) {
    normalize_with_style(block, assume_no_nan, false);
}

fn normalize_with_style(block: &mut Block, assume_no_nan: bool, allow_if_expressions: bool) {
    let index = WriteIndex::new(block);
    let usage = FunctionWrites::new(block, index.as_ref());
    normalize_block(block, assume_no_nan, &NonNanFacts { allow_if_expressions, ..Default::default() }, &usage);
}

fn normalize_block(
    block: &mut Block,
    assume_no_nan: bool,
    incoming_facts: &NonNanFacts,
    usage: &FunctionWrites<'_>,
) {
    let mut facts = incoming_facts.clone();
    for statement in &mut block.0 {
        normalize_in_statement(statement, assume_no_nan, &facts, usage);
        record_non_nan_assignments(statement, &mut facts, usage);
    }
}

fn normalize_in_statement(
    statement: &mut Statement,
    assume_no_nan: bool,
    facts: &NonNanFacts,
    usage: &FunctionWrites<'_>,
) {
    // Closures embedded in this statement's expressions are independent scopes;
    // `post_traverse_rvalues` stops at the `Closure` node (empty `Traverse`
    // impl), so descend into their bodies explicitly.
    normalize_closures_in_statement(statement, assume_no_nan, facts.allow_if_expressions, usage);

    // Nested statement blocks are not reached by `post_traverse_rvalues` either.
    match statement {
        Statement::If(r#if) => {
            normalize_block(&mut r#if.then_block.lock(), assume_no_nan, facts, usage);
            normalize_block(&mut r#if.else_block.lock(), assume_no_nan, facts, usage);
        }
        Statement::While(r#while) => {
            normalize_block(&mut r#while.block.lock(), assume_no_nan, facts, usage)
        }
        Statement::Repeat(repeat) => {
            normalize_block(&mut repeat.block.lock(), assume_no_nan, facts, usage)
        }
        Statement::NumericFor(numeric_for) => {
            let mut body_facts = facts.clone();
            if usage.single(&numeric_for.counter) {
                body_facts.locals.insert(numeric_for.counter.clone());
            }
            normalize_block(
                &mut numeric_for.block.lock(),
                assume_no_nan,
                &body_facts,
                usage,
            )
        }
        Statement::GenericFor(generic_for) => {
            normalize_block(&mut generic_for.block.lock(), assume_no_nan, facts, usage)
        }
        _ => {}
    }

    // Rewrite every RValue in this statement's own expressions — including the
    // if/while/repeat header condition (which is an rvalue of the statement) and
    // any IfExpression/`not` nested arbitrarily deep. Post-order guarantees
    // children are normalized before their parent, so cascades resolve in one
    // pass.
    normalize_expression_roots(statement, assume_no_nan, facts);
}

/// Keep reassociation pending while a parent will flatten the same spine anyway.
/// Other rewrites still run in their original postorder. At an operator boundary
/// (or a special ternary/boolean rule), materialize the child first so that the
/// rule sees exactly the normalized shape it saw in the original traversal.
fn normalize_expression(
    value: &mut RValue,
    assume_no_nan: bool,
    facts: &NonNanFacts,
) -> Option<BinaryOperation> {
    if let RValue::Binary(binary) = value
        && matches!(binary.operation, BinaryOperation::And | BinaryOperation::Or)
    {
        let operation = binary.operation;
        let left = normalize_expression(&mut binary.left, assume_no_nan, facts);
        let right = normalize_expression(&mut binary.right, assume_no_nan, facts);
        if left != Some(operation) {
            finish_spine(&mut binary.left, left);
        }
        if right != Some(operation) {
            finish_spine(&mut binary.right, right);
        }
        if !is_boolean_and_true_or(binary)
            && !(facts.allow_if_expressions && is_exact_inverted_ternary(binary))
        {
            return Some(operation);
        }
        // These earlier match arms do not reassociate the newly created root.
        // Finish their children, then retain that behavior and output shape.
        if left == Some(operation) {
            finish_spine(&mut binary.left, left);
        }
        if right == Some(operation) {
            finish_spine(&mut binary.right, right);
        }
    } else {
        normalize_expression_roots(value, assume_no_nan, facts);
    }
    normalize_node(value, assume_no_nan, facts);
    None
}

fn normalize_expression_roots(
    owner: &mut impl Traverse,
    assume_no_nan: bool,
    facts: &NonNanFacts,
) {
    owner.visit_lvalues_mut(&mut |lvalue| {
        normalize_expression_roots(lvalue, assume_no_nan, facts);
        true
    });
    owner.visit_rvalues_mut(&mut |value| {
        let pending = normalize_expression(value, assume_no_nan, facts);
        finish_spine(value, pending);
        true
    });
}

fn finish_spine(value: &mut RValue, operation: Option<BinaryOperation>) {
    let Some(operation) = operation else { return; };
    let RValue::Binary(binary) = std::mem::replace(value, RValue::Literal(Literal::Nil)) else {
        unreachable!("only logical binary spines are deferred");
    };
    *value = reassociate_left(binary, operation);
}

fn normalize_closures_in_statement(
    statement: &mut Statement,
    assume_no_nan: bool,
    allow_if_expressions: bool,
    usage: &FunctionWrites<'_>,
) {
    let mut functions = Vec::new();
    statement.post_traverse_rvalues(&mut |rvalue| -> Option<()> {
        if let RValue::Closure(closure) = rvalue {
            functions.push(closure.function.clone());
        }
        None
    });
    for function in functions {
        let mut function = function.lock();
        let nested_usage = usage.for_function(&function.body);
        normalize_block(&mut function.body, assume_no_nan,
            &NonNanFacts { allow_if_expressions, ..Default::default() }, &nested_usage);
    }
}

/// Apply the single-node rewrites. Children are already normalized (post-order).
fn normalize_node(rvalue: &mut RValue, assume_no_nan: bool, facts: &NonNanFacts) {
    match rvalue {
        RValue::IfExpression(_) => {
            let RValue::IfExpression(if_expr) =
                std::mem::replace(rvalue, RValue::Literal(Literal::Nil))
            else {
                unreachable!()
            };
            *rvalue = collapse_if_expression(if_expr, assume_no_nan, facts);
        }
        RValue::Unary(unary) if unary.operation == UnaryOperation::Not => {
            let RValue::Unary(unary) = std::mem::replace(rvalue, RValue::Literal(Literal::Nil))
            else {
                unreachable!()
            };
            *rvalue = normalize_not(*unary.value, assume_no_nan, facts);
        }
        RValue::Binary(binary) if is_boolean_and_true_or(binary) => {
            let RValue::Binary(binary) = std::mem::replace(rvalue, RValue::Literal(Literal::Nil))
            else {
                unreachable!()
            };
            *rvalue = collapse_boolean_and_true_or(binary);
        }
        RValue::Binary(binary) if facts.allow_if_expressions && is_exact_inverted_ternary(binary) => {
            let RValue::Binary(binary) = std::mem::replace(rvalue, RValue::Literal(Literal::Nil))
            else {
                unreachable!()
            };
            *rvalue = inverted_ternary(binary);
        }
        // Part C (§2.4) — left-reassociate a same-operator `and`/`or` spine.
        RValue::Binary(binary)
            if matches!(binary.operation, BinaryOperation::And | BinaryOperation::Or) =>
        {
            let operation = binary.operation;
            let RValue::Binary(binary) = std::mem::replace(rvalue, RValue::Literal(Literal::Nil))
            else {
                unreachable!()
            };
            *rvalue = reassociate_left(binary, operation);
        }
        _ => {}
    }
    normalize_comparison_order(rvalue);
}

/// `(X and true) or Y -> X or Y` is value-exact only when `X` is already a
/// boolean. Both forms evaluate `X` first and evaluate `Y` iff `X` is false.
fn is_boolean_and_true_or(binary: &Binary) -> bool {
    if binary.operation != BinaryOperation::Or {
        return false;
    }
    let RValue::Binary(and) = &*binary.left else {
        return false;
    };
    and.operation == BinaryOperation::And
        && matches!(&*and.right, RValue::Literal(Literal::Boolean(true)))
        && is_boolean(&and.left)
}

fn collapse_boolean_and_true_or(binary: Binary) -> RValue {
    let RValue::Binary(and) = *binary.left else {
        unreachable!()
    };
    Binary::new(*and.left, *binary.right, BinaryOperation::Or).into()
}

fn is_guaranteed_truthy(value: &RValue) -> bool {
    matches!(
        value,
        RValue::Literal(
            Literal::Boolean(true)
            | Literal::Number(_)
            | Literal::String(_)
            | Literal::Vector(..)
            | Literal::VectorD(..),
        ) | RValue::Table(_)
            | RValue::Closure(_)
    )
}

fn is_exact_inverted_ternary(binary: &Binary) -> bool {
    if binary.operation != BinaryOperation::Or {
        return false;
    }
    let RValue::Binary(and) = &*binary.left else {
        return false;
    };
    and.operation == BinaryOperation::And
        && matches!(&*and.left, RValue::Unary(unary) if unary.operation == UnaryOperation::Not)
        && is_guaranteed_truthy(&and.right)
}

fn inverted_ternary(binary: Binary) -> RValue {
    let RValue::Binary(and) = *binary.left else {
        unreachable!()
    };
    let RValue::Unary(not) = *and.left else {
        unreachable!()
    };
    IfExpression::new(*not.value, *binary.right, *and.right).into()
}

/// Part C (§2.4). Flatten the maximal contiguous same-operator (`and`/`or`)
/// spine rooted at `binary` into its operands in left-to-right evaluation order,
/// then rebuild it LEFT-leaning: `((o0 OP o1) OP o2) OP o3 ...`.
///
/// Luau parses `a or b or c` left-associatively as `(a or b) or c`, but the
/// decompiler reconstructs the spine right-leaning (`a or (b or c)`), which the
/// formatter then prints with redundant parens (`a or (b or c)`) because its
/// right-group rule parenthesizes a same-precedence right child. Rebuilding the
/// spine left-leaning matches the parse and drops those parens.
///
/// SOUNDNESS: `and`/`or` are fully associative in Lua *including* short-circuit
/// and side-effect order — `(a or b) or c` and `a or (b or c)` both evaluate
/// `a`, then `b`, then `c`, yielding the identical concrete value (the first
/// truthy operand for `or` / first falsy for `and`, else the last). This is a
/// pure structural move: it never crosses an `and`/`or` boundary (those parens
/// are semantically required), never compares (no NaN concern), and does not
/// call `reduce`/`reduce_condition`. A tree-to-vine walk rotates every same-op
/// right child, then advances left once the current right child is an operand.
/// Each advance completes one binary and each rotation adds one binary to the
/// left spine: O(nodes) work, with no auxiliary allocations or recursive stack.
/// Existing operand boxes are reused, including for already normalized spines.
fn reassociate_left(binary: Binary, operation: BinaryOperation) -> RValue {
    let mut result = RValue::Binary(binary);
    let mut cursor = &mut result;
    loop {
        let rotate = match cursor {
            RValue::Binary(node) if node.operation == operation => {
                matches!(&*node.right, RValue::Binary(right) if right.operation == operation)
            }
            _ => break,
        };
        if rotate {
            let RValue::Binary(mut parent) = std::mem::replace(cursor, Literal::Nil.into()) else {
                unreachable!()
            };
            let RValue::Binary(mut child) = std::mem::replace(&mut *parent.right, Literal::Nil.into()) else {
                unreachable!()
            };
            // (left OP (middle OP right)) -> ((left OP middle) OP right).
            // The emptied right box becomes the child's new left box.
            std::mem::swap(&mut parent.right, &mut child.left);
            *child.left = RValue::Binary(parent);
            *cursor = RValue::Binary(child);
        } else {
            let RValue::Binary(node) = cursor else { unreachable!() };
            // The former flatten/fold rebuilt every logical operator. Preserve
            // that diagnostic policy without discarding its operand storage.
            node.node_origin = Default::default();
            cursor = &mut node.left;
        }
    }
    result
}

#[cfg(test)]
fn reassociate_left_reference(binary: Binary, operation: BinaryOperation) -> RValue {
    let mut operands = Vec::new();
    collect_spine(RValue::Binary(binary), operation, &mut operands);

    let mut iter = operands.into_iter();
    // The spine always has at least two operands (it started as a `Binary`).
    let first = iter.next().expect("spine has at least one operand");
    iter.fold(first, |acc, next| Binary::new(acc, next, operation).into())
}

/// Append the operands of the maximal same-operator spine of `rvalue` to
/// `operands`, in left-to-right order. Operands that are themselves a `Binary`
/// with the SAME `operation` are recursed into (flattened); any other shape —
/// including an `and`/`or` of the *other* operator — is pushed as a single leaf.
/// Children were already normalized by the post-order walk, so this neither
/// re-normalizes them nor needs a fixpoint.
#[cfg(test)]
fn collect_spine(rvalue: RValue, operation: BinaryOperation, operands: &mut Vec<RValue>) {
    let mut pending = vec![rvalue];
    while let Some(value) = pending.pop() {
        match value {
            RValue::Binary(binary) if binary.operation == operation => {
                pending.push(*binary.right);
                pending.push(*binary.left);
            }
            other => operands.push(other),
        }
    }
}

/// Part A. Collapse an owned `IfExpression`; returns the original (rebuilt) when
/// no rule applies — e.g. `else nil`, or a non-boolean condition.
fn collapse_if_expression(
    if_expr: IfExpression,
    assume_no_nan: bool,
    facts: &NonNanFacts,
) -> RValue {
    let IfExpression {
        condition,
        then_value,
        else_value,
        ..
    } = if_expr;
    let condition = *condition;
    let then_value = *then_value;
    let else_value = *else_value;

    let then_true = is_bool_lit(&then_value, true);
    let then_false = is_bool_lit(&then_value, false);
    let else_true = is_bool_lit(&else_value, true);
    let else_false = is_bool_lit(&else_value, false);

    // `if C then false else true` -> `not C`  (unconditional; `not` booleanizes).
    if then_false && else_true {
        return normalize_not(condition, assume_no_nan, facts);
    }
    // `if C then true else false` -> `C`  (only when C is already boolean;
    // checked before the `else false` rule so we emit `C`, not `C and true`).
    if then_true && else_false && is_boolean(&condition) {
        return condition;
    }
    // `if C then V else false` -> `C and V`  (only when C is boolean).
    if else_false && is_boolean(&condition) {
        return Binary::new(condition, then_value, BinaryOperation::And).into();
    }
    // `if C then true else V` -> `C or V`  (only when C is boolean).
    if then_true && is_boolean(&condition) {
        return Binary::new(condition, else_value, BinaryOperation::Or).into();
    }

    // No rule fired: faithfully restore the ternary (covers `else nil`, a
    // non-boolean condition, the unhandled `then nil`/`then false else V`
    // shapes, etc.).
    IfExpression::new(condition, then_value, else_value).into()
}

/// Part B. Returns the value-exact, simplified form of `not inner`. `inner` is
/// already normalized.
fn normalize_not(inner: RValue, assume_no_nan: bool, facts: &NonNanFacts) -> RValue {
    match inner {
        // not (a == b) -> a ~= b ; not (a ~= b) -> a == b. Always exact:
        // `==`/`~=` are total booleans and exact complements (even for NaN).
        RValue::Binary(binary) if binary.operation == BinaryOperation::Equal => {
            Binary::new(*binary.left, *binary.right, BinaryOperation::NotEqual).into()
        }
        RValue::Binary(binary) if binary.operation == BinaryOperation::NotEqual => {
            Binary::new(*binary.left, *binary.right, BinaryOperation::Equal).into()
        }
        RValue::Binary(binary)
            if is_relational(binary.operation)
                && (assume_no_nan
                    || (facts.proves(&binary.left) && facts.proves(&binary.right))) =>
        {
            Binary::new(
                *binary.left,
                *binary.right,
                relational_complement(binary.operation),
            )
            .into()
        }
        // not true -> false, not false -> true. Exact, and avoids leaving a
        // `not true` behind when De Morgan negates a boolean-literal operand.
        RValue::Literal(Literal::Boolean(b)) => RValue::Literal(Literal::Boolean(!b)),
        // not (not X) -> X, only when X is provably boolean (else `X` would drop
        // the booleanization the double `not` performs).
        RValue::Unary(unary)
            if unary.operation == UnaryOperation::Not && is_boolean(&unary.value) =>
        {
            *unary.value
        }
        // Decide each logical subtree's readability gate in one bottom-up
        // traversal. Rechecking a leading comparator at every ancestor would
        // make a long left-associated logical spine quadratic.
        RValue::Binary(binary)
            if matches!(binary.operation, BinaryOperation::And | BinaryOperation::Or) =>
        {
            let mut value = RValue::Binary(binary);
            if !negate_if_simplifying(&mut value, assume_no_nan, facts) {
                negate_without_simplification(&mut value);
            }
            value
        }
        // Relational comparators, plain locals/fields/calls, non-boolean `not`,
        // literals: keep an explicit `not (...)`. Relational is deliberately
        // never flipped (NaN-unsafe).
        other => Unary::new(other, UnaryOperation::Not).into(),
    }
}

/// Leave refused subtrees completely intact. An accepted child proves its
/// logical parent eligible too, so it can be rewritten immediately without a
/// separate summary map or rollback. Boolean literals fold when negated but do
/// not independently trigger De Morgan: the legacy readability gate excludes
/// them, unlike equality and boolean double-negation.
fn negate_if_simplifying(value: &mut RValue, assume_no_nan: bool, facts: &NonNanFacts) -> bool {
    #[cfg(test)]
    NEGATION_GATE_VISITS.with(|visits| visits.set(visits.get() + 1));
    if let RValue::Binary(binary) = value
        && matches!(binary.operation, BinaryOperation::And | BinaryOperation::Or)
    {
        let left = negate_if_simplifying(&mut binary.left, assume_no_nan, facts);
        let right = negate_if_simplifying(&mut binary.right, assume_no_nan, facts);
        if !left && !right { return false; }
        if !left { negate_without_simplification(&mut binary.left); }
        if !right { negate_without_simplification(&mut binary.right); }
        binary.operation = if binary.operation == BinaryOperation::And { BinaryOperation::Or }
            else { BinaryOperation::And };
        // The former Binary::new had no operator-root ancestry. Keep that
        // policy while reusing both operand boxes and untouched child origins.
        binary.node_origin = Default::default();
        return true;
    }
    if !negation_simplifies(value, assume_no_nan, facts) { return false; }
    *value = normalize_not(std::mem::replace(value, Literal::Nil.into()), assume_no_nan, facts);
    true
}

/// Only the Boolean literal fold is possible after a negative readability
/// proof. In particular, keep an entire refused logical subtree under one not.
fn negate_without_simplification(value: &mut RValue) {
    *value = match std::mem::replace(value, Literal::Nil.into()) {
        RValue::Literal(Literal::Boolean(value)) => Literal::Boolean(!value).into(),
        other => Unary::new(other, UnaryOperation::Not).into(),
    };
}

#[cfg(test)]
thread_local! { static NEGATION_GATE_VISITS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) }; }

#[cfg(test)]
fn normalize_not_reference(inner: RValue, assume_no_nan: bool, facts: &NonNanFacts) -> RValue {
    match inner {
        // not (a == b) -> a ~= b ; not (a ~= b) -> a == b. Always exact:
        // `==`/`~=` are total booleans and exact complements (even for NaN).
        RValue::Binary(binary) if binary.operation == BinaryOperation::Equal => {
            Binary::new(*binary.left, *binary.right, BinaryOperation::NotEqual).into()
        }
        RValue::Binary(binary) if binary.operation == BinaryOperation::NotEqual => {
            Binary::new(*binary.left, *binary.right, BinaryOperation::Equal).into()
        }
        RValue::Binary(binary)
            if is_relational(binary.operation)
                && (assume_no_nan
                    || (facts.proves(&binary.left) && facts.proves(&binary.right))) =>
        {
            Binary::new(
                *binary.left,
                *binary.right,
                relational_complement(binary.operation),
            )
            .into()
        }
        // not true -> false, not false -> true. Exact, and avoids leaving a
        // `not true` behind when De Morgan negates a boolean-literal operand.
        RValue::Literal(Literal::Boolean(b)) => RValue::Literal(Literal::Boolean(!b)),
        // not (not X) -> X, only when X is provably boolean (else `X` would drop
        // the booleanization the double `not` performs).
        RValue::Unary(unary)
            if unary.operation == UnaryOperation::Not && is_boolean(&unary.value) =>
        {
            *unary.value
        }
        // De Morgan, gated on net simplification (readability only — the identity
        // is exact regardless): `not (a and b)` -> `not a or not b`, etc. The
        // operand negations recurse through `normalize_not_reference`, so a `not X` operand
        // is kept value-safe (NOT stripped via `negate`).
        RValue::Binary(binary)
            if matches!(binary.operation, BinaryOperation::And | BinaryOperation::Or)
                && (negation_simplifies(&binary.left, assume_no_nan, facts)
                    || negation_simplifies(&binary.right, assume_no_nan, facts)) =>
        {
            let flipped = if binary.operation == BinaryOperation::And {
                BinaryOperation::Or
            } else {
                BinaryOperation::And
            };
            let left = normalize_not_reference(*binary.left, assume_no_nan, facts);
            let right = normalize_not_reference(*binary.right, assume_no_nan, facts);
            Binary::new(left, right, flipped).into()
        }
        // Relational comparators, plain locals/fields/calls, non-boolean `not`,
        // literals: keep an explicit `not (...)`. Relational is deliberately
        // never flipped (NaN-unsafe).
        other => Unary::new(other, UnaryOperation::Not).into(),
    }
}


/// Readability gate for De Morgan: would negating `x` collapse it (flip a `==`,
/// strip a boolean double-`not`) rather than just wrap it in a fresh `not`? This
/// keeps `not (p and p.Parent)` (plain guard) untouched while expanding
/// `not (a == 1 and b == 2)`.
fn negation_simplifies(x: &RValue, assume_no_nan: bool, facts: &NonNanFacts) -> bool {
    #[cfg(test)]
    NEGATION_GATE_VISITS.with(|visits| visits.set(visits.get() + 1));
    match x {
        RValue::Unary(unary) if unary.operation == UnaryOperation::Not => is_boolean(&unary.value),
        RValue::Binary(binary)
            if matches!(
                binary.operation,
                BinaryOperation::Equal | BinaryOperation::NotEqual
            ) =>
        {
            true
        }
        RValue::Binary(binary)
            if matches!(binary.operation, BinaryOperation::And | BinaryOperation::Or) =>
        {
            negation_simplifies(&binary.left, assume_no_nan, facts)
                || negation_simplifies(&binary.right, assume_no_nan, facts)
        }
        RValue::Binary(binary) if is_relational(binary.operation) => {
            assume_no_nan || (facts.proves(&binary.left) && facts.proves(&binary.right))
        }
        _ => false,
    }
}

fn is_relational(operation: BinaryOperation) -> bool {
    matches!(
        operation,
        BinaryOperation::LessThan
            | BinaryOperation::LessThanOrEqual
            | BinaryOperation::GreaterThan
            | BinaryOperation::GreaterThanOrEqual
    )
}

fn relational_complement(operation: BinaryOperation) -> BinaryOperation {
    match operation {
        BinaryOperation::LessThan => BinaryOperation::GreaterThanOrEqual,
        BinaryOperation::LessThanOrEqual => BinaryOperation::GreaterThan,
        BinaryOperation::GreaterThan => BinaryOperation::LessThanOrEqual,
        BinaryOperation::GreaterThanOrEqual => BinaryOperation::LessThan,
        _ => unreachable!("relational_complement requires a relational operator"),
    }
}

fn swapped_comparison(operation: BinaryOperation) -> Option<BinaryOperation> {
    Some(match operation {
        BinaryOperation::Equal | BinaryOperation::NotEqual => operation,
        BinaryOperation::LessThan => BinaryOperation::GreaterThan,
        BinaryOperation::LessThanOrEqual => BinaryOperation::GreaterThanOrEqual,
        BinaryOperation::GreaterThan => BinaryOperation::LessThan,
        BinaryOperation::GreaterThanOrEqual => BinaryOperation::LessThanOrEqual,
        _ => return None,
    })
}

/// Put a literal on the right (`5 < x` -> `x > 5`). This is an operator-level
/// identity, including NaN behavior; it does not complement a predicate.
fn normalize_comparison_order(value: &mut RValue) {
    let RValue::Binary(binary) = value else {
        return;
    };
    if !matches!(&*binary.left, RValue::Literal(_)) || matches!(&*binary.right, RValue::Literal(_))
    {
        return;
    }
    let Some(operation) = swapped_comparison(binary.operation) else {
        return;
    };
    std::mem::swap(&mut binary.left, &mut binary.right);
    binary.operation = operation;
}

fn is_bool_lit(value: &RValue, expected: bool) -> bool {
    matches!(value, RValue::Literal(Literal::Boolean(b)) if *b == expected)
}

