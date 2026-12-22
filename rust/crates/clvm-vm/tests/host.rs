//! Tests for the host embedding API and the wire bytecode API.

use std::rc::Rc;

use clvm_core::Value;
use clvm_vm::api::{compile_to_bytecode, execute_bytecode, load_bytecode_chunk, CompileOptions};
use clvm_vm::host_api::HostContext;
use clvm_vm::HostVM;

fn callback<F>(f: F) -> clvm_vm::HostCallback
where
    F: for<'a> Fn(&mut HostContext<'a>) -> Result<(), clvm_core::VmSignal> + 'static,
{
    Rc::new(f)
}

#[test]
fn host_function_and_library_callbacks() {
    let mut host = HostVM::new();
    host.register_function(
        "hostHypot",
        callback(|ctx| {
            let a = ctx.to_number(0, 0.0);
            let b = ctx.to_number(1, 0.0);
            ctx.push_number((a * a + b * b).sqrt());
            Ok(())
        }),
    );
    host.register_library(
        "hostmath",
        vec![
            (
                "triple",
                callback(|ctx| {
                    ctx.push_number(ctx.to_number(0, 0.0) * 3.0);
                    Ok(())
                }),
            ),
            (
                "greet",
                callback(|ctx| {
                    let name = ctx.to_string(0, b"").unwrap_or_default();
                    let mut msg = b"hi ".to_vec();
                    msg.extend_from_slice(&name);
                    ctx.push_string(&msg);
                    Ok(())
                }),
            ),
        ],
    );
    let r = host.eval_string(
        "return hostHypot(3, 4), hostmath.triple(7), hostmath.greet('clvm')",
        "=host",
        &[],
    );
    assert!(r.ok, "{}", r.error_message);
    assert_eq!(r.values.len(), 3);
    assert!(matches!(r.values[0], Value::Number(n) if n == 5.0));
    assert!(matches!(r.values[1], Value::Number(n) if n == 21.0));
    let Value::String(s) = r.values[2] else {
        panic!("expected string")
    };
    assert_eq!(host.state().string_bytes(s).unwrap(), b"hi clvm");
}

#[test]
fn host_callback_errors_propagate() {
    let mut host = HostVM::new();
    host.register_function("failNow", callback(|ctx| ctx.error("host failure")));
    let r = host.eval_string("return failNow()", "=host", &[]);
    assert!(!r.ok);
    assert!(
        r.error_message.contains("host failure"),
        "{}",
        r.error_message
    );
}

#[test]
fn host_value_stack_api() {
    let mut host = HostVM::new();
    host.push_int(100);
    host.push_string(b"stack_item");
    host.push_vector(1.0, 2.0, 3.0);
    assert_eq!(host.stack_size(), 3);
    assert!(host.peek(-1).is_vec());
    assert!(matches!(host.peek(0), Value::Number(n) if n == 100.0));
    assert!(matches!(host.peek(-100), Value::Nil));
    host.clear_stack();
    assert_eq!(host.stack_size(), 0);
    assert!(matches!(host.pop(), Value::Nil));
}

#[test]
fn host_globals_and_fields() {
    let mut host = HostVM::new();
    host.set_global_number("answer", 42.0);
    host.set_global_string("greeting", b"hello");
    host.set_global_bool("flag", true);
    host.set_global_nil("nothing");
    host.set_global_vector("v", 1.0, 2.0, 3.0);
    assert!(matches!(host.get_global_value("answer"), Value::Number(n) if n == 42.0));
    assert!(matches!(
        host.get_global_value("flag"),
        Value::Boolean(true)
    ));
    assert!(host.get_global_value("nothing").is_nil());

    let t = host.state_mut().new_table(0, 0);
    host.set_global_value("t", Value::Table(t));
    let tv = host.get_global_value("t");
    host.set_field(tv, "x", Value::Number(7.0)).unwrap();
    assert!(matches!(host.get_field(tv, "x").unwrap(), Value::Number(n) if n == 7.0));

    let r = host.call_global("missing_fn", &[]);
    assert!(!r.ok);
    assert!(r.error_message.contains("attempt to call nil global"));
}

#[test]
fn instruction_limit_stops_infinite_loop() {
    let mut host = HostVM::new();
    host.set_instruction_limit(5000);
    let r = host.eval_string("while true do end", "=sandbox", &[]);
    assert!(!r.ok);
    assert!(
        r.error_message.contains("instruction limit exceeded"),
        "{}",
        r.error_message
    );
    assert!(host.instructions_executed() >= 5000);
}

#[test]
fn memory_limit_stops_unbounded_allocation() {
    let mut host = HostVM::new();
    host.set_memory_limit(2 * 1024 * 1024);
    let r = host.eval_string(
        "local t = {} for i = 1, 500000 do t[i] = {i, i+1, i+2, i+3} end",
        "=sandbox",
        &[],
    );
    assert!(!r.ok);
    assert!(r.error_message.contains("memory"), "{}", r.error_message);
}

#[test]
fn bytecode_roundtrip_through_api() {
    let opts = CompileOptions {
        chunk_name: "=wire".into(),
        ..CompileOptions::default()
    };
    let blob = compile_to_bytecode("local x = 2 return x * 21", &opts);
    assert!(clvm_bytecode::is_bytecode(&blob));

    let mut host = HostVM::new();
    let cl = load_bytecode_chunk(host.state_mut(), "=wire", &blob).expect("loads");
    assert!(host.state().closure(cl).unwrap().proto.is_some());

    let res = execute_bytecode(&mut host, "=wire", &blob);
    assert!(res.ok, "{}", res.error_message);
    assert!(matches!(res.values[0], Value::Number(n) if n == 42.0));
}

#[test]
fn bytecode_error_blob_is_reported() {
    let opts = CompileOptions {
        chunk_name: "=wire".into(),
        ..CompileOptions::default()
    };
    let blob = compile_to_bytecode("local = 1", &opts);
    assert_eq!(blob[0], 0);
    let mut host = HostVM::new();
    let err = load_bytecode_chunk(host.state_mut(), "=wire", &blob).unwrap_err();
    assert!(err.contains("expected variable name"), "{err}");
    let res = execute_bytecode(&mut host, "=wire", &blob);
    assert!(!res.ok);
    assert_eq!(res.error_message, err);
}

#[test]
fn source_fallback_loads_text() {
    let mut host = HostVM::new();
    let cl = load_bytecode_chunk(host.state_mut(), "=src", b"return 1 + 1").expect("compiles");
    let r = host.call_function(Value::Closure(cl), &[]);
    assert!(r.ok, "{}", r.error_message);
    assert!(matches!(r.values[0], Value::Number(n) if n == 2.0));
}

#[test]
fn invalid_utf8_source_fails_closed() {
    let mut host = HostVM::new();
    let err = load_bytecode_chunk(host.state_mut(), "=src", &[0xFF, 0xFE]).unwrap_err();
    assert!(err.contains("UTF-8"), "{err}");
}

#[test]
fn eval_file_missing_file() {
    let mut host = HostVM::new();
    let r = host.eval_file("definitely/not/here.luau", &[]);
    assert!(!r.ok);
    assert!(r.error_message.contains("cannot open file"));
}

#[test]
fn host_returns_multiple_values_and_nil_padding() {
    let mut host = HostVM::new();
    host.register_function(
        "many",
        callback(|ctx| {
            ctx.push_number(1.0);
            ctx.push_number(2.0);
            ctx.push_number(3.0);
            Ok(())
        }),
    );
    let r = host.eval_string(
        "local a, b, c, d = many() return a + b + c, d == nil",
        "=host",
        &[],
    );
    assert!(r.ok, "{}", r.error_message);
    assert!(matches!(r.values[0], Value::Number(n) if n == 6.0));
    assert!(matches!(r.values[1], Value::Boolean(true)));
}
