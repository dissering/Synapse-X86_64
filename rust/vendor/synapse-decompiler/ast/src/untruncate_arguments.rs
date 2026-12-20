//! A call's last argument keeps all of its values unless parenthesized:
//! `f(g())` passes every result of `g`, `f((g()))` only the first. Where
//! the callee drops the extra values anyway, the parentheses say nothing:
//! `emit((x:FindFirstChild("Beams")))` reads as `emit(x:FindFirstChild("Beams"))`.
//! Nor does the adjustment, so a `("...%*"):format(x)` there is adjusted
//! instead, and prints as the backtick string `` emit(`...{x}`) ``: in a
//! spreading position it keeps `:format`, as a hooked `string.format` may
//! return more than one value.
//!
//! A callee drops them when the argument sits at or after its last
//! parameter and it takes no `...`: a local function declared once. A call
//! returning nothing then leaves that parameter `nil`, which such a function
//! cannot tell from an explicit `nil`. A library function can: `tostring()`
//! raises "missing argument" where `tostring(nil)` is `"nil"`, so its
//! parentheses stay.
//!
//! A call giving exactly one value reads the same without the parentheses
//! adjusting it to one, wherever it is: `print((tostring(x)))` is
//! `print(tostring(x))`: a local function declared once each path of which
//! returns one value that is not a call's. A builtin may be replaced at run
//! time by one giving more values, which its fast call's fallback still
//! adjusts to one where the source wrote `(math.max(a, b))`, so a builtin
//! of one result it fast-called drops them only assuming the standard
//! libraries.
//!
//! An equivalent call a de-inliner inferred ends in no `nil` after another
//! argument: its copy cannot tell a `nil` passed from one left out, and the
//! source most often leaves those out (`getCutscene("House")`, not
//! `getCutscene("House", nil, nil)`). A lone `nil` is most often written
//! (`purchase(nil)`), and stays.
use rustc_hash::{FxHashMap, FxHashSet};

use crate::{Block, Call, LValue, RValue, RcLocal, Select, Statement, Traverse};

pub fn untruncate_arguments(body: &mut Block, standard_libraries: bool) {
    let mut writes = FxHashMap::default();
    crate::expr_deinline::collect_write_counts(&body.0, &mut writes);
    let mut parameters = FxHashMap::default();
    let mut one_valued = FxHashSet::default();
    local_functions(&body.0, &writes, &mut parameters, &mut one_valued);
    let arity = |callee: &RValue| match callee {
        RValue::Local(local) => parameters.get(local).copied(),
        _ => None,
    };
    let one = |call: &Call| {
        (standard_libraries && !call.group_callee && call.builtin_fastcall.is_some_and(|(builtin, _)| one_result_builtin(builtin)))
            || matches!(call.value.as_ref(), RValue::Local(local) if one_valued.contains(local))
    };
    block(&mut body.0, &arity, &one);
}

/// Luau's builtins (`LuauBuiltinFunction`) returning one value
/// (`getBuiltinInfo(id).results == 1`): every id up to `bit32.byteswap`'s
/// but none, `assert`, `math.frexp`/`modf`, `string.byte`, `table.insert`/
/// `unpack`, `select(n, ...)` and the buffer writes.
fn one_result_builtin(id: u8) -> bool {
    id <= 131 && !matches!(id, 0 | 1 | 14 | 20 | 41 | 52 | 53 | 57 | 67 | 70 | 73 | 75 | 77)
}

/// The parameter count of every non-variadic local function whose binder
/// is written only by its declaration, and those of them each path of
/// which returns exactly one value.
fn local_functions(stmts: &[Statement], writes: &FxHashMap<RcLocal, usize>, out: &mut FxHashMap<RcLocal, usize>,
    one_valued: &mut FxHashSet<RcLocal>) {
    for statement in stmts {
        if let Statement::Assign(assign) = statement
            && assign.prefix
            && let [LValue::Local(local)] = assign.left.as_slice()
            && let [RValue::Closure(closure)] = assign.right.as_slice()
            && writes.get(local) == Some(&1)
        {
            let function = closure.function.0.lock();
            if !function.is_variadic {
                out.insert(local.clone(), function.parameters.len());
            }
            if crate::deinline::returns_exactly_one(&function.body.0) {
                one_valued.insert(local.clone());
            }
        }
        for_each_block(statement, &mut |nested| local_functions(nested, writes, out, one_valued));
        crate::deinline::visit_stmt_rvalues(statement, &mut |value| {
            closures(value, &mut |body| local_functions(&body.0, writes, out, one_valued));
            true
        });
    }
}

fn block(stmts: &mut [Statement], arity: &impl Fn(&RValue) -> Option<usize>, one: &impl Fn(&Call) -> bool) {
    for statement in stmts {
        match statement {
            Statement::Call(call) => {
                one_valued_last(&mut call.arguments, one);
                untruncate(call, arity);
            }
            Statement::MethodCall(call) => one_valued_last(&mut call.arguments, one),
            Statement::Return(ret) => one_valued_last(&mut ret.values, one),
            Statement::Assign(assign) if assign.left.len() > assign.right.len() => one_valued_last(&mut assign.right, one),
            _ => {}
        }
        statement.traverse_rvalues(&mut |value| match value {
            RValue::Call(call) | RValue::Select(Select::Call(call)) => {
                one_valued_last(&mut call.arguments, one);
                untruncate(call, arity);
            }
            RValue::MethodCall(call) | RValue::Select(Select::MethodCall(call)) => one_valued_last(&mut call.arguments, one),
            RValue::Table(table) => {
                if let Some((None, last)) = table.0.last_mut() {
                    one_valued_last(std::slice::from_mut(last), one);
                }
            }
            RValue::Closure(closure) => block(&mut closure.function.0.lock().body.0, arity, one),
            _ => {}
        });
        for_each_block_mut(statement, &mut |nested| block(nested, arity, one));
    }
}

/// The last of `values`, where all of a call's results spread, without the
/// parentheses adjusting it to one where it gives exactly one.
fn one_valued_last(values: &mut [RValue], one: &impl Fn(&Call) -> bool) {
    if let Some(last) = values.last_mut()
        && let RValue::Select(Select::Call(call)) = last
        && one(call)
    {
        call.one_result = true;
        *last = crate::untruncated(std::mem::replace(last, RValue::Literal(crate::Literal::Nil)));
    }
}

fn untruncate(call: &mut crate::Call, arity: &impl Fn(&RValue) -> Option<usize>) {
    // A call or `...` left last would spread into the parameters the `nil`s fill.
    while call.is_inferred()
        && arity(&call.value).is_some()
        && call.arguments.len() > 1
        && matches!(call.arguments.last(), Some(RValue::Literal(crate::Literal::Nil)))
        && !matches!(call.arguments.iter().rev().nth(1), Some(RValue::Call(_) | RValue::MethodCall(_) | RValue::VarArg(_)))
    {
        call.arguments.pop();
    }
    let Some(last) = call.arguments.len().checked_sub(1) else { return };
    let argument = &call.arguments[last];
    // Only parentheses that print are dropped; a format call that prints as
    // a backtick string is the one form adjusted.
    let interpolates = matches!(argument, RValue::MethodCall(format) if crate::formatter::prints_as_interpolation(format));
    if !(interpolates || crate::formatter::needs_truncation_parens(argument))
        || !arity(&call.value).is_some_and(|parameters| last + 1 >= parameters)
    {
        return;
    }
    let value = std::mem::replace(&mut call.arguments[last], RValue::Literal(crate::Literal::Nil));
    call.arguments[last] = match value {
        RValue::MethodCall(format) if interpolates => RValue::Select(Select::MethodCall(format)),
        value => crate::untruncated(value),
    };
}

fn for_each_block(statement: &Statement, visit: &mut impl FnMut(&Block)) {
    match statement {
        Statement::If(branch) => {
            visit(&branch.then_block.lock());
            visit(&branch.else_block.lock());
        }
        Statement::While(node) => visit(&node.block.lock()),
        Statement::Repeat(node) => visit(&node.block.lock()),
        Statement::NumericFor(node) => visit(&node.block.lock()),
        Statement::GenericFor(node) => visit(&node.block.lock()),
        _ => {}
    }
}

fn for_each_block_mut(statement: &mut Statement, visit: &mut impl FnMut(&mut [Statement])) {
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

fn closures(value: &RValue, visit: &mut impl FnMut(&Block)) {
    if let RValue::Closure(closure) = value {
        visit(&closure.function.0.lock().body);
        return;
    }
    value.visit_rvalues(&mut |child| {
        closures(child, visit);
        true
    });
}

