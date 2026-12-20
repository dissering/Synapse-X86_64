//! Luau's constant folding, for copies of helpers whose arguments the
//! compiler folded (plan E2).
//!
//! Luau `-O2` inlines a call with a constant argument by binding the
//! parameter to the constant and folding what the body computes from it:
//! `frames(13)` for `local function frames(n) return n / 60 end` leaves the
//! single constant `0.21666666666666667`, `fade(part, 0.5)` leaves `1 - k`
//! as `0.5`. To rebuild such a call the de-inliner solves for the argument
//! and then *proves* it: [`evaluate`] computes what the helper's code gives
//! for that argument, exactly as the compiler folds constants
//! (`Compiler/src/ConstantFolding.cpp` of the pinned luau-compile, release
//! 736), and the rebuilt call stands only where that value is the site's
//! constant bit for bit.
//!
//! The rules are the compiler's, minus everything that could differ when the
//! rebuilt call runs:
//! - numbers: `+ - * /` (IEEE double), `//` as `floor(a / b)`, `%` as
//!   `a - floor(a / b) * b` (only where `floor(a / b) * b` is exact, so a
//!   fused multiply-add in the VM gives the same), unary minus; `^` is
//!   refused (`pow` may differ between the compiler's and the VM's libm);
//! - strings: `..` of two strings up to 4096 bytes in all, `#` of a string;
//! - `==`/`~=` as `constantsEqual` (`0 == -0`, NaN equal to nothing), `<`,
//!   `<=`, `>`, `>=` on numbers only, `not`, `and`/`or` decided by a
//!   constant left side, `if`-expressions decided by a constant condition;
//! - calls only of pure local helpers ([`PureHelpers`]), which the compiler
//!   inlines and folds the same way. A builtin call is never folded: the
//!   compiler folds some (`math.floor(1.5)`), but the rebuilt call would
//!   call the library at run time, which a script may have replaced.
//!
//! Vector literals use their recorded float precision, with componentwise
//! arithmetic and XYZ access only. Constructors and vector library calls are
//! never evaluated. The compiler's implicit fourth-component gate still applies.
//! Integers (`LBC_CONSTANT_INTEGER`), tables, globals and any other
//! expression are unknown, and so is a NaN: its payload is the hardware's.

use rustc_hash::FxHashMap;

use crate::{Binary, BinaryOperation, Literal, RValue, RcLocal, Select, Statement, Traverse, UnaryOperation};

/// Luau's `kConstantFoldStringLimit`: the longest string `..` folds to.
pub(crate) const STRING_LIMIT: usize = 4096;

/// How deep calls of pure helpers inside one another are followed.
const CALL_DEPTH: usize = 16;

/// A constant the compiler folds: `Constant::Type_Nil`, `Type_Boolean`,
/// `Type_Number` (never NaN here) and `Type_String`.
#[derive(Clone, Debug)]
pub(crate) enum Value {
    Nil,
    Boolean(bool),
    Number(f64),
    String(Vec<u8>),
    Vector { components: [f64; 3], double: bool },
}

impl Value {
    /// The constant `literal` is, if the evaluator knows its kind.
    pub(crate) fn of(literal: &Literal) -> Option<Value> {
        match literal {
            Literal::Nil => Some(Value::Nil),
            Literal::Boolean(value) => Some(Value::Boolean(*value)),
            Literal::Number(value) => Value::number(*value),
            Literal::String(value) => Some(Value::String(value.clone())),
            Literal::Vector(x, y, z) => Value::vector([*x as f64, *y as f64, *z as f64], false),
            Literal::VectorD(x, y, z) => Value::vector([*x, *y, *z], true),
            Literal::Integer(_) => None,
        }
    }

    /// A number, unless it is NaN, whose payload no rule here pins.
    fn number(value: f64) -> Option<Value> {
        (!value.is_nan()).then_some(Value::Number(value))
    }

    fn vector(components: [f64; 3], double: bool) -> Option<Value> {
        components.iter().all(|value| !value.is_nan()).then_some(Value::Vector { components, double })
    }

    /// The literal writing this constant.
    pub(crate) fn literal(&self) -> Literal {
        match self {
            Value::Nil => Literal::Nil,
            Value::Boolean(value) => Literal::Boolean(*value),
            Value::Number(value) => Literal::Number(*value),
            Value::String(value) => Literal::String(value.clone()),
            Value::Vector { components: [x, y, z], double: true } => Literal::VectorD(*x, *y, *z),
            Value::Vector { components: [x, y, z], double: false } => Literal::Vector(*x as f32, *y as f32, *z as f32),
        }
    }

    /// `Constant::isTruthful`.
    fn truthy(&self) -> bool {
        !matches!(self, Value::Nil | Value::Boolean(false))
    }

    /// The same constant bit for bit: `-0` is not `0`.
    pub(crate) fn same(&self, other: &Value) -> bool {
        match (self, other) {
            (Value::Nil, Value::Nil) => true,
            (Value::Boolean(a), Value::Boolean(b)) => a == b,
            (Value::Number(a), Value::Number(b)) => a.to_bits() == b.to_bits(),
            (Value::String(a), Value::String(b)) => a == b,
            (Value::Vector { components: a, double: ad }, Value::Vector { components: b, double: bd }) =>
                ad == bd && a.iter().zip(b).all(|(a, b)| a.to_bits() == b.to_bits()),
            _ => false,
        }
    }
}

/// Luau's `constantsEqual`: what `==` folds to.
fn constants_equal(left: &Value, right: &Value) -> Option<bool> {
    Some(match (left, right) {
        (Value::Nil, Value::Nil) => true,
        (Value::Boolean(a), Value::Boolean(b)) => a == b,
        (Value::Number(a), Value::Number(b)) => a == b,
        (Value::String(a), Value::String(b)) => a == b,
        (Value::Vector { components: a, double: ad }, Value::Vector { components: b, double: bd }) => {
            if ad != bd { return None; }
            a == b
        }
        _ => false,
    })
}

/// A local function whose whole body is `return V`, `V` computed from its
/// parameters by folding rules only: a call of it with constant arguments
/// is the constant [`evaluate`] gives, here and when the call runs.
#[derive(Clone, Debug)]
pub(crate) struct PureHelper {
    pub(crate) params: Vec<RcLocal>,
    pub(crate) value: RValue,
    /// Its bytecode prototype.
    pub(crate) proto: Option<usize>,
}

/// The pure helpers of a module, by binder (each assigned only by its
/// declaration).
#[derive(Default, Debug)]
pub(crate) struct PureHelpers(FxHashMap<RcLocal, PureHelper>);

impl PureHelpers {
    /// The pure helpers among `declarations` (`local f = function ... end`
    /// with the binder's write count in `write_counts`): a non-variadic
    /// function with parameters whose body is one `return V`, `V`
    /// [`foldable`] over its parameters and the pure helpers it calls.
    pub(crate) fn of(
        declarations: &[(RcLocal, triomphe::Arc<parking_lot::Mutex<crate::Function>>)],
        write_counts: &FxHashMap<RcLocal, usize>,
    ) -> PureHelpers {
        let mut candidates: Vec<(RcLocal, PureHelper)> = Vec::new();
        for (binder, function) in declarations {
            if write_counts.get(binder).copied() != Some(1) {
                continue;
            }
            let function = function.lock();
            if function.is_variadic || function.parameters.is_empty() {
                continue;
            }
            let mut statements = function.body.0.iter().filter(|statement| !matches!(statement, Statement::Empty(_)));
            let (Some(Statement::Return(ret)), None) = (statements.next(), statements.next()) else { continue };
            let [value] = ret.values.as_slice() else { continue };
            candidates.push((
                binder.clone(),
                PureHelper { params: function.parameters.clone(), value: value.clone(), proto: function.bytecode_proto_id },
            ));
        }
        // A helper calling another one is pure once that one is.
        let mut pure = PureHelpers::default();
        loop {
            let before = pure.0.len();
            for (binder, helper) in &candidates {
                if !pure.0.contains_key(binder) && foldable(&helper.value, &|local| helper.params.contains(local), &pure) {
                    pure.0.insert(binder.clone(), helper.clone());
                }
            }
            if pure.0.len() == before {
                return pure;
            }
        }
    }

    pub(crate) fn get(&self, binder: &RcLocal) -> Option<&PureHelper> {
        self.0.get(binder)
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = (&RcLocal, &PureHelper)> {
        self.0.iter()
    }
}

/// Whether `value` is made only of what [`evaluate`] folds: literals it
/// knows, locals `is_param` admits, operators, `if`-expressions, `math.pow`
/// and calls of pure helpers with as many arguments as parameters.
pub(crate) fn foldable(value: &RValue, is_param: &dyn Fn(&RcLocal) -> bool, helpers: &PureHelpers) -> bool {
    match value {
        RValue::Literal(literal) => Value::of(literal).is_some(),
        RValue::Local(local) => is_param(local),
        RValue::Unary(unary) => foldable(&unary.value, is_param, helpers),
        RValue::Index(index) => vector_component(&index.right).is_some() && foldable(&index.left, is_param, helpers),
        RValue::Binary(binary) => foldable(&binary.left, is_param, helpers) && foldable(&binary.right, is_param, helpers),
        RValue::IfExpression(select) => {
            foldable(&select.condition, is_param, helpers)
                && foldable(&select.then_value, is_param, helpers)
                && foldable(&select.else_value, is_param, helpers)
        }
        RValue::Call(call) | RValue::Select(Select::Call(call)) => {
            (math_pow(call).is_some()
                || matches!(call.value.as_ref(), RValue::Local(callee)
                    if helpers.get(callee).is_some_and(|helper| helper.params.len() == call.arguments.len())))
                && call.arguments.iter().all(|argument| foldable(argument, is_param, helpers))
        }
        _ => false,
    }
}

/// Whether a de-inliner's specialization folds `call` where its arguments
/// are constants, as Luau did in the copy: a copy matched there holds the
/// constant, never the call (`preserve_builtin_calls`).
pub(crate) fn specialization_folds(call: &crate::Call) -> bool {
    math_pow(call).is_some()
}

/// `math.pow(a, b)` as `a ^ b`, which the compiler folds alike; never with
/// a parenthesized callee, which it neither folds nor fast-calls.
fn math_pow(call: &crate::Call) -> Option<RValue> {
    if call.group_callee {
        return None;
    }
    let RValue::Index(callee) = call.value.as_ref() else { return None };
    let (RValue::Global(library), RValue::Literal(Literal::String(member)), [base, exponent]) =
        (callee.left.as_ref(), callee.right.as_ref(), call.arguments.as_slice())
    else {
        return None;
    };
    (library.0.as_slice() == b"math" && member.as_slice() == b"pow")
        .then(|| Binary::new(base.clone(), exponent.clone(), BinaryOperation::Pow).into())
}

/// The constant the compiler folds `value` to, the locals read through
/// `env`; `None` where it folds to no constant or the rules here refuse.
pub(crate) fn evaluate(value: &RValue, env: &dyn Fn(&RcLocal) -> Option<Value>, helpers: &PureHelpers) -> Option<Value> {
    evaluate_at(value, env, helpers, 0)
}

fn evaluate_at(value: &RValue, env: &dyn Fn(&RcLocal) -> Option<Value>, helpers: &PureHelpers, depth: usize) -> Option<Value> {
    match value {
        RValue::Literal(literal) => Value::of(literal),
        RValue::Local(local) => env(local),
        RValue::Index(index) => {
            let component = vector_component(&index.right)?;
            let Value::Vector { components, .. } = evaluate_at(&index.left, env, helpers, depth)? else { return None; };
            Value::number(components[component])
        }
        RValue::Unary(unary) => fold_unary(unary.operation, &evaluate_at(&unary.value, env, helpers, depth)?),
        RValue::Binary(binary) => {
            let left = evaluate_at(&binary.left, env, helpers, depth)?;
            match binary.operation {
                // `la.isTruthful() ? ra : la`, whatever the right side is.
                BinaryOperation::And if !left.truthy() => Some(left),
                BinaryOperation::Or if left.truthy() => Some(left),
                BinaryOperation::And | BinaryOperation::Or => evaluate_at(&binary.right, env, helpers, depth),
                operation => fold_binary(operation, &left, &evaluate_at(&binary.right, env, helpers, depth)?),
            }
        }
        RValue::IfExpression(select) => {
            if evaluate_at(&select.condition, env, helpers, depth)?.truthy() {
                evaluate_at(&select.then_value, env, helpers, depth)
            } else {
                evaluate_at(&select.else_value, env, helpers, depth)
            }
        }
        RValue::Call(call) | RValue::Select(Select::Call(call)) => {
            if let Some(power) = math_pow(call) {
                return evaluate_at(&power, env, helpers, depth);
            }
            let RValue::Local(callee) = call.value.as_ref() else { return None };
            let helper = helpers.get(callee)?;
            if depth >= CALL_DEPTH || helper.params.len() != call.arguments.len() {
                return None;
            }
            let arguments = call
                .arguments
                .iter()
                .map(|argument| evaluate_at(argument, env, helpers, depth))
                .collect::<Option<Vec<Value>>>()?;
            let inner = |local: &RcLocal| helper.params.iter().position(|param| param == local).map(|at| arguments[at].clone());
            evaluate_at(&helper.value, &inner, helpers, depth + 1)
        }
        _ => None,
    }
}

/// `foldUnary`.
fn fold_unary(operation: UnaryOperation, value: &Value) -> Option<Value> {
    match (operation, value) {
        (UnaryOperation::Not, value) => Some(Value::Boolean(!value.truthy())),
        (UnaryOperation::Negate, Value::Number(value)) => Value::number(-value),
        (UnaryOperation::Negate, Value::Vector { components, double }) => Value::vector(components.map(|x| -x), *double),
        (UnaryOperation::Length, Value::String(value)) => Value::number(value.len() as f64),
        _ => None,
    }
}

/// `foldBinary`, `and`/`or` aside ([`evaluate_at`]).
fn fold_binary(operation: BinaryOperation, left: &Value, right: &Value) -> Option<Value> {
    use BinaryOperation::*;
    match (operation, left, right) {
        (Equal, left, right) => constants_equal(left, right).map(Value::Boolean),
        (NotEqual, left, right) => constants_equal(left, right).map(|equal| Value::Boolean(!equal)),
        (Add | Sub | Mul, Value::Vector { components: a, double: ad }, Value::Vector { components: b, double: bd })
            if ad == bd => vector_arithmetic(operation, *a, *b, *ad),
        (Mul | Div, Value::Vector { components, double }, Value::Number(scalar)) => {
            // In a three-component constant W=0. Luau refuses a fold whose
            // fourth component would become NaN/inf in a four-wide VM.
            let scalar = if *double { *scalar } else { (*scalar as f32) as f64 };
            let w = if operation == Mul { 0.0 * scalar } else { 0.0 / scalar };
            if w != 0.0 { return None; }
            vector_arithmetic(operation, *components, [scalar; 3], *double)
        }
        (Mul, Value::Number(_), Value::Vector { .. }) => fold_binary(Mul, right, left),
        (Concat, Value::String(a), Value::String(b)) if a.len() + b.len() <= STRING_LIMIT => {
            Some(Value::String([a.as_slice(), b.as_slice()].concat()))
        }
        (operation, Value::Number(a), Value::Number(b)) => {
            let (a, b) = (*a, *b);
            match operation {
                Add => Value::number(a + b),
                Sub => Value::number(a - b),
                Mul => Value::number(a * b),
                Div => Value::number(a / b),
                IDiv => Value::number((a / b).floor()),
                Mod => {
                    // `a - floor(a / b) * b`: the product must be exact, or
                    // a VM contracting it into a fused multiply-add would
                    // round once where the compiler rounded twice.
                    let quotient = (a / b).floor();
                    let product = quotient * b;
                    (quotient.mul_add(b, -product) == 0.0).then_some(())?;
                    Value::number(a - product)
                }
                LessThan => Some(Value::Boolean(a < b)),
                LessThanOrEqual => Some(Value::Boolean(a <= b)),
                GreaterThan => Some(Value::Boolean(a > b)),
                GreaterThanOrEqual => Some(Value::Boolean(a >= b)),
                // `pow` is the C library's, which may differ, but not where
                // the result is an integer power of an integer it represents:
                // any `pow` within an ulp gives that exactly.
                Pow => {
                    if a.fract() != 0.0 || b.fract() != 0.0 || !(0.0..=64.0).contains(&b) {
                        return None;
                    }
                    let exact = (0..b as u32).try_fold(1.0f64, |power, _| Some(power * a).filter(|next| next.abs() < 9007199254740992.0))?;
                    Value::number(exact)
                }
                Concat | Equal | NotEqual | And | Or => None,
            }
        }
        _ => None,
    }
}

fn vector_component(value: &RValue) -> Option<usize> {
    let RValue::Literal(Literal::String(key)) = value else { return None; };
    match key.as_slice() { b"x" | b"X" => Some(0), b"y" | b"Y" => Some(1), b"z" | b"Z" => Some(2), _ => None }
}

fn vector_arithmetic(operation: BinaryOperation, a: [f64; 3], b: [f64; 3], double: bool) -> Option<Value> {
    use BinaryOperation::*;
    let mut result = [0.0; 3];
    for i in 0..3 {
        result[i] = if double {
            match operation { Add => a[i] + b[i], Sub => a[i] - b[i], Mul => a[i] * b[i], Div => a[i] / b[i], _ => return None }
        } else {
            let (a, b) = (a[i] as f32, b[i] as f32);
            (match operation { Add => a + b, Sub => a - b, Mul => a * b, Div => a / b, _ => return None }) as f64
        };
    }
    Value::vector(result, double)
}

/// How many times `value` reads `local` (function bodies aside).
pub(crate) fn reads(value: &RValue, local: &RcLocal) -> usize {
    match value {
        RValue::Local(read) => usize::from(read == local),
        RValue::Closure(_) => 0,
        _ => {
            let mut count = 0;
            value.visit_rvalues(&mut |child| {
                count += reads(child, local);
                true
            });
            count
        }
    }
}

/// The value of `unknown` that makes `value` fold to `goal` bit for bit,
/// the other locals read through `env`: `None` where none is found.
///
/// `unknown` must be read once. Inverting the operations on the way to it
/// (`n / 60 = v` gives `n = v * 60`, through the calls of pure helpers too)
/// proposes a value; around it, the shortest decimals first (integers
/// among them), and never more than 17 significant digits, the first one
/// [`evaluate`] proves is the argument. An operation with no inverse
/// (`//`, `%`, comparisons) proposes nothing.
pub(crate) fn solve(
    value: &RValue,
    goal: &Value,
    unknown: &RcLocal,
    env: &dyn Fn(&RcLocal) -> Option<Value>,
    helpers: &PureHelpers,
) -> Option<Value> {
    if reads(value, unknown) != 1 {
        return None;
    }
    let proposed = invert(value, goal.clone(), unknown, env, helpers, 0)?;
    let proves = |candidate: &Value| {
        let with = |local: &RcLocal| if local == unknown { Some(candidate.clone()) } else { env(local) };
        evaluate(value, &with, helpers).is_some_and(|folded| folded.same(goal))
    };
    match proposed {
        Value::Number(seed) => shortest_numbers(seed).map(Value::Number).find(proves),
        other => proves(&other).then_some(other),
    }
}

/// The value `unknown` must have for `value` to be `goal`, by exact
/// inversion of each operation on the path to its one read.
fn invert(
    value: &RValue,
    goal: Value,
    unknown: &RcLocal,
    env: &dyn Fn(&RcLocal) -> Option<Value>,
    helpers: &PureHelpers,
    depth: usize,
) -> Option<Value> {
    use BinaryOperation::*;
    match value {
        RValue::Local(local) if local == unknown => Some(goal),
        RValue::Unary(unary) if unary.operation == UnaryOperation::Negate => {
            invert(&unary.value, fold_unary(UnaryOperation::Negate, &goal)?, unknown, env, helpers, depth)
        }
        RValue::Binary(binary) => {
            let in_left = reads(&binary.left, unknown) > 0;
            let (known, inner) = if in_left { (&binary.right, &binary.left) } else { (&binary.left, &binary.right) };
            let known = evaluate(known, env, helpers)?;
            let proposed = match (binary.operation, &known, &goal) {
                // `p or k`: a truthy `p` is the value itself; `k` stands for
                // a falsy one, taken as left out (`value or 8` as `8`).
                (Or, _, _) if in_left => {
                    if goal.same(&known) {
                        Value::Nil
                    } else if goal.truthy() {
                        goal.clone()
                    } else {
                        return None;
                    }
                }
                (Add, Value::Number(k), Value::Number(g)) => Value::Number(g - k),
                (Sub, Value::Number(k), Value::Number(g)) => Value::Number(if in_left { g + k } else { k - g }),
                (Mul, Value::Number(k), Value::Number(g)) if *k != 0.0 => Value::Number(g / k),
                // A proposal only: the proof folds it back exactly.
                (Pow, Value::Number(k), Value::Number(g)) if *g > 0.0 => {
                    Value::Number(if in_left { g.powf(1.0 / k) } else { g.ln() / k.ln() }.round())
                }
                (Div, Value::Number(k), Value::Number(g)) => Value::Number(if in_left { g * k } else { k / g }),
                (Concat, Value::String(k), Value::String(g)) => {
                    let rest = if in_left { g.strip_suffix(k.as_slice()) } else { g.strip_prefix(k.as_slice()) };
                    Value::String(rest?.to_vec())
                }
                (Add | Sub | Mul, Value::Vector { components: k, double: kd }, Value::Vector { components: g, double: gd }) if kd == gd => {
                    match binary.operation {
                        Add => vector_arithmetic(Sub, *g, *k, *gd)?,
                        Sub if in_left => vector_arithmetic(Add, *g, *k, *gd)?,
                        Sub => vector_arithmetic(Sub, *k, *g, *gd)?,
                        Mul if k.iter().all(|k| *k != 0.0) => vector_arithmetic(Div, *g, *k, *gd)?,
                        _ => return None,
                    }
                }
                (Mul | Div, Value::Number(k), Value::Vector { components: g, double }) => {
                    let k = if *double { *k } else { (*k as f32) as f64 };
                    match binary.operation {
                        Mul if k != 0.0 => vector_arithmetic(Div, *g, [k; 3], *double)?,
                        Div if in_left => vector_arithmetic(Mul, *g, [k; 3], *double)?,
                        _ => return None,
                    }
                }
                _ => return None,
            };
            invert(inner, proposed, unknown, env, helpers, depth)
        }
        RValue::Call(call) | RValue::Select(Select::Call(call)) => {
            if let Some(power) = math_pow(call) {
                return invert(&power, goal, unknown, env, helpers, depth);
            }
            let RValue::Local(callee) = call.value.as_ref() else { return None };
            let helper = helpers.get(callee)?;
            if depth >= CALL_DEPTH || helper.params.len() != call.arguments.len() {
                return None;
            }
            let at = call.arguments.iter().position(|argument| reads(argument, unknown) > 0)?;
            let mut arguments = Vec::with_capacity(call.arguments.len());
            for (index, argument) in call.arguments.iter().enumerate() {
                arguments.push(if index == at { None } else { Some(evaluate(argument, env, helpers)?) });
            }
            let inner = |local: &RcLocal| {
                helper.params.iter().position(|param| param == local).and_then(|index| arguments[index].clone())
            };
            let parameter = invert(&helper.value, goal, &helper.params[at], &inner, helpers, depth + 1)?;
            invert(&call.arguments[at], parameter, unknown, env, helpers, depth)
        }
        _ => None,
    }
}

/// Numbers around `seed`, the shortest decimals first: for 1 to 17
/// significant digits, `seed` and its four closest neighbors on each side
/// rounded to that many. Each comes once.
fn shortest_numbers(seed: f64) -> impl Iterator<Item = f64> {
    let mut seeds = vec![seed];
    if seed.is_finite() {
        let (mut up, mut down) = (seed, seed);
        for _ in 0..4 {
            up = step(up, true);
            down = step(down, false);
            seeds.push(up);
            seeds.push(down);
        }
    }
    let mut seen: Vec<u64> = Vec::new();
    (1..=17usize)
        .flat_map(move |digits| seeds.clone().into_iter().map(move |seed| round_digits(seed, digits)))
        .filter(move |candidate| {
            let fresh = !candidate.is_nan() && !seen.contains(&candidate.to_bits());
            if fresh {
                seen.push(candidate.to_bits());
            }
            fresh
        })
}

/// The next double after `value` up or down.
fn step(value: f64, up: bool) -> f64 {
    if value == 0.0 {
        let smallest = f64::from_bits(1);
        return if up { smallest } else { -smallest };
    }
    let bits = value.to_bits();
    f64::from_bits(if (value > 0.0) == up { bits + 1 } else { bits - 1 })
}

/// `value` rounded to `digits` significant digits.
fn round_digits(value: f64, digits: usize) -> f64 {
    if !value.is_finite() {
        return value;
    }
    format!("{:.*e}", digits - 1, value).parse().unwrap_or(f64::NAN)
}

/// Equations a match recorded: each pattern value must fold to the site's
/// constant. The parameters in `known` are bound to constants; each other
/// parameter an equation reads is solved where it is the one unknown of an
/// equation ([`solve`]), then every equation is proven with all of them.
/// The solved parameters, or `None`.
pub(crate) fn solve_equations(
    equations: &[(RValue, Literal)],
    known: &FxHashMap<RcLocal, Value>,
    unknowns: &[RcLocal],
    helpers: &PureHelpers,
) -> Option<FxHashMap<RcLocal, Value>> {
    let goals = equations.iter().map(|(_, literal)| Value::of(literal)).collect::<Option<Vec<Value>>>()?;
    let mut values = known.clone();
    loop {
        let mut progress = false;
        for ((pattern, _), goal) in equations.iter().zip(&goals) {
            let mut open = unknowns.iter().filter(|param| !values.contains_key(*param) && reads(pattern, param) > 0);
            let (Some(param), None) = (open.next(), open.next()) else { continue };
            let env = |local: &RcLocal| values.get(local).cloned();
            if let Some(solution) = solve(pattern, goal, param, &env, helpers) {
                values.insert(param.clone(), solution);
                progress = true;
            }
        }
        if !progress {
            break;
        }
    }
    let env = |local: &RcLocal| values.get(local).cloned();
    let proven = equations
        .iter()
        .zip(&goals)
        .all(|((pattern, _), goal)| evaluate(pattern, &env, helpers).is_some_and(|folded| folded.same(goal)));
    proven.then(|| values.into_iter().filter(|(param, _)| !known.contains_key(param)).collect())
}

