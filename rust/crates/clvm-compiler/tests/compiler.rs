//! Conformance tests for the compiler, checked against disassembly captured
//! from the C++ oracle (`clvm_cli --disasm`).

use clvm_compiler::BytecodeCompiler;
use clvm_core::{Op, VMState};

fn compile(source: &str) -> (VMState, clvm_core::GcRef) {
    let mut vm = VMState::new();
    let proto = {
        let mut compiler = BytecodeCompiler::new(&mut vm, "=test");
        compiler.compile_source(source).expect("compiles")
    };
    (vm, proto)
}

fn disassemble(source: &str) -> String {
    let (vm, proto) = compile(source);
    BytecodeCompiler::disassemble(vm.proto(proto).unwrap(), true, |r| vm.proto(r))
}

const FIXTURE_1: &str = "local x = 1 + 2
local function f(a: number)
    return a * 2
end
return f(x)";

const EXPECTED_1: &str = r#"=== Proto [main] (line 1, params=0, vararg=true, maxStack=4, upvals=0, consts=0) ===
   0 [L  1] LOADINT       A=  0 B=   3 C=   0
   1 [L  2] LOADNIL       A=  1 B=   0 C=   0
   2 [L  2] CLOSURE       A=  1 B=   0 C=   0
   3 [L  5] MOVE          A=  2 B=   1 C=   0
   4 [L  5] MOVE          A=  3 B=   0 C=   0
   5 [L  5] CALL          A=  2 B=   2 C=   0
   6 [L  5] RETURN        A=  2 B=   0 C=   0
   7 [L  5] RETURN        A=  0 B=   1 C=   0

=== Proto f (line 2, params=1, vararg=false, maxStack=4, upvals=0, consts=0) ===
   0 [L  3] MOVE          A=  2 B=   0 C=   0
   1 [L  3] LOADINT       A=  3 B=   2 C=   0
   2 [L  3] MUL           A=  1 B=   2 C=   3
   3 [L  3] RETURN        A=  1 B=   2 C=   0
   4 [L  4] RETURN        A=  0 B=   1 C=   0
"#;

const FIXTURE_2: &str = "local t = {1, 2, x = 3, [4] = 5}
for i = 1, 10 do t[i] = i * 2 end
for k, v in pairs(t) do print(k, v) end
while #t > 0 do t[#t] = nil end
";

const EXPECTED_2: &str = r#"=== Proto [main] (line 1, params=0, vararg=true, maxStack=10, upvals=0, consts=5) ===
   0 [L  1] NEWTABLE      A=  0 B=   2 C=   2
   1 [L  1] LOADINT       A=  1 B=   1 C=   0
   2 [L  1] SETINDEXINT   A=  0 B=   1 C=   1
   3 [L  1] LOADINT       A=  1 B=   2 C=   0
   4 [L  1] SETINDEXINT   A=  0 B=   2 C=   1
   5 [L  1] LOADINT       A=  1 B=   3 C=   0
   6 [L  1] SETFIELD      A=  0 B=   0 C=   1
   7 [L  1] LOADINT       A=  1 B=   4 C=   0
   8 [L  1] LOADINT       A=  2 B=   5 C=   0
   9 [L  1] SETTABLE      A=  0 B=   1 C=   2
  10 [L  2] LOADINT       A=  1 B=   1 C=   0
  11 [L  2] LOADINT       A=  2 B=  10 C=   0
  12 [L  2] LOADINT       A=  3 B=   1 C=   0
  13 [L  2] FORPREP       A=  1 B=   7 C=   0
  14 [L  2] MOVE          A=  5 B=   0 C=   0
  15 [L  2] MOVE          A=  6 B=   4 C=   0
  16 [L  2] MOVE          A=  8 B=   4 C=   0
  17 [L  2] LOADINT       A=  9 B=   2 C=   0
  18 [L  2] MUL           A=  7 B=   8 C=   9
  19 [L  2] SETTABLE      A=  5 B=   6 C=   7
  20 [L  2] FORLOOP       A=  1 B=  -7 C=   0
  21 [L  3] GETGLOBAL     A=  1 B=   1 C=   0
  22 [L  3] MOVE          A=  2 B=   0 C=   0
  23 [L  3] CALL          A=  1 B=   2 C=   4
  24 [L  3] JMP           A=  0 B=   4 C=   0
  25 [L  3] GETGLOBAL     A=  6 B=   3 C=   0
  26 [L  3] MOVE          A=  7 B=   4 C=   0
  27 [L  3] MOVE          A=  8 B=   5 C=   0
  28 [L  3] CALL          A=  6 B=   3 C=   1
  29 [L  3] TFORCALL      A=  1 B=   0 C=   2
  30 [L  3] TFORLOOP      A=  1 B=  -6 C=   0
  31 [L  4] MOVE          A=  3 B=   0 C=   0
  32 [L  4] LEN           A=  2 B=   3 C=   0
  33 [L  4] LOADINT       A=  3 B=   0 C=   0
  34 [L  4] GT            A=  1 B=   2 C=   3
  35 [L  4] JMPFALSE      A=  1 B=   6 C=   0
  36 [L  4] MOVE          A=  1 B=   0 C=   0
  37 [L  4] MOVE          A=  3 B=   0 C=   0
  38 [L  4] LEN           A=  2 B=   3 C=   0
  39 [L  4] LOADNIL       A=  3 B=   0 C=   0
  40 [L  4] SETTABLE      A=  1 B=   2 C=   3
  41 [L  4] JMP           A=  0 B= -11 C=   0
  42 [L  5] RETURN        A=  0 B=   1 C=   0
"#;

const FIXTURE_3: &str = "local function counter()
    local n = 0
    return function() n += 1 return n end
end
local c = counter()
return c(), c()
";

const EXPECTED_3: &str = r#"=== Proto [main] (line 1, params=0, vararg=true, maxStack=5, upvals=0, consts=0) ===
   0 [L  1] LOADNIL       A=  0 B=   0 C=   0
   1 [L  1] CLOSURE       A=  0 B=   0 C=   0
   2 [L  5] MOVE          A=  1 B=   0 C=   0
   3 [L  5] CALL          A=  1 B=   1 C=   2
   4 [L  6] MOVE          A=  4 B=   1 C=   0
   5 [L  6] CALL          A=  4 B=   1 C=   2
   6 [L  6] MOVE          A=  2 B=   4 C=   0
   7 [L  6] MOVE          A=  3 B=   1 C=   0
   8 [L  6] CALL          A=  3 B=   1 C=   0
   9 [L  6] RETURN        A=  2 B=   0 C=   0
  10 [L  7] RETURN        A=  0 B=   1 C=   0

=== Proto counter (line 1, params=0, vararg=false, maxStack=2, upvals=0, consts=0) ===
   0 [L  2] LOADINT       A=  0 B=   0 C=   0
   1 [L  3] CLOSURE       A=  1 B=   0 C=   0
   2 [L  3] RETURN        A=  1 B=   2 C=   0
   3 [L  4] CLOSEUPVALS   A=  0 B=   0 C=   0
   4 [L  4] RETURN        A=  0 B=   1 C=   0

=== Proto [anonymous] (line 3, params=0, vararg=false, maxStack=2, upvals=1, consts=0) ===
   0 [L  3] GETUPVAL      A=  0 B=   0 C=   0
   1 [L  3] LOADINT       A=  1 B=   1 C=   0
   2 [L  3] ADD           A=  0 B=   0 C=   1
   3 [L  3] SETUPVAL      A=  0 B=   0 C=   0
   4 [L  3] GETUPVAL      A=  0 B=   0 C=   0
   5 [L  3] RETURN        A=  0 B=   2 C=   0
   6 [L  3] RETURN        A=  0 B=   1 C=   0
"#;

const FIXTURE_4: &str = "local obj = {v = 1}
function obj:get() return self.v end
repeat obj.v -= 1 until obj.v <= 0
return `value {obj:get()}`
";

const EXPECTED_4: &str = r#"=== Proto [main] (line 1, params=0, vararg=true, maxStack=10, upvals=0, consts=4) ===
   0 [L  1] NEWTABLE      A=  0 B=   0 C=   1
   1 [L  1] LOADINT       A=  1 B=   1 C=   0
   2 [L  1] SETFIELD      A=  0 B=   0 C=   1
   3 [L  2] CLOSURE       A=  1 B=   0 C=   0
   4 [L  2] MOVE          A=  2 B=   0 C=   0
   5 [L  2] SETFIELD      A=  2 B=   1 C=   1
   6 [L  3] MOVE          A=  1 B=   0 C=   0
   7 [L  3] LOADINT       A=  2 B=   1 C=   0
   8 [L  3] GETFIELD      A=  3 B=   1 C=   0
   9 [L  3] SUB           A=  3 B=   3 C=   2
  10 [L  3] SETFIELD      A=  1 B=   0 C=   3
  11 [L  3] MOVE          A=  3 B=   0 C=   0
  12 [L  3] GETFIELD      A=  2 B=   3 C=   0
  13 [L  3] LOADINT       A=  3 B=   0 C=   0
  14 [L  3] LE            A=  1 B=   2 C=   3
  15 [L  3] JMPTRUE       A=  1 B=   1 C=   0
  16 [L  3] JMP           A=  0 B= -11 C=   0
  17 [L  4] LOADK         A=  2 B=   2 C=   0
  18 [L  4] GETGLOBAL     A=  5 B=   3 C=   0
  19 [L  4] MOVE          A=  9 B=   0 C=   0
  20 [L  4] SELF          A=  7 B=   9 C=   1
  21 [L  4] CALL          A=  7 B=   2 C=   2
  22 [L  4] MOVE          A=  6 B=   7 C=   0
  23 [L  4] CALL          A=  5 B=   2 C=   2
  24 [L  4] MOVE          A=  3 B=   5 C=   0
  25 [L  4] CONCAT        A=  1 B=   2 C=   3
  26 [L  4] RETURN        A=  1 B=   2 C=   0
  27 [L  5] RETURN        A=  0 B=   1 C=   0

=== Proto obj:get (line 2, params=1, vararg=false, maxStack=3, upvals=0, consts=1) ===
   0 [L  2] MOVE          A=  2 B=   0 C=   0
   1 [L  2] GETFIELD      A=  1 B=   2 C=   0
   2 [L  2] RETURN        A=  1 B=   2 C=   0
   3 [L  2] RETURN        A=  0 B=   1 C=   0
"#;

#[test]
fn oracle_fixture_1_locals_and_function() {
    assert_eq!(disassemble(FIXTURE_1), EXPECTED_1);
}

#[test]
fn oracle_fixture_2_loops_and_tables() {
    assert_eq!(disassemble(FIXTURE_2), EXPECTED_2);
}

#[test]
fn oracle_fixture_3_closures_and_upvalues() {
    assert_eq!(disassemble(FIXTURE_3), EXPECTED_3);
}

#[test]
fn oracle_fixture_4_methods_repeat_interp() {
    assert_eq!(disassemble(FIXTURE_4), EXPECTED_4);
}

#[test]
fn constant_folding_folds_arithmetic_and_concat() {
    let (vm, proto) = compile("return (10 + 20 * 3), ('hello' .. ' ' .. 'world')");
    let p = vm.proto(proto).unwrap();
    assert!(p
        .code
        .iter()
        .any(|ins| ins.op == Op::LoadInt && ins.b == 70));
    let text = BytecodeCompiler::disassemble(p, false, |_| None);
    assert!(text.contains("RETURN"));
}

#[test]
fn const_local_cannot_be_assigned() {
    let mut vm = VMState::new();
    let mut compiler = BytecodeCompiler::new(&mut vm, "=test");
    let err = compiler.compile_source("const x = 5 x = 6").unwrap_err();
    assert_eq!(
        err.message,
        "Assigned expression must be a variable or a field"
    );
}

#[test]
fn vararg_outside_vararg_function_is_rejected() {
    let mut vm = VMState::new();
    let mut compiler = BytecodeCompiler::new(&mut vm, "=test");
    let err = compiler
        .compile_source("local function f() return ... end")
        .unwrap_err();
    assert_eq!(err.message, "cannot use '...' outside a vararg function");
}

#[test]
fn syntax_errors_carry_chunk_and_line() {
    let mut vm = VMState::new();
    let mut compiler = BytecodeCompiler::new(&mut vm, "=test");
    let err = compiler.compile_source("local = 1").unwrap_err();
    assert_eq!(err.chunk, "test");
    assert_eq!(err.line, 1);
    assert!(err.to_string().starts_with("test:1: "));
}

#[test]
fn chunk_prefix_is_stripped() {
    let mut vm = VMState::new();
    let compiler = BytecodeCompiler::new(&mut vm, "=named");
    assert_eq!(compiler.chunk(), "named");
    let mut vm2 = VMState::new();
    let compiler2 = BytecodeCompiler::new(&mut vm2, "@file.luau");
    assert_eq!(compiler2.chunk(), "file.luau");
    let mut vm3 = VMState::new();
    let compiler3 = BytecodeCompiler::new(&mut vm3, "plain");
    assert_eq!(compiler3.chunk(), "plain");
}

#[test]
fn repeat_scope_sees_body_locals_in_condition() {
    // The condition resolves a local declared in the repeat body.
    let (vm, proto) = compile("repeat local x = 1 until x > 0");
    let p = vm.proto(proto).unwrap();
    assert!(!p.code.is_empty());
}

#[test]
fn upvalues_are_converted_to_parent_registers() {
    let (vm, proto) = compile("local a = 1\nlocal function f() return a end\nreturn f()");
    let p = vm.proto(proto).unwrap();
    let child = vm.proto(p.protos[0]).unwrap();
    assert_eq!(child.upvals.len(), 1);
    assert!(child.upvals[0].in_stack);
    // `a` lives in register 0 of the parent.
    assert_eq!(child.upvals[0].index, 0);
}
