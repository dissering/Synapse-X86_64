//! Synthesize a finite numeric loop from an exact ordered accumulation.
//! This is equivalence-based presentation, not evidence of a unique source loop.

use rustc_hash::FxHashMap;

use crate::inline_temps::{collect_closures_in_statement, collect_usage, Usage};
use crate::{
    Assign, Binary, BinaryOperation, Block, Comment, LValue, Literal, Local, NumericFor, RValue,
    RcLocal, Return, Statement, Traverse,
};

const MIN_ITERATIONS: usize = 4;
const MAX_ITERATIONS: usize = 8;
const MAX_LOOPS: usize = 64;
pub(crate) const MARKER: &str = "equivalent fixed-count loop synthesized; original loop unknown";

#[derive(Clone)]
struct Term {
    value: RcLocal,
    index_on_left: bool,
}

struct Candidate {
    consumed: usize,
    result: Option<RcLocal>,
    term: Term,
    iterations: usize,
    returns: bool,
}

pub fn reroll_arithmetic(body: &mut Block) {
    // The later arithmetic de-inliner has stronger source evidence: retain its
    // patterns and their possible sites instead of hiding them inside loops.
    // A module-wide shape veto deliberately over-refuses outside lexical scope.
    let mut protected = [false; MAX_ITERATIONS + 1];
    crate::deinline::each_closure_decl(&body.0, &mut |_, function| {
        if let Some(pattern) = crate::expr_deinline::arithmetic::pattern(&function.lock()) {
            protect_expressions(&pattern, &mut protected);
        }
    });
    let usage = collect_usage(body);
    let mut remaining = MAX_LOOPS;
    walk(body, &usage, &protected, &mut remaining);
}

fn protect_expressions(value: &RValue, protected: &mut [bool; MAX_ITERATIONS + 1]) {
    if let Some((_, count)) = expression(value) {
        protected[count] = true;
    }
    value.visit_rvalues(&mut |child| {
        protect_expressions(child, protected);
        true
    });
}

fn walk(
    body: &mut Block,
    usage: &FxHashMap<RcLocal, Usage>,
    protected: &[bool; MAX_ITERATIONS + 1],
    remaining: &mut usize,
) {
    for statement in &mut body.0 {
        let mut closures = Vec::new();
        collect_closures_in_statement(statement, &mut |c| closures.push(c.function.clone()));
        for closure in closures {
            walk(&mut closure.lock().body, usage, protected, remaining);
        }
        match statement {
            Statement::If(s) => {
                walk(&mut s.then_block.lock(), usage, protected, remaining);
                walk(&mut s.else_block.lock(), usage, protected, remaining);
            }
            Statement::While(s) => walk(&mut s.block.lock(), usage, protected, remaining),
            Statement::Repeat(s) => walk(&mut s.block.lock(), usage, protected, remaining),
            Statement::NumericFor(s) => walk(&mut s.block.lock(), usage, protected, remaining),
            Statement::GenericFor(s) => walk(&mut s.block.lock(), usage, protected, remaining),
            _ => {}
        }
    }
    let mut index = 0;
    while index < body.0.len() && *remaining != 0 {
        let candidate = candidate(&body.0[index..], usage);
        if let Some(candidate) = candidate.filter(|c| !protected[c.iterations]) {
            let consumed = candidate.consumed;
            let replacement = emit(candidate);
            let count = replacement.len();
            body.0.splice(index..index + consumed, replacement);
            index += count;
            *remaining -= 1;
            crate::telemetry::count("synthesized_loops", 1);
        } else {
            index += 1;
        }
    }
}

fn declaration(statement: &Statement) -> Option<(&RcLocal, &RValue)> {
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

fn private_once(local: &RcLocal, usage: &FxHashMap<RcLocal, Usage>) -> bool {
    usage
        .get(local)
        .is_some_and(|u| u.writes == 1 && !u.captured)
}

fn zero(value: &RValue) -> bool {
    matches!(value, RValue::Literal(Literal::Number(n)) if n.to_bits() == 0.0f64.to_bits())
}

fn term(value: &RValue, index: usize) -> Option<Term> {
    let RValue::Binary(binary) = value else {
        return None;
    };
    if binary.operation != BinaryOperation::Mul {
        return None;
    }
    let expected = (index as f64).to_bits();
    match (&*binary.left, &*binary.right) {
        (RValue::Local(value), RValue::Literal(Literal::Number(n))) if n.to_bits() == expected => {
            Some(Term {
                value: value.clone(),
                index_on_left: false,
            })
        }
        (RValue::Literal(Literal::Number(n)), RValue::Local(value)) if n.to_bits() == expected => {
            Some(Term {
                value: value.clone(),
                index_on_left: true,
            })
        }
        _ => None,
    }
}

fn same_term(a: &Term, b: &Term) -> bool {
    a.value == b.value && a.index_on_left == b.index_on_left
}

fn expression(value: &RValue) -> Option<(Term, usize)> {
    let mut terms = Vec::new();
    let mut cursor = value;
    while let RValue::Binary(binary) = cursor {
        if binary.operation != BinaryOperation::Add || terms.len() == MAX_ITERATIONS {
            return None;
        }
        terms.push(&*binary.right);
        cursor = &binary.left;
    }
    if !zero(cursor) || terms.len() < MIN_ITERATIONS {
        return None;
    }
    terms.reverse();
    let first = term(terms[0], 1)?;
    for (index, value) in terms.iter().enumerate().skip(1) {
        if !same_term(&first, &term(value, index + 1)?) {
            return None;
        }
    }
    Some((first, terms.len()))
}

fn candidate(stmts: &[Statement], usage: &FxHashMap<RcLocal, Usage>) -> Option<Candidate> {
    if let Statement::Return(ret) = &stmts[0] {
        if ret.values.len() != 1 {
            return None;
        }
        let (term, iterations) = expression(&ret.values[0])?;
        return Some(Candidate {
            consumed: 1,
            result: None,
            term,
            iterations,
            returns: true,
        });
    }
    let (first, value) = declaration(&stmts[0])?;
    if !private_once(first, usage) {
        return None;
    }
    if let Some((term, iterations)) = expression(value) {
        if term.value == *first {
            return None;
        }
        return Some(Candidate {
            consumed: 1,
            result: Some(first.clone()),
            term,
            iterations,
            returns: false,
        });
    }
    if !zero(value) {
        return None;
    }
    let mut previous = first;
    let mut locals = vec![first];
    let mut matched_term = None;
    let mut iterations = 0;
    for statement in stmts.iter().skip(1) {
        let Some((local, value)) = declaration(statement) else {
            break;
        };
        let RValue::Binary(binary) = value else {
            break;
        };
        if binary.operation != BinaryOperation::Add
            || !matches!(&*binary.left, RValue::Local(l) if l == previous)
        {
            break;
        }
        if iterations == MAX_ITERATIONS
            || !private_once(local, usage)
            || usage.get(previous)?.reads != 1
            || locals.contains(&local)
        {
            return None;
        }
        let current = term(&binary.right, iterations + 1)?;
        if matched_term
            .as_ref()
            .is_some_and(|first| !same_term(first, &current))
        {
            return None;
        }
        matched_term = Some(current);
        previous = local;
        locals.push(local);
        iterations += 1;
    }
    if iterations < MIN_ITERATIONS {
        return None;
    }
    let matched_term = matched_term?;
    if locals.contains(&&matched_term.value) {
        return None;
    }
    // Do not erase intentionally distinct source names. Unrolled updates of one
    // debug binding share its spelling; absent names supply no stronger evidence.
    let final_names: Vec<String> = previous.0.lock().2.iter().map(|b| b.name.clone()).collect();
    for local in &locals[..locals.len() - 1] {
        let names = &local.0.lock().2;
        if names.iter().any(|binding| {
            final_names.is_empty() || final_names.iter().any(|name| *name != binding.name)
        }) {
            return None;
        }
    }
    Some(Candidate {
        consumed: iterations + 1,
        result: Some(previous.clone()),
        term: matched_term,
        iterations,
        returns: false,
    })
}

fn emit(candidate: Candidate) -> Vec<Statement> {
    let result_local = candidate
        .result
        .unwrap_or_else(|| RcLocal::new(Local::default()));
    let counter = RcLocal::new(Local::default());
    let index = RValue::Local(counter.clone());
    let value = RValue::Local(candidate.term.value);
    let (left, right) = if candidate.term.index_on_left {
        (index, value)
    } else {
        (value, index)
    };
    let product = Binary::new(left, right, BinaryOperation::Mul).into();
    let update = Assign::new(
        vec![LValue::Local(result_local.clone())],
        vec![Binary::new(
            RValue::Local(result_local.clone()),
            product,
            BinaryOperation::Add,
        )
        .into()],
    );
    let mut declaration = Assign::new(
        vec![LValue::Local(result_local.clone())],
        vec![Literal::Number(0.0).into()],
    );
    declaration.prefix = true;
    let mut result = vec![
        Comment::new(MARKER.to_string()).into(),
        declaration.into(),
        NumericFor::new(
            Literal::Number(1.0).into(),
            Literal::Number(candidate.iterations as f64).into(),
            Literal::Number(1.0).into(),
            counter,
            Block(vec![update.into()]),
        )
        .into(),
    ];
    if candidate.returns {
        result.push(Return::new(vec![RValue::Local(result_local)]).into());
    }
    result
}

