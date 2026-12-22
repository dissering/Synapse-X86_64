//! Interpreter smoke tests driven through the real compiler.

use clvm_core::Value;
use clvm_vm::HostVM;

fn eval(source: &str) -> Vec<Value> {
    let mut host = HostVM::new();
    let res = host.eval_string(source, "=test", &[]);
    assert!(
        res.ok,
        "runtime error: {} {}",
        res.error_message, res.traceback
    );
    res.values
}

fn eval_num(source: &str) -> f64 {
    let values = eval(source);
    match values.first() {
        Some(Value::Number(n)) => *n,
        other => panic!("expected a number, got {other:?}"),
    }
}

#[test]
fn arithmetic_and_locals() {
    assert_eq!(eval_num("local x = 1 + 2 return x * 4"), 12.0);
    assert_eq!(eval_num("return 7 // 2"), 3.0);
    assert_eq!(eval_num("return -7 // 2"), -4.0);
    assert_eq!(eval_num("return 7 % 3"), 1.0);
    assert_eq!(eval_num("return 2 ^ 10"), 1024.0);
    assert_eq!(eval_num("return 10 / 4"), 2.5);
}

#[test]
fn strings_and_comparisons() {
    let values = eval("return 'a' .. 'b' .. 'c'");
    assert!(matches!(&values[0], Value::String(_)));
    let values = eval("return 'abc' == 'abc', 'abc' < 'abd', 1 < 2, 2 <= 2");
    assert_eq!(
        values,
        vec![
            Value::Boolean(true),
            Value::Boolean(true),
            Value::Boolean(true),
            Value::Boolean(true)
        ]
    );
}

#[test]
fn if_while_repeat_and_break() {
    assert_eq!(
        eval_num("local x = 0 while x < 10 do x += 1 end return x"),
        10.0
    );
    assert_eq!(
        eval_num("local x = 0 repeat x += 1 until x >= 5 return x"),
        5.0
    );
    assert_eq!(
        eval_num("local s = 0 for i = 1, 100 do if i > 10 then break end s += i end return s"),
        55.0
    );
    assert_eq!(
        eval_num(
            "local s = 0 for i = 1, 10 do if i % 2 == 0 then continue end s += i end return s"
        ),
        25.0
    );
    assert_eq!(
        eval_num("local s = 0 for i = 10, 1, -2 do s += i end return s"),
        30.0
    );
}

#[test]
fn numeric_for_zero_step_errors() {
    let mut host = HostVM::new();
    let res = host.eval_string("for i = 1, 10, 0 do end", "=test", &[]);
    assert!(!res.ok);
    assert!(
        res.error_message.contains("'for' step is zero"),
        "{}",
        res.error_message
    );
}

#[test]
fn functions_and_recursion() {
    assert_eq!(
        eval_num(
            "local function fib(n) if n < 2 then return n end return fib(n - 1) + fib(n - 2) end return fib(10)"
        ),
        55.0
    );
    assert_eq!(
        eval_num("local function add(a, b) return a + b end return add(20, 22)"),
        42.0
    );
}

#[test]
fn closures_and_upvalues() {
    assert_eq!(
        eval_num(
            "local function counter() local n = 0 return function() n += 1 return n end end local c = counter() c() c() return c()"
        ),
        3.0
    );
    assert_eq!(
        eval_num("local x = 1 local function f() x += 10 return x end return f() + x"),
        22.0
    );
}

#[test]
fn tables_and_indexing() {
    assert_eq!(
        eval_num("local t = {10, 20, 30} return t[1] + t[2] + t[3]"),
        60.0
    );
    assert_eq!(eval_num("local t = {x = 5} t.x += 2 return t.x"), 7.0);
    assert_eq!(eval_num("local t = {} t[1] = 4 t[2] = 6 return #t"), 2.0);
}

#[test]
fn varargs() {
    assert_eq!(
        eval_num(
            "local function f(...) local a, b, c = ... return a + b + c end return f(4, 5, 6)"
        ),
        15.0
    );
    assert_eq!(
        eval_num("local function f(...) local a, b = ... return a + b end return f(4, 5)"),
        9.0
    );
}

#[test]
fn generic_for_over_table() {
    assert_eq!(
        eval_num("local t = {1, 2, 3, 4} local s = 0 for _, v in t do s += v end return s"),
        10.0
    );
    assert_eq!(
        eval_num(
            "local t = {a = 1, b = 2, c = 3} local s = 0 for _, v in t do s += v end return s"
        ),
        6.0
    );
}

#[test]
fn repeat_until_sees_body_locals() {
    assert_eq!(
        eval_num("local n = 0 repeat local done = n >= 3 n += 1 until done return n"),
        4.0
    );
}

#[test]
fn runtime_error_has_traceback() {
    let mut host = HostVM::new();
    let res = host.eval_string("local function f() return nil < 1 end f()", "=test", &[]);
    assert!(!res.ok);
    assert!(
        res.error_message.contains("attempt to compare"),
        "{}",
        res.error_message
    );
    assert!(
        res.traceback.contains("stack traceback:"),
        "{}",
        res.traceback
    );
}
