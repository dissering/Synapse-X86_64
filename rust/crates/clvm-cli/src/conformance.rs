//! Conformance suite, ported from `CLVM/VM/src/tests_and_bench.cpp`.
//!
//! The script cases run on one shared [`HostVM`], exactly like the C++
//! `runConformanceSuite` (globals written by one script stay visible to the
//! next). The host embedding, sandbox, module unit and end-to-end algorithm
//! tests follow the script list in the same order as the C++ source.

use std::rc::Rc;

use clvm_compiler::{BytecodeCompiler, ScopeResolver};
use clvm_core::{CallResult, GCPhase, Op, Value, VmSignal};
use clvm_lexer::{Lexer, TokKind};
use clvm_parser::Parser;
use clvm_stdlib::open_standard_libraries;
use clvm_vm::{HostCallback, HostContext, HostVM, VM};

/// One script conformance case: source text and the expected comma-joined
/// `tostring` rendering of the returned values.
pub struct ScriptTestCase {
    /// Case name, also used as the chunk name (`=name`).
    pub name: &'static str,
    /// Luau source.
    pub code: &'static str,
    /// Expected `tostring` of every returned value, joined with commas.
    pub expected: &'static str,
}

/// Tally of one conformance run, mirroring `clvm::SuiteSummary`.
#[derive(Default, Debug)]
pub struct SuiteSummary {
    /// Checks run.
    pub total: usize,
    /// Checks that passed.
    pub passed: usize,
    /// Checks that failed.
    pub failed: usize,
    /// Failure descriptions.
    pub failures: Vec<String>,
}

/// Host VM with the standard library opened, like the C++ default constructor.
fn new_host() -> HostVM {
    let mut host = HostVM::new();
    open_standard_libraries(host.state_mut());
    host
}

/// Wrap a closure in the host callback shape.
fn host_callback<F>(f: F) -> HostCallback
where
    F: for<'a> Fn(&mut HostContext<'a>) -> Result<(), VmSignal> + 'static,
{
    Rc::new(f)
}

/// Record one check, mirroring the C++ `recordResult` lambda.
fn record_result(summary: &mut SuiteSummary, verbose: bool, name: &str, ok: bool, detail: &str) {
    summary.total += 1;
    if ok {
        summary.passed += 1;
        if verbose {
            println!("  [PASS] {name}");
        }
    } else {
        summary.failed += 1;
        summary.failures.push(format!("{name}: {detail}"));
        println!("  [FAIL] {name} -> {detail}");
    }
}

/// Render returned values with `tostring`, joined by commas, mirroring the
/// C++ loop over `res.values` with `toStringValue`.
fn values_to_bytes(host: &mut HostVM, values: &[Value]) -> Result<Vec<u8>, String> {
    let main = host.state().main_thread();
    let mut out = Vec::new();
    for (i, v) in values.iter().enumerate() {
        if i > 0 {
            out.push(b',');
        }
        let rendered = VM::new(host.state_mut())
            .value_to_string(main, *v)
            .map_err(|e| e.to_string())?;
        out.extend_from_slice(&rendered);
    }
    Ok(out)
}

/// First returned value rendered with `tostring`, if any.
fn first_value_bytes(host: &mut HostVM, result: &CallResult) -> Option<Vec<u8>> {
    let v = *result.values.first()?;
    let main = host.state().main_thread();
    VM::new(host.state_mut()).value_to_string(main, v).ok()
}

/// First returned value when it is a number.
fn first_value_number(result: &CallResult) -> Option<f64> {
    match result.values.first() {
        Some(Value::Number(n)) => Some(*n),
        _ => None,
    }
}

/// Raw bytes of a string value held in the state.
fn value_string_bytes(host: &HostVM, v: Value) -> Option<&[u8]> {
    match v {
        Value::String(r) => host.state().string_bytes(r),
        _ => None,
    }
}

/// Run the whole suite: script cases, then the host embedding and unit tests.
pub fn run_conformance_suite(verbose: bool) -> SuiteSummary {
    let tests = script_cases();

    let mut summary = SuiteSummary::default();
    let mut host = new_host();

    for tc in &tests {
        summary.total += 1;
        let res = host.eval_string(tc.code, &format!("={}", tc.name), &[]);
        if !res.ok {
            summary.failed += 1;
            let msg = format!("{}: runtime/compile error: {}", tc.name, res.error_message);
            summary.failures.push(msg.clone());
            println!("  [FAIL] {msg}");
            continue;
        }

        match values_to_bytes(&mut host, &res.values) {
            Ok(actual) if actual == tc.expected.as_bytes() => {
                summary.passed += 1;
                if verbose {
                    println!(
                        "  [PASS] {} => {}",
                        tc.name,
                        String::from_utf8_lossy(&actual)
                    );
                }
            }
            Ok(actual) => {
                summary.failed += 1;
                let msg = format!(
                    "{}: expected '{}', got '{}'",
                    tc.name,
                    tc.expected,
                    String::from_utf8_lossy(&actual)
                );
                summary.failures.push(msg.clone());
                println!("  [FAIL] {msg}");
            }
            Err(err) => {
                summary.failed += 1;
                let msg = format!("{}: tostring error: {err}", tc.name);
                summary.failures.push(msg.clone());
                println!("  [FAIL] {msg}");
            }
        }
    }

    run_host_embedding_and_sandbox_tests(&mut summary, verbose);
    summary
}

/// Host embedding, sandbox, module unit and end-to-end tests.
fn run_host_embedding_and_sandbox_tests(summary: &mut SuiteSummary, verbose: bool) {
    // Host test 1: register native callbacks and a library, call from Luau.
    {
        let mut host = new_host();
        host.register_function(
            "hostHypot",
            host_callback(|ctx| {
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
                    host_callback(|ctx| {
                        let v = ctx.to_number(0, 0.0);
                        ctx.push_number(v * 3.0);
                        Ok(())
                    }),
                ),
                (
                    "greet",
                    host_callback(|ctx| {
                        let who = ctx.to_string(0, b"")?;
                        let mut msg = b"hi ".to_vec();
                        msg.extend_from_slice(&who);
                        ctx.push_string(&msg);
                        Ok(())
                    }),
                ),
            ],
        );

        let r = host.eval_string(
            "return hostHypot(3, 4), hostmath.triple(7), hostmath.greet('clvm')",
            "=host_embedding",
            &[],
        );
        let ok = r.ok
            && r.values.len() == 3
            && matches!(r.values[0], Value::Number(n) if n == 5.0)
            && matches!(r.values[1], Value::Number(n) if n == 21.0)
            && value_string_bytes(&host, r.values[2]) == Some(b"hi clvm".as_slice());
        record_result(
            summary,
            verbose,
            "host_api_native_callbacks",
            ok,
            &r.error_message,
        );
    }

    // Host test 2: push/pop stack API and table field manipulation.
    {
        let mut host = new_host();
        host.push_int(100);
        host.push_string(b"stack_item");
        host.push_vector(1.0, 2.0, 3.0);
        let mut stack_ok = host.stack_size() == 3
            && host.peek(-1).is_vec()
            && host.peek(0).is_num()
            && matches!(host.peek(0), Value::Number(n) if n == 100.0);
        host.clear_stack();
        stack_ok = stack_ok && host.stack_size() == 0;
        record_result(summary, verbose, "host_api_push_pop_stack", stack_ok, "");
    }

    // Host test 3: the sandbox instruction budget stops infinite loops.
    {
        let mut host = new_host();
        host.set_instruction_limit(5000);
        let r = host.eval_string("while true do end", "=sandbox_instructions", &[]);
        let ok = !r.ok && r.error_message.contains("instruction limit exceeded");
        record_result(
            summary,
            verbose,
            "sandbox_instruction_budget",
            ok,
            &r.error_message,
        );
    }

    // Host test 4: the sandbox memory limit stops unbounded allocations.
    //
    // Same cap and script as C++. The allocator records the sandbox error as a
    // pending `RuntimeErrorSignal` (a Rust port cannot throw from a deep
    // allocator); the interpreter raises it at the next instruction boundary.
    {
        let mut host = new_host();
        host.set_memory_limit(2 * 1024 * 1024);
        let r = host.eval_string(
            "local t = {} for i = 1, 500000 do t[i] = {i, i+1, i+2, i+3} end",
            "=sandbox_memory",
            &[],
        );
        let ok = !r.ok && r.error_message.contains("memory");
        record_result(
            summary,
            verbose,
            "sandbox_memory_limit",
            ok,
            &r.error_message,
        );
    }

    // Module 1 unit test: lexer tokenization and line tracking.
    {
        let src = "-- header comment\n\
                   local x: number = 0x1A_2B + 0b1010_0101\n\
                   local s = `hello {x + 1} mid {x * 2} tail`\n\
                   x += 10; x //= 3; x ..= 'z'\n";
        let mut lex = Lexer::with_chunk_name(src, "=lexer_unit");
        let toks = lex.tokenize_all();
        let mut has_interp_begin = false;
        let mut has_interp_mid = false;
        let mut has_interp_end = false;
        let mut has_floor_div_eq = false;
        let mut has_concat_eq = false;
        let mut ok = false;
        if let Ok(toks) = &toks {
            for tk in toks {
                match tk.kind {
                    TokKind::InterpBegin => has_interp_begin = true,
                    TokKind::InterpMid => has_interp_mid = true,
                    TokKind::InterpEnd => has_interp_end = true,
                    TokKind::FloorDivEq => has_floor_div_eq = true,
                    TokKind::ConcatEq => has_concat_eq = true,
                    _ => {}
                }
            }
            ok = !toks.is_empty()
                && toks.last().map(|t| t.kind) == Some(TokKind::Eof)
                && toks.last().map(|t| t.line >= 4).unwrap_or(false)
                && has_interp_begin
                && has_interp_mid
                && has_interp_end
                && has_floor_div_eq
                && has_concat_eq;
        }
        record_result(summary, verbose, "module1_lexer_token_stream", ok, "");
    }

    // Module 1 unit test: escape sequences (\x, \u{}, \z, \ddd).
    {
        let mut lex = Lexer::with_chunk_name("'\\x41\\u{42}\\067\\z   \n   D'", "=lex_esc");
        let ok = match lex.next_token() {
            Ok(t) => t.kind == TokKind::String && t.lexeme == b"ABCD",
            Err(_) => false,
        };
        record_result(summary, verbose, "module1_lexer_escapes", ok, "");
    }

    // Module 1 unit test: multi-equals long bracket comments and strings.
    {
        let mut lex = Lexer::with_chunk_name(
            "--[===[ ignored ]==] still comment ]===]\n[==[raw ]=] text]==]",
            "=lex_long",
        );
        let ok = match lex.next_token() {
            Ok(t) => t.kind == TokKind::String && t.lexeme == b"raw ]=] text" && t.line == 2,
            Err(_) => false,
        };
        record_result(summary, verbose, "module1_lexer_long_brackets", ok, "");
    }

    // Module 2 unit test: parser to AST and type grammar.
    {
        let src = "export type Node<T = number> = { read val: T, next: Node<T>? }\n\
                   @native local function compute<A, B>(a: A, ...: B): (number, string)\n\
                       local acc = if true then 10 elseif false then 20 else 30\n\
                       acc += 5\n\
                       return acc :: number, `res={acc}`\n\
                   end\n";
        let mut lex = Lexer::with_chunk_name(src, "=parser_unit");
        let parsed = match Parser::new(&mut lex) {
            Ok(mut parser) => parser.parse_chunk(),
            Err(e) => Err(e),
        };
        let ok = match &parsed {
            Ok(ast) => {
                let dumped = Parser::dump_ast(ast);
                ast.body.as_ref().map(|b| b.stmts.len()) == Some(2)
                    && dumped.contains("ExportType Node")
                    && dumped.contains("LocalFunc compute")
            }
            Err(_) => false,
        };
        record_result(summary, verbose, "module2_parser_ast_and_types", ok, "");
    }

    // Module 2 unit test: syntax error reporting with line number.
    {
        let mut lex = Lexer::with_chunk_name("local x = 1\nbreak\n", "=err_break");
        let parsed = match Parser::new(&mut lex) {
            Ok(mut parser) => parser.parse_chunk(),
            Err(e) => Err(e),
        };
        let caught_break_outside_loop = parsed.err().map(|e| e.line == 2).unwrap_or(false);
        record_result(
            summary,
            verbose,
            "module2_parser_break_validation",
            caught_break_outside_loop,
            "",
        );
    }

    // Module 3 unit test: scope resolver and captured variable analysis.
    {
        let src = "local uncaptured = 10\n\
                   local capturedOuter = 20\n\
                   local function level1(p1)\n\
                       local capturedMid = 30\n\
                       return function(p2)\n\
                           return capturedOuter + capturedMid + p1 + p2\n\
                       end\n\
                   end\n\
                   return uncaptured\n";
        let mut lex = Lexer::with_chunk_name(src, "=resolver_unit");
        let parsed = match Parser::new(&mut lex) {
            Ok(mut parser) => parser.parse_chunk(),
            Err(e) => Err(e),
        };
        let ok = match parsed {
            Ok(mut ast) => {
                let mut resolver = ScopeResolver::new("=resolver_unit");
                if resolver.resolve_chunk(&mut ast).is_err() {
                    false
                } else {
                    let stmts = ast.body.as_ref().map(|b| b.stmts.as_slice()).unwrap_or(&[]);
                    let s0 = stmts.first();
                    let s1 = stmts.get(1);
                    let s2 = stmts.get(2);
                    let s0_uncaptured = s0.and_then(|s| s.vars.first()).map(|v| !v.is_captured);
                    let s1_captured = s1.and_then(|s| s.vars.first()).map(|v| v.is_captured);
                    let param_captured = s2
                        .and_then(|s| s.func_body.as_ref())
                        .and_then(|f| f.params.first())
                        .map(|p| p.is_captured);
                    let upvals_ok = s2
                        .and_then(|s| s.func_body.as_ref())
                        .map(|f| f.resolved_upvals.len() == 1 && f.resolved_upvals[0].in_stack);
                    s0_uncaptured == Some(true)
                        && s1_captured == Some(true)
                        && param_captured == Some(true)
                        && upvals_ok == Some(true)
                }
            }
            Err(_) => false,
        };
        record_result(summary, verbose, "module3_scope_resolver_captures", ok, "");
    }

    // Module 3 unit test: reject '...' in a non-vararg function.
    {
        let mut lex = Lexer::with_chunk_name(
            "local function noVararg(a, b) return ... end",
            "=err_vararg",
        );
        let parsed = match Parser::new(&mut lex) {
            Ok(mut parser) => parser.parse_chunk(),
            Err(e) => Err(e),
        };
        let caught_invalid_vararg = match parsed {
            Ok(mut ast) => ScopeResolver::new("=err_vararg")
                .resolve_chunk(&mut ast)
                .is_err(),
            Err(_) => true,
        };
        record_result(
            summary,
            verbose,
            "module3_resolver_vararg_check",
            caught_invalid_vararg,
            "",
        );
    }

    // Module 4 unit test: bytecode compiler, constant folding and disassembly.
    {
        let mut host = new_host();
        let proto = host.compile(
            "return (10 + 20 * 3), ('hello' .. ' ' .. 'world')",
            "=fold_unit",
        );
        let mut has_load_int_70 = false;
        let mut dis = String::new();
        if let Ok(proto_ref) = proto {
            if let Some(p) = host.state().proto(proto_ref) {
                for ins in &p.code {
                    if ins.op == Op::LoadInt && ins.b == 70 {
                        has_load_int_70 = true;
                    }
                }
                dis = BytecodeCompiler::disassemble(p, false, |r| host.state().proto(r));
            }
        }
        let ok = has_load_int_70 && !dis.is_empty() && dis.contains("RETURN");
        record_result(
            summary,
            verbose,
            "module4_compiler_const_folding_and_disasm",
            ok,
            "",
        );
    }

    // Module 6 unit test: incremental GC, string interning and weak keys.
    {
        let mut host = new_host();
        let (s1, s2) = {
            let state = host.state_mut();
            (
                state.intern_string(b"shared_identifier_string"),
                state.intern_string(b"shared_identifier_string"),
            )
        };
        let intern_identity = s1 == s2;

        let r = host.eval_string(
            "local wk = setmetatable({}, { __mode = 'k' })\n\
             local wkv = setmetatable({}, { __mode = 'kv' })\n\
             local strongKey = {}\n\
             wk[strongKey] = 'persistent'\n\
             do\n\
                 local ephemeralKey = {}\n\
                 wk[ephemeralKey] = 'transient'\n\
                 wkv[ephemeralKey] = {}\n\
             end\n\
             collectgarbage()\n\
             local countWk = 0\n\
             for k, v in pairs(wk) do countWk += 1 end\n\
             local countWkv = 0\n\
             for k, v in pairs(wkv) do countWkv += 1 end\n\
             return countWk, countWkv, wk[strongKey]\n",
            "=gc_unit",
            &[],
        );
        let gc_ok = intern_identity
            && r.ok
            && r.values.len() == 3
            && matches!(r.values[0], Value::Number(n) if n == 1.0)
            && matches!(r.values[1], Value::Number(n) if n == 0.0)
            && value_string_bytes(&host, r.values[2]) == Some(b"persistent".as_slice());
        record_result(
            summary,
            verbose,
            "module6_gc_intern_and_weak_tables",
            gc_ok,
            &r.error_message,
        );
    }

    // Module 6 unit test: multi-step incremental GC during allocations.
    {
        let mut host = new_host();
        {
            let state = host.state_mut();
            for _ in 0..30 {
                let _ = state.new_table(8, 4);
                state.step_gc(16);
            }
            state.collect_garbage();
        }
        let ok = host.state().gc_phase == GCPhase::Idle;
        record_result(summary, verbose, "module6_incremental_gc_steps", ok, "");
    }

    // End-to-end algorithm tests.
    run_e2e_tests(summary, verbose);
}

/// The end-to-end algorithm scripts (quicksort, sieve, OOP, coroutines, ...).
fn run_e2e_tests(summary: &mut SuiteSummary, verbose: bool) {
    {
        let mut host = new_host();
        let r = host.eval_string(
            r##"
            local function quicksort(arr: {number}, lo: number, hi: number)
                if lo >= hi then return end
                local pivot = arr[(lo + hi) // 2]
                local i, j = lo, hi
                while i <= j do
                    while arr[i] < pivot do i += 1 end
                    while arr[j] > pivot do j -= 1 end
                    if i <= j then
                        arr[i], arr[j] = arr[j], arr[i]
                        i += 1
                        j -= 1
                    end
                end
                if lo < j then quicksort(arr, lo, j) end
                if i < hi then quicksort(arr, i, hi) end
            end
            local data = { 34, 7, 23, 32, 5, 62, 78, 1, 99, 12, 45, 8 }
            quicksort(data, 1, #data)
            return table.concat(data, ",")
        "##,
            "=e2e_quicksort_in_place",
            &[],
        );
        let ok = r.ok
            && first_value_bytes(&mut host, &r).as_deref()
                == Some(b"1,5,7,8,12,23,32,34,45,62,78,99".as_slice());
        record_result(
            summary,
            verbose,
            "e2e_quicksort_in_place",
            ok,
            &r.error_message,
        );
    }

    {
        let mut host = new_host();
        let r = host.eval_string(
            r##"
            local function sieve(limit: number): number
                local isPrime = table.create(limit, true)
                isPrime[1] = false
                local p = 2
                while p * p <= limit do
                    if isPrime[p] then
                        for multiple = p * p, limit, p do
                            isPrime[multiple] = false
                        end
                    end
                    p += 1
                end
                local count = 0
                for i = 2, limit do
                    if isPrime[i] then count += 1 end
                end
                return count
            end
            return sieve(500)
        "##,
            "=e2e_prime_sieve_500",
            &[],
        );
        let ok = r.ok && first_value_number(&r) == Some(95.0);
        record_result(
            summary,
            verbose,
            "e2e_prime_sieve_500",
            ok,
            &r.error_message,
        );
    }

    {
        let mut host = new_host();
        let r = host.eval_string(
            r##"
            local Account = {}
            Account.__index = Account

            function Account.new(owner: string, balance: number)
                return setmetatable({ owner = owner, balance = balance }, Account)
            end

            function Account:deposit(amount: number)
                self.balance += amount
                return self.balance
            end

            function Account:withdraw(amount: number)
                assert(amount <= self.balance, "insufficient funds")
                self.balance -= amount
                return self.balance
            end

            function Account:__tostring()
                return `{self.owner}:{self.balance}`
            end

            local VipAccount = setmetatable({}, { __index = Account })
            VipAccount.__index = VipAccount
            VipAccount.__tostring = Account.__tostring

            function VipAccount.new(owner: string, balance: number, bonus: number)
                local self = Account.new(owner, balance)
                self.bonus = bonus
                return setmetatable(self, VipAccount)
            end

            function VipAccount:deposit(amount: number)
                return Account.deposit(self, amount + self.bonus)
            end

            local v = VipAccount.new("Olivia", 100, 15)
            v:deposit(50)
            v:withdraw(40)
            return tostring(v)
        "##,
            "=e2e_oop_inheritance_metatables",
            &[],
        );
        let ok =
            r.ok && first_value_bytes(&mut host, &r).as_deref() == Some(b"Olivia:125".as_slice());
        record_result(
            summary,
            verbose,
            "e2e_oop_inheritance_metatables",
            ok,
            &r.error_message,
        );
    }

    {
        let mut host = new_host();
        let r = host.eval_string(
            r##"
            -- Coroutine tree traversal generator
            local function makeNode(val, left, right)
                return { val = val, left = left, right = right }
            end

            local function emitInOrder(node)
                if not node then return end
                emitInOrder(node.left)
                coroutine.yield(node.val)
                emitInOrder(node.right)
            end

            local tree = makeNode(4,
                makeNode(2, makeNode(1), makeNode(3)),
                makeNode(6, makeNode(5), makeNode(7))
            )

            local iter = coroutine.wrap(function()
                emitInOrder(tree)
            end)

            local out = {}
            for v in iter do
                table.insert(out, tostring(v))
            end
            return table.concat(out, "-")
        "##,
            "=e2e_coroutine_tree_generator",
            &[],
        );
        let ok = r.ok
            && first_value_bytes(&mut host, &r).as_deref() == Some(b"1-2-3-4-5-6-7".as_slice());
        record_result(
            summary,
            verbose,
            "e2e_coroutine_tree_generator",
            ok,
            &r.error_message,
        );
    }

    {
        let mut host = new_host();
        let r = host.eval_string(
            r##"
            -- Binary packet encoder & decoder using Luau buffer + bit32 + vector
            local buf = buffer.create(64)
            local magic = 0x434C564D -- 'CLVM'
            buffer.writeu32(buf, 0, magic)
            buffer.writeu16(buf, 4, 512)
            buffer.writei16(buf, 6, -256)

            local pos = vector.create(12.5, -6.25, 100.0)
            buffer.writef32(buf, 8, pos.x)
            buffer.writef32(buf, 12, pos.y)
            buffer.writef32(buf, 16, pos.z)

            -- Pack 4 bitfields into offset 20 (32 bits total: 5 + 7 + 12 + 8)
            buffer.writebits(buf, 20 * 8 + 0,  5,  19)
            buffer.writebits(buf, 20 * 8 + 5,  7,  99)
            buffer.writebits(buf, 20 * 8 + 12, 12, 2047)
            buffer.writebits(buf, 20 * 8 + 24, 8,  250)

            buffer.writestring(buf, 24, "PAYLOAD_OK")

            -- Decode and verify every field
            local m2   = buffer.readu32(buf, 0)
            local u16  = buffer.readu16(buf, 4)
            local i16  = buffer.readi16(buf, 6)
            local pos2 = vector.create(
                buffer.readf32(buf, 8),
                buffer.readf32(buf, 12),
                buffer.readf32(buf, 16)
            )
            local bf1 = buffer.readbits(buf, 20 * 8 + 0,  5)
            local bf2 = buffer.readbits(buf, 20 * 8 + 5,  7)
            local bf3 = buffer.readbits(buf, 20 * 8 + 12, 12)
            local bf4 = buffer.readbits(buf, 20 * 8 + 24, 8)
            local tag = buffer.readstring(buf, 24, 10)

            assert(m2 == magic, "magic mismatch")
            assert(u16 == 512 and i16 == -256, "int16 mismatch")
            assert(pos2 == pos, "vector mismatch")
            assert(bf1 == 19 and bf2 == 99 and bf3 == 2047 and bf4 == 250, "bitfield mismatch")
            assert(tag == "PAYLOAD_OK", "payload mismatch")
            return `{tag}:{bf1},{bf2},{bf3},{bf4}`
        "##,
            "=e2e_buffer_bitfield_packet_codec",
            &[],
        );
        let ok = r.ok
            && first_value_bytes(&mut host, &r).as_deref()
                == Some(b"PAYLOAD_OK:19,99,2047,250".as_slice());
        record_result(
            summary,
            verbose,
            "e2e_buffer_bitfield_packet_codec",
            ok,
            &r.error_message,
        );
    }

    {
        let mut host = new_host();
        let r = host.eval_string(
            r##"
            -- Debug introspection & traceback verification
            local function innerTarget(a: number, b: number, ...: any)
                local src, line, name, nparams, isvar = debug.info(1, "slna")
                local tb = debug.traceback("trace_header", 1)
                return `{name}:{nparams}:{isvar}:{string.find(tb, "trace_header") ~= nil}`
            end
            local function outerCaller()
                return innerTarget(10, 20, "extra")
            end
            return outerCaller()
        "##,
            "=e2e_debug_info_and_traceback",
            &[],
        );
        let ok = r.ok
            && first_value_bytes(&mut host, &r).as_deref()
                == Some(b"innerTarget:2:true:true".as_slice());
        record_result(
            summary,
            verbose,
            "e2e_debug_info_and_traceback",
            ok,
            &r.error_message,
        );
    }

    {
        let mut host = new_host();
        let r = host.eval_string(
            r##"
            -- Deep closure environment & upvalue mutation across multiple coroutines
            local function createSharedBank(initial: number)
                local vault = initial
                local history = {}

                local function makeWorker(tag: string, delta: number, steps: number)
                    return coroutine.create(function()
                        for i = 1, steps do
                            vault += delta
                            table.insert(history, `{tag}{i}={vault}`)
                            coroutine.yield(vault)
                        end
                        return vault
                    end)
                end

                return makeWorker, function() return vault, #history end
            end

            local makeWorker, inspect = createSharedBank(100)
            local wA = makeWorker("A", 10, 3)
            local wB = makeWorker("B", -5, 3)

            for round = 1, 3 do
                assert(coroutine.resume(wA))
                assert(coroutine.resume(wB))
            end

            local finalVault, histLen = inspect()
            return `{finalVault},{histLen}`
        "##,
            "=e2e_multi_coroutine_shared_upvalues",
            &[],
        );
        let ok = r.ok && first_value_bytes(&mut host, &r).as_deref() == Some(b"115,6".as_slice());
        record_result(
            summary,
            verbose,
            "e2e_multi_coroutine_shared_upvalues",
            ok,
            &r.error_message,
        );
    }

    {
        let mut host = new_host();
        let r = host.eval_string(
            r##"
            -- Complex Lua pattern parser: Mini INI / Key-Value configuration parser
            local configText = [[
                # Server Configuration
                [network]
                host = "127.0.0.1"
                port = 8080

                [limits]
                max_clients = 256
                mode = "strict"
            ]]

            local sections = {}
            local currentSection = "root"
            sections[currentSection] = {}

            for rawLine in string.gmatch(configText, "[^\r\n]+") do
                local line = string.match(rawLine, "^%s*(.-)%s*$")
                if line ~= "" and string.sub(line, 1, 1) ~= "#" then
                    local sec = string.match(line, "^%[([%w_]+)%]$")
                    if sec then
                        currentSection = sec
                        sections[currentSection] = sections[currentSection] or {}
                    else
                        local k, v = string.match(line, "^([%w_]+)%s*=%s*(.+)$")
                        if k and v then
                            local unquoted = string.match(v, '^"(.*)"$')
                            if unquoted then
                                sections[currentSection][k] = unquoted
                            else
                                sections[currentSection][k] = tonumber(v) or v
                            end
                        end
                    end
                end
            end

            return `{sections.network.host}:{sections.network.port}:{sections.limits.max_clients}:{sections.limits.mode}`
        "##,
            "=e2e_ini_parser_string_patterns",
            &[],
        );
        let ok = r.ok
            && first_value_bytes(&mut host, &r).as_deref()
                == Some(b"127.0.0.1:8080:256:strict".as_slice());
        record_result(
            summary,
            verbose,
            "e2e_ini_parser_string_patterns",
            ok,
            &r.error_message,
        );
    }

    {
        let mut host = new_host();
        let r = host.eval_string(
            r##"
            -- 3D Vector ray-sphere intersection test
            local rayOrigin = vector.create(0, 0, -10)
            local rayDir    = vector.normalize(vector.create(0, 0, 1))
            local sphereCenter = vector.create(0, 0, 0)
            local sphereRadius = 2.0

            local oc = rayOrigin - sphereCenter
            local a = vector.dot(rayDir, rayDir)
            local b = 2.0 * vector.dot(oc, rayDir)
            local c = vector.dot(oc, oc) - sphereRadius * sphereRadius
            local discriminant = b * b - 4 * a * c
            local tHit = (-b - math.sqrt(discriminant)) / (2.0 * a)
            local hitPoint = rayOrigin + rayDir * tHit
            return `{tHit},{hitPoint.x},{hitPoint.y},{hitPoint.z}`
        "##,
            "=e2e_vector_ray_sphere_intersection",
            &[],
        );
        let ok =
            r.ok && first_value_bytes(&mut host, &r).as_deref() == Some(b"8,0,0,-2".as_slice());
        record_result(
            summary,
            verbose,
            "e2e_vector_ray_sphere_intersection",
            ok,
            &r.error_message,
        );
    }
}

/// Every script case from the C++ `addCoreConformanceTests`, in source order.
fn script_cases() -> Vec<ScriptTestCase> {
    vec![
        ScriptTestCase {
            name: "lex_int",
            code: r#"return 42"#,
            expected: r#"42"#,
        },
        ScriptTestCase {
            name: "lex_neg_int",
            code: r#"return -12345"#,
            expected: r#"-12345"#,
        },
        ScriptTestCase {
            name: "lex_float",
            code: r#"return 3.5 + 0.25"#,
            expected: r#"3.75"#,
        },
        ScriptTestCase {
            name: "lex_leading_dot",
            code: r#"return .5 + .25"#,
            expected: r#"0.75"#,
        },
        ScriptTestCase {
            name: "lex_sci_pos",
            code: r#"return 1.5e3"#,
            expected: r#"1500"#,
        },
        ScriptTestCase {
            name: "lex_sci_neg",
            code: r#"return 2500e-2"#,
            expected: r#"25"#,
        },
        ScriptTestCase {
            name: "lex_underscores_dec",
            code: r#"return 1_000_000 + 2_500"#,
            expected: r#"1002500"#,
        },
        ScriptTestCase {
            name: "lex_hex_basic",
            code: r#"return 0xFF + 0x10"#,
            expected: r#"271"#,
        },
        ScriptTestCase {
            name: "lex_hex_upper",
            code: r#"return 0XDEAD_BEEF > 0"#,
            expected: r#"true"#,
        },
        ScriptTestCase {
            name: "lex_hex_underscore",
            code: r#"return 0x10_00"#,
            expected: r#"4096"#,
        },
        ScriptTestCase {
            name: "lex_hex_frac_exp",
            code: r#"return 0x1.8p1"#,
            expected: r#"3"#,
        },
        ScriptTestCase {
            name: "lex_bin_basic",
            code: r#"return 0b101010"#,
            expected: r#"42"#,
        },
        ScriptTestCase {
            name: "lex_bin_underscore",
            code: r#"return 0B1111_0000"#,
            expected: r#"240"#,
        },
        ScriptTestCase {
            name: "lex_str_single",
            code: r#"return 'hello world'"#,
            expected: r#"hello world"#,
        },
        ScriptTestCase {
            name: "lex_str_double",
            code: r#"return "luau vm""#,
            expected: r#"luau vm"#,
        },
        ScriptTestCase {
            name: "lex_str_escapes",
            code: r#"return #('\n\t\r\\\'\"\a\b\f\v')"#,
            expected: r#"10"#,
        },
        ScriptTestCase {
            name: "lex_str_hex_esc",
            code: r#"return '\x41\x42\x43'"#,
            expected: r#"ABC"#,
        },
        ScriptTestCase {
            name: "lex_str_dec_esc",
            code: r#"return '\065\066\067'"#,
            expected: r#"ABC"#,
        },
        ScriptTestCase {
            name: "lex_str_utf8_esc_ascii",
            code: r#"return '\u{48}\u{69}'"#,
            expected: r#"Hi"#,
        },
        ScriptTestCase {
            name: "lex_str_utf8_esc_multibyte",
            code: r#"return #('\u{20AC}')"#,
            expected: r#"3"#,
        },
        ScriptTestCase {
            name: "lex_str_z_escape",
            code: r#"return 'abc\z   
   def'"#,
            expected: r#"abcdef"#,
        },
        ScriptTestCase {
            name: "lex_long_str_0",
            code: r#"return [[hello
world]]"#,
            expected: r#"hello
world"#,
        },
        ScriptTestCase {
            name: "lex_long_str_1",
            code: r#"return [=[a [[b]] c]=]"#,
            expected: r#"a [[b]] c"#,
        },
        ScriptTestCase {
            name: "lex_long_str_3",
            code: r#"return [===[x]=]y]===]"#,
            expected: r#"x]=]y"#,
        },
        ScriptTestCase {
            name: "lex_long_str_leading_nl",
            code: r#"return #[[
abc]]"#,
            expected: r#"3"#,
        },
        ScriptTestCase {
            name: "lex_comments_line",
            code: r#"-- comment
local x = 10 -- trailing
return x"#,
            expected: r#"10"#,
        },
        ScriptTestCase {
            name: "lex_comments_long",
            code: r#"--[[ multi
line ]] local y = 20 --[==[ end ]==] return y"#,
            expected: r#"20"#,
        },
        ScriptTestCase {
            name: "lex_interp_simple",
            code: r#"return `plain backtick`"#,
            expected: r#"plain backtick"#,
        },
        ScriptTestCase {
            name: "lex_interp_one",
            code: r#"local x = 7 return `val={x}!`"#,
            expected: r#"val=7!"#,
        },
        ScriptTestCase {
            name: "lex_interp_multi",
            code: r#"local a, b = 'luau', 100 return `{a}:{b + 23}`"#,
            expected: r#"luau:123"#,
        },
        ScriptTestCase {
            name: "lex_interp_nested_table",
            code: r#"local t = {k = 'ok'} return `res={t['k']}`"#,
            expected: r#"res=ok"#,
        },
        ScriptTestCase {
            name: "lex_interp_nested_interp",
            code: r#"local x = 5 return `outer {`inner {x * 2}`}`"#,
            expected: r#"outer inner 10"#,
        },
        ScriptTestCase {
            name: "lex_booleans",
            code: r#"return tostring(true) .. ',' .. tostring(false)"#,
            expected: r#"true,false"#,
        },
        ScriptTestCase {
            name: "lex_nil",
            code: r#"return tostring(nil)"#,
            expected: r#"nil"#,
        },
        ScriptTestCase {
            name: "lex_semi_separators",
            code: r#"local a = 1; local b = 2;; return a + b;"#,
            expected: r#"3"#,
        },
        ScriptTestCase {
            name: "lex_num_series_1",
            code: r#"return 111 + 0x1 + 0b101"#,
            expected: r#"117"#,
        },
        ScriptTestCase {
            name: "lex_num_series_2",
            code: r#"return 222 + 0x2 + 0b101"#,
            expected: r#"229"#,
        },
        ScriptTestCase {
            name: "lex_num_series_3",
            code: r#"return 333 + 0x3 + 0b101"#,
            expected: r#"341"#,
        },
        ScriptTestCase {
            name: "lex_num_series_4",
            code: r#"return 444 + 0x4 + 0b101"#,
            expected: r#"453"#,
        },
        ScriptTestCase {
            name: "lex_num_series_5",
            code: r#"return 555 + 0x5 + 0b101"#,
            expected: r#"565"#,
        },
        ScriptTestCase {
            name: "lex_num_series_6",
            code: r#"return 666 + 0x6 + 0b101"#,
            expected: r#"677"#,
        },
        ScriptTestCase {
            name: "lex_num_series_7",
            code: r#"return 777 + 0x7 + 0b101"#,
            expected: r#"789"#,
        },
        ScriptTestCase {
            name: "lex_num_series_8",
            code: r#"return 888 + 0x8 + 0b101"#,
            expected: r#"901"#,
        },
        ScriptTestCase {
            name: "lex_num_series_9",
            code: r#"return 999 + 0x9 + 0b101"#,
            expected: r#"1013"#,
        },
        ScriptTestCase {
            name: "lex_num_series_10",
            code: r#"return 1110 + 0x10 + 0b101"#,
            expected: r#"1131"#,
        },
        ScriptTestCase {
            name: "lex_num_series_11",
            code: r#"return 1221 + 0x11 + 0b101"#,
            expected: r#"1243"#,
        },
        ScriptTestCase {
            name: "lex_num_series_12",
            code: r#"return 1332 + 0x12 + 0b101"#,
            expected: r#"1355"#,
        },
        ScriptTestCase {
            name: "lex_num_series_13",
            code: r#"return 1443 + 0x13 + 0b101"#,
            expected: r#"1467"#,
        },
        ScriptTestCase {
            name: "lex_num_series_14",
            code: r#"return 1554 + 0x14 + 0b101"#,
            expected: r#"1579"#,
        },
        ScriptTestCase {
            name: "lex_num_series_15",
            code: r#"return 1665 + 0x15 + 0b101"#,
            expected: r#"1691"#,
        },
        ScriptTestCase {
            name: "arith_add_sub",
            code: r#"return 100 + 50 - 25"#,
            expected: r#"125"#,
        },
        ScriptTestCase {
            name: "arith_mul_div",
            code: r#"return 12 * 8 / 4"#,
            expected: r#"24"#,
        },
        ScriptTestCase {
            name: "arith_idiv_pos",
            code: r#"return 17 // 5"#,
            expected: r#"3"#,
        },
        ScriptTestCase {
            name: "arith_idiv_neg",
            code: r#"return -17 // 5"#,
            expected: r#"-4"#,
        },
        ScriptTestCase {
            name: "arith_mod_pos",
            code: r#"return 17 % 5"#,
            expected: r#"2"#,
        },
        ScriptTestCase {
            name: "arith_mod_neg",
            code: r#"return -17 % 5"#,
            expected: r#"3"#,
        },
        ScriptTestCase {
            name: "arith_pow_right_assoc",
            code: r#"return 2 ^ 3 ^ 2"#,
            expected: r#"512"#,
        },
        ScriptTestCase {
            name: "arith_unary_minus_prec",
            code: r#"return -2 ^ 2"#,
            expected: r#"-4"#,
        },
        ScriptTestCase {
            name: "arith_precedence_mix",
            code: r#"return 2 + 3 * 4 ^ 2 - 10 // 3"#,
            expected: r#"47"#,
        },
        ScriptTestCase {
            name: "arith_str_coercion",
            code: r#"return '10' + '20.5' * 2"#,
            expected: r#"51"#,
        },
        ScriptTestCase {
            name: "cmp_eq_neq",
            code: r#"return tostring(5 == 5) .. ',' .. tostring(5 ~= 6) .. ',' .. tostring(5 == '5')"#,
            expected: r#"true,true,false"#,
        },
        ScriptTestCase {
            name: "cmp_order_num",
            code: r#"return tostring(3 < 5) .. ',' .. tostring(5 <= 5) .. ',' .. tostring(7 > 2) .. ',' .. tostring(7 >= 8)"#,
            expected: r#"true,true,true,false"#,
        },
        ScriptTestCase {
            name: "cmp_order_str",
            code: r#"return tostring('abc' < 'abd') .. ',' .. tostring('z' > 'a')"#,
            expected: r#"true,true"#,
        },
        ScriptTestCase {
            name: "logic_and_or",
            code: r#"return (nil or 42) + (true and 8 or 99)"#,
            expected: r#"50"#,
        },
        ScriptTestCase {
            name: "logic_false_ vs_nil",
            code: r#"return tostring(false and 10) .. ',' .. tostring(nil or false)"#,
            expected: r#"false,false"#,
        },
        ScriptTestCase {
            name: "logic_short_circuit",
            code: r#"local x = 0 local _ = (true or (function() x = 99 return true end)()) local _ = (false and (function() x = 88 return true end)()) return x"#,
            expected: r#"0"#,
        },
        ScriptTestCase {
            name: "logic_not",
            code: r#"return tostring(not nil) .. ',' .. tostring(not false) .. ',' .. tostring(not 0) .. ',' .. tostring(not '')"#,
            expected: r#"true,true,false,false"#,
        },
        ScriptTestCase {
            name: "concat_right_assoc",
            code: r#"return 'a' .. 'b' .. 'c' .. 123"#,
            expected: r#"abc123"#,
        },
        ScriptTestCase {
            name: "if_expr_basic",
            code: r#"local x = 10 return if x > 5 then 'big' else 'small'"#,
            expected: r#"big"#,
        },
        ScriptTestCase {
            name: "if_expr_elseif",
            code: r#"local function grade(s) return if s >= 90 then 'A' elseif s >= 80 then 'B' elseif s >= 70 then 'C' else 'F' end return grade(95)..grade(82)..grade(71)..grade(50)"#,
            expected: r#"ABCF"#,
        },
        ScriptTestCase {
            name: "if_expr_nested",
            code: r#"local a, b = true, false return if a then (if b then 1 else 2) else 3"#,
            expected: r#"2"#,
        },
        ScriptTestCase {
            name: "if_expr_falsy_then",
            code: r#"return tostring(if true then false else true)"#,
            expected: r#"false"#,
        },
        ScriptTestCase {
            name: "arith_combo_1",
            code: r#"local a, b = 10, 3 return (a * b) - (a // b) + (a % b)"#,
            expected: r#"28"#,
        },
        ScriptTestCase {
            name: "arith_combo_2",
            code: r#"local a, b = 17, 4 return (a * b) - (a // b) + (a % b)"#,
            expected: r#"65"#,
        },
        ScriptTestCase {
            name: "arith_combo_3",
            code: r#"local a, b = 24, 5 return (a * b) - (a // b) + (a % b)"#,
            expected: r#"120"#,
        },
        ScriptTestCase {
            name: "arith_combo_4",
            code: r#"local a, b = 31, 6 return (a * b) - (a // b) + (a % b)"#,
            expected: r#"182"#,
        },
        ScriptTestCase {
            name: "arith_combo_5",
            code: r#"local a, b = 38, 2 return (a * b) - (a // b) + (a % b)"#,
            expected: r#"57"#,
        },
        ScriptTestCase {
            name: "arith_combo_6",
            code: r#"local a, b = 45, 3 return (a * b) - (a // b) + (a % b)"#,
            expected: r#"120"#,
        },
        ScriptTestCase {
            name: "arith_combo_7",
            code: r#"local a, b = 52, 4 return (a * b) - (a // b) + (a % b)"#,
            expected: r#"195"#,
        },
        ScriptTestCase {
            name: "arith_combo_8",
            code: r#"local a, b = 59, 5 return (a * b) - (a // b) + (a % b)"#,
            expected: r#"288"#,
        },
        ScriptTestCase {
            name: "arith_combo_9",
            code: r#"local a, b = 66, 6 return (a * b) - (a // b) + (a % b)"#,
            expected: r#"385"#,
        },
        ScriptTestCase {
            name: "arith_combo_10",
            code: r#"local a, b = 73, 2 return (a * b) - (a // b) + (a % b)"#,
            expected: r#"111"#,
        },
        ScriptTestCase {
            name: "arith_combo_11",
            code: r#"local a, b = 80, 3 return (a * b) - (a // b) + (a % b)"#,
            expected: r#"216"#,
        },
        ScriptTestCase {
            name: "arith_combo_12",
            code: r#"local a, b = 87, 4 return (a * b) - (a // b) + (a % b)"#,
            expected: r#"330"#,
        },
        ScriptTestCase {
            name: "arith_combo_13",
            code: r#"local a, b = 94, 5 return (a * b) - (a // b) + (a % b)"#,
            expected: r#"456"#,
        },
        ScriptTestCase {
            name: "arith_combo_14",
            code: r#"local a, b = 101, 6 return (a * b) - (a // b) + (a % b)"#,
            expected: r#"595"#,
        },
        ScriptTestCase {
            name: "arith_combo_15",
            code: r#"local a, b = 108, 2 return (a * b) - (a // b) + (a % b)"#,
            expected: r#"162"#,
        },
        ScriptTestCase {
            name: "arith_combo_16",
            code: r#"local a, b = 115, 3 return (a * b) - (a // b) + (a % b)"#,
            expected: r#"308"#,
        },
        ScriptTestCase {
            name: "arith_combo_17",
            code: r#"local a, b = 122, 4 return (a * b) - (a // b) + (a % b)"#,
            expected: r#"460"#,
        },
        ScriptTestCase {
            name: "arith_combo_18",
            code: r#"local a, b = 129, 5 return (a * b) - (a // b) + (a % b)"#,
            expected: r#"624"#,
        },
        ScriptTestCase {
            name: "arith_combo_19",
            code: r#"local a, b = 136, 6 return (a * b) - (a // b) + (a % b)"#,
            expected: r#"798"#,
        },
        ScriptTestCase {
            name: "arith_combo_20",
            code: r#"local a, b = 143, 2 return (a * b) - (a // b) + (a % b)"#,
            expected: r#"216"#,
        },
        ScriptTestCase {
            name: "assign_swap",
            code: r#"local a, b, c = 1, 2, 3 a, b, c = c, a, b return `{a},{b},{c}`"#,
            expected: r#"3,1,2"#,
        },
        ScriptTestCase {
            name: "conformance_extra_1",
            code: r#"local b = buffer.create(16) buffer.writei32(b, 0, 100) local v = vector.create(1, 2, 3) return `{buffer.readi32(b, 0)}:{v.x + v.y + v.z}`"#,
            expected: r#"100:6"#,
        },
        ScriptTestCase {
            name: "conformance_extra_2",
            code: r#"local b = buffer.create(16) buffer.writei32(b, 0, 200) local v = vector.create(2, 4, 6) return `{buffer.readi32(b, 0)}:{v.x + v.y + v.z}`"#,
            expected: r#"200:12"#,
        },
        ScriptTestCase {
            name: "conformance_extra_3",
            code: r#"local b = buffer.create(16) buffer.writei32(b, 0, 300) local v = vector.create(3, 6, 9) return `{buffer.readi32(b, 0)}:{v.x + v.y + v.z}`"#,
            expected: r#"300:18"#,
        },
        ScriptTestCase {
            name: "conformance_extra_4",
            code: r#"local b = buffer.create(16) buffer.writei32(b, 0, 400) local v = vector.create(4, 8, 12) return `{buffer.readi32(b, 0)}:{v.x + v.y + v.z}`"#,
            expected: r#"400:24"#,
        },
        ScriptTestCase {
            name: "conformance_extra_5",
            code: r#"local b = buffer.create(16) buffer.writei32(b, 0, 500) local v = vector.create(5, 10, 15) return `{buffer.readi32(b, 0)}:{v.x + v.y + v.z}`"#,
            expected: r#"500:30"#,
        },
        ScriptTestCase {
            name: "conformance_extra_6",
            code: r#"local b = buffer.create(16) buffer.writei32(b, 0, 600) local v = vector.create(6, 12, 18) return `{buffer.readi32(b, 0)}:{v.x + v.y + v.z}`"#,
            expected: r#"600:36"#,
        },
        ScriptTestCase {
            name: "conformance_extra_7",
            code: r#"local b = buffer.create(16) buffer.writei32(b, 0, 700) local v = vector.create(7, 14, 21) return `{buffer.readi32(b, 0)}:{v.x + v.y + v.z}`"#,
            expected: r#"700:42"#,
        },
        ScriptTestCase {
            name: "conformance_extra_8",
            code: r#"local b = buffer.create(16) buffer.writei32(b, 0, 800) local v = vector.create(8, 16, 24) return `{buffer.readi32(b, 0)}:{v.x + v.y + v.z}`"#,
            expected: r#"800:48"#,
        },
        ScriptTestCase {
            name: "conformance_extra_9",
            code: r#"local b = buffer.create(16) buffer.writei32(b, 0, 900) local v = vector.create(9, 18, 27) return `{buffer.readi32(b, 0)}:{v.x + v.y + v.z}`"#,
            expected: r#"900:54"#,
        },
        ScriptTestCase {
            name: "conformance_extra_10",
            code: r#"local b = buffer.create(16) buffer.writei32(b, 0, 1000) local v = vector.create(10, 20, 30) return `{buffer.readi32(b, 0)}:{v.x + v.y + v.z}`"#,
            expected: r#"1000:60"#,
        },
        ScriptTestCase {
            name: "conformance_extra_11",
            code: r#"local b = buffer.create(16) buffer.writei32(b, 0, 1100) local v = vector.create(11, 22, 33) return `{buffer.readi32(b, 0)}:{v.x + v.y + v.z}`"#,
            expected: r#"1100:66"#,
        },
        ScriptTestCase {
            name: "conformance_extra_12",
            code: r#"local b = buffer.create(16) buffer.writei32(b, 0, 1200) local v = vector.create(12, 24, 36) return `{buffer.readi32(b, 0)}:{v.x + v.y + v.z}`"#,
            expected: r#"1200:72"#,
        },
        ScriptTestCase {
            name: "assign_table_swap",
            code: r#"local t = {10, 20} local i = 1 i, t[i] = 2, 99 return `{i},{t[1]},{t[2]}`"#,
            expected: r#"2,99,20"#,
        },
        ScriptTestCase {
            name: "assign_excess_lhs",
            code: r#"local a, b, c = 10, 20 return `{a},{b},{tostring(c)}`"#,
            expected: r#"10,20,nil"#,
        },
        ScriptTestCase {
            name: "assign_excess_rhs",
            code: r#"local a, b = 10, 20, 30, 40 return a + b"#,
            expected: r#"30"#,
        },
        ScriptTestCase {
            name: "compound_local_all",
            code: r#"local x = 10 x += 5 x -= 3 x *= 4 x /= 2 x //= 5 x %= 5 x ^= 2 return x"#,
            expected: r#"16"#,
        },
        ScriptTestCase {
            name: "compound_concat",
            code: r#"local s = 'hi' s ..= ' ' s ..= 'there' return s"#,
            expected: r#"hi there"#,
        },
        ScriptTestCase {
            name: "compound_field_single_eval",
            code: r#"local calls = 0 local t = {v = 10} local function getT() calls += 1 return t end getT().v += 25 return `{t.v},{calls}`"#,
            expected: r#"35,1"#,
        },
        ScriptTestCase {
            name: "compound_index_single_eval",
            code: r#"local c1, c2 = 0, 0 local t = {5, 6, 7} local function f() c1 += 1 return t end local function k() c2 += 1 return 2 end f()[k()] *= 10 return `{t[2]},{c1},{c2}`"#,
            expected: r#"60,1,1"#,
        },
        ScriptTestCase {
            name: "compound_upval",
            code: r#"local u = 3 local function add(n) u += n end add(4) add(5) return u"#,
            expected: r#"12"#,
        },
        ScriptTestCase {
            name: "compound_global",
            code: r#"g_comp = 100 g_comp += 50 g_comp //= 7 return g_comp"#,
            expected: r#"21"#,
        },
        ScriptTestCase {
            name: "ctrl_if_elseif_else",
            code: r#"local r = '' for i = 1, 5 do if i == 1 then r ..= 'a' elseif i == 2 or i == 3 then r ..= 'b' elseif i == 4 then r ..= 'c' else r ..= 'd' end end return r"#,
            expected: r#"abbcd"#,
        },
        ScriptTestCase {
            name: "ctrl_while_sum",
            code: r#"local i, s = 1, 0 while i <= 10 do s += i i += 1 end return s"#,
            expected: r#"55"#,
        },
        ScriptTestCase {
            name: "ctrl_while_break",
            code: r#"local i, s = 1, 0 while true do if i > 5 then break end s += i i += 1 end return s"#,
            expected: r#"15"#,
        },
        ScriptTestCase {
            name: "ctrl_while_continue",
            code: r#"local i, s = 0, 0 while i < 10 do i += 1 if i % 2 == 0 then continue end s += i end return s"#,
            expected: r#"25"#,
        },
        ScriptTestCase {
            name: "ctrl_repeat_until_scope",
            code: r#"local x = 0 repeat x += 1 local inner = x * 2 until inner >= 10 return x"#,
            expected: r#"5"#,
        },
        ScriptTestCase {
            name: "ctrl_repeat_continue",
            code: r#"local i, s = 0, 0 repeat i += 1 if i == 3 then continue end s += i until i >= 5 return s"#,
            expected: r#"12"#,
        },
        ScriptTestCase {
            name: "ctrl_for_num_pos",
            code: r#"local s = 0 for i = 1, 10, 2 do s += i end return s"#,
            expected: r#"25"#,
        },
        ScriptTestCase {
            name: "ctrl_for_num_neg",
            code: r#"local s = '' for i = 5, 1, -2 do s ..= i end return s"#,
            expected: r#"531"#,
        },
        ScriptTestCase {
            name: "ctrl_for_num_empty",
            code: r#"local s = 0 for i = 10, 1, 1 do s += i end return s"#,
            expected: r#"0"#,
        },
        ScriptTestCase {
            name: "ctrl_for_num_continue_break",
            code: r#"local s = 0 for i = 1, 20 do if i % 2 == 0 then continue end if i > 9 then break end s += i end return s"#,
            expected: r#"25"#,
        },
        ScriptTestCase {
            name: "ctrl_for_generic_ipairs",
            code: r#"local t = {10, 20, 30, 40} local s = 0 for idx, val in ipairs(t) do s += idx * val end return s"#,
            expected: r#"300"#,
        },
        ScriptTestCase {
            name: "ctrl_for_generic_pairs",
            code: r#"local t = {a = 1, b = 2, c = 3} local s = 0 for _, v in pairs(t) do s += v end return s"#,
            expected: r#"6"#,
        },
        ScriptTestCase {
            name: "ctrl_for_generalized_table",
            code: r#"local t = {10, 20, 30, x = 40} local s = 0 for k, v in t do s += v end return s"#,
            expected: r#"100"#,
        },
        ScriptTestCase {
            name: "ctrl_for_custom_iter",
            code: r#"local function range(n) local i = 0 return function() i += 1 if i <= n then return i, i * i end return nil end end local s = 0 for k, v in range(4) do s += v end return s"#,
            expected: r#"30"#,
        },
        ScriptTestCase {
            name: "ctrl_do_block_shadow",
            code: r#"local x = 10 do local x = 25 x += 5 end return x"#,
            expected: r#"10"#,
        },
        ScriptTestCase {
            name: "fn_basic",
            code: r#"local function add(a, b) return a + b end return add(19, 23)"#,
            expected: r#"42"#,
        },
        ScriptTestCase {
            name: "fn_recursive_fact",
            code: r#"local function fact(n) if n <= 1 then return 1 end return n * fact(n - 1) end return fact(6)"#,
            expected: r#"720"#,
        },
        ScriptTestCase {
            name: "fn_method_decl_call",
            code: r#"local obj = {base = 10} function obj:add(x, y) return self.base + x + y end return obj:add(5, 7)"#,
            expected: r#"22"#,
        },
        ScriptTestCase {
            name: "fn_dotted_decl",
            code: r#"local ns = {sub = {}} function ns.sub.compute(a, b) return a * b + 1 end return ns.sub.compute(6, 7)"#,
            expected: r#"43"#,
        },
        ScriptTestCase {
            name: "fn_multiret_assign",
            code: r#"local function three() return 10, 20, 30 end local a, b, c, d = three() return `{a},{b},{c},{tostring(d)}`"#,
            expected: r#"10,20,30,nil"#,
        },
        ScriptTestCase {
            name: "fn_multiret_middle_trunc",
            code: r#"local function pair() return 10, 20 end local a, b, c = pair(), 99 return `{a},{b},{tostring(c)}`"#,
            expected: r#"10,99,nil"#,
        },
        ScriptTestCase {
            name: "fn_multiret_parens_trunc",
            code: r#"local function pair() return 10, 20 end local a, b = (pair()) return `{a},{tostring(b)}`"#,
            expected: r#"10,nil"#,
        },
        ScriptTestCase {
            name: "fn_multiret_call_pass",
            code: r#"local function src() return 3, 4, 5 end local function sum(a, b, c, d) return a + b + c + d end return sum(2, src())"#,
            expected: r#"14"#,
        },
        ScriptTestCase {
            name: "fn_multiret_table_ctor",
            code: r#"local function tail() return 30, 40, 50 end local t = {10, 20, tail()} return `{#t},{t[1]},{t[3]},{t[5]}`"#,
            expected: r#"5,10,30,50"#,
        },
        ScriptTestCase {
            name: "fn_multiret_return_chain",
            code: r#"local function f1() return 'a', 'b', 'c' end local function f2() return 'x', f1() end local p, q, r, s = f2() return p..q..r..s"#,
            expected: r#"xabc"#,
        },
        ScriptTestCase {
            name: "fn_vararg_sum",
            code: r#"local function sum(...) local t = {...} local s = 0 for _, v in ipairs(t) do s += v end return s end return sum(1, 2, 3, 4, 5, 6)"#,
            expected: r#"21"#,
        },
        ScriptTestCase {
            name: "fn_vararg_select",
            code: r#"local function f(a, ...) return a + select('#', ...) + select(2, ...) end return f(10, 100, 200, 300)"#,
            expected: r#"213"#,
        },
        ScriptTestCase {
            name: "fn_vararg_forward",
            code: r#"local function add3(a, b, c) return a + b + c end local function wrap(...) return add3(...) end return wrap(7, 8, 9)"#,
            expected: r#"24"#,
        },
        ScriptTestCase {
            name: "fn_closure_counter",
            code: r#"local function makeCounter(start) local c = start return function(step) c += step return c end end local c1 = makeCounter(10) local c2 = makeCounter(100) return `{c1(5)},{c1(3)},{c2(20)}`"#,
            expected: r#"15,18,120"#,
        },
        ScriptTestCase {
            name: "fn_upval_shared_pair",
            code: r#"local function pair() local x = 0 return function() x += 1 return x end, function() x *= 10 return x end end local inc, mul = pair() inc() inc() mul() inc() return inc()"#,
            expected: r#"22"#,
        },
        ScriptTestCase {
            name: "fn_upval_3_levels",
            code: r#"local function f1(a) return function(b) return function(c) return a + b + c end end end return f1(10)(20)(30)"#,
            expected: r#"60"#,
        },
        ScriptTestCase {
            name: "fn_loop_capture_numeric_for",
            code: r#"local fns = {} for i = 1, 5 do fns[i] = function() return i * 10 end end return `{fns[1]()},{fns[3]()},{fns[5]()}`"#,
            expected: r#"10,30,50"#,
        },
        ScriptTestCase {
            name: "fn_loop_capture_while",
            code: r#"local fns = {} local i = 1 while i <= 3 do local v = i * 100 fns[i] = function() return v end i += 1 end return `{fns[1]()},{fns[2]()},{fns[3]()}`"#,
            expected: r#"100,200,300"#,
        },
        ScriptTestCase {
            name: "fn_tailcall_deep",
            code: r#"local function countdown(n, acc) if n <= 0 then return acc end return countdown(n - 1, acc + 1) end return countdown(25000, 0)"#,
            expected: r#"25000"#,
        },
        ScriptTestCase {
            name: "fn_mutual_tailcall",
            code: r#"local even, odd function even(n) if n == 0 then return true end return odd(n - 1) end function odd(n) if n == 0 then return false end return even(n - 1) end return tostring(even(10000)) .. ',' .. tostring(odd(10000))"#,
            expected: r#"true,false"#,
        },
        ScriptTestCase {
            name: "type_local_annot",
            code: r#"local x: number = 10 local y: string = 'ok' local z: boolean? = nil return `{x},{y},{tostring(z)}`"#,
            expected: r#"10,ok,nil"#,
        },
        ScriptTestCase {
            name: "type_union_inter",
            code: r#"type ID = number | string type Named = { name: string } & { id: ID } local u: Named = { name = 'ada', id = 1 } return u.name .. u.id"#,
            expected: r#"ada1"#,
        },
        ScriptTestCase {
            name: "type_export_generic",
            code: r#"export type Pair<A, B = number> = { first: A, second: B } local p: Pair<string, number> = { first = 'k', second = 9 } return p.first .. p.second"#,
            expected: r#"k9"#,
        },
        ScriptTestCase {
            name: "type_fn_signature",
            code: r#"local function map<T, U>(arr: {T}, fn: (T, number) -> U): {U} local out: {U} = {} for i, v in ipairs(arr) do out[i] = fn(v, i) end return out end local r = map({2, 4, 6}, function(x: number, i: number): number return x + i end) return `{r[1]},{r[2]},{r[3]}`"#,
            expected: r#"3,6,9"#,
        },
        ScriptTestCase {
            name: "type_assertion_cast",
            code: r#"local x = ('123' :: any) :: string return tonumber(x) :: number + 7"#,
            expected: r#"130"#,
        },
        ScriptTestCase {
            name: "type_typeof_annot",
            code: r#"local proto = { a = 1, b = 'two' } type ProtoT = typeof(proto) local inst: ProtoT = { a = 5, b = 'six' } return inst.a"#,
            expected: r#"5"#,
        },
        ScriptTestCase {
            name: "type_singleton_lits",
            code: r#"type Dir = 'up' | 'down' | true | false local d: Dir = 'up' return d"#,
            expected: r#"up"#,
        },
        ScriptTestCase {
            name: "type_table_indexer_read_write",
            code: r#"type Map = { read id: number, write tag: string, [string]: any } local m: Map = { id = 7, tag = 'hi' } return m.id"#,
            expected: r#"7"#,
        },
        ScriptTestCase {
            name: "type_variadic_packs",
            code: r#"type Callback<T...> = (number, T...) -> (boolean, T...) local function run(...: number): (number, number) return 1, 2 end local a, b = run(3, 4) return a + b"#,
            expected: r#"3"#,
        },
        ScriptTestCase {
            name: "attr_native_checked",
            code: r#"@native local function fastAdd(a: number, b: number): number return a + b end @[native, checked] function globalMul(x: number, y: number): number return x * y end return fastAdd(3, 4) + globalMul(5, 6)"#,
            expected: r#"37"#,
        },
        ScriptTestCase {
            name: "contextual_type_var",
            code: r#"local type = 'custom' local export = 10 return type .. export"#,
            expected: r#"custom10"#,
        },
        ScriptTestCase {
            name: "contextual_continue_call",
            code: r#"local function continue(x) return x * 3 end return continue(7)"#,
            expected: r#"21"#,
        },
        ScriptTestCase {
            name: "mt_index_table",
            code: r#"local base = { x = 42 } local derived = setmetatable({}, { __index = base }) return derived.x"#,
            expected: r#"42"#,
        },
        ScriptTestCase {
            name: "mt_index_chain_3",
            code: r#"local t1 = { a = 99 } local t2 = setmetatable({}, { __index = t1 }) local t3 = setmetatable({}, { __index = t2 }) return t3.a"#,
            expected: r#"99"#,
        },
        ScriptTestCase {
            name: "mt_index_fn",
            code: r#"local t = setmetatable({ factor = 10 }, { __index = function(self, k) return k * self.factor end }) return t[7]"#,
            expected: r#"70"#,
        },
        ScriptTestCase {
            name: "mt_newindex_fn",
            code: r#"local log = {} local t = setmetatable({}, { __newindex = function(self, k, v) rawset( log, k, v * 2 ) end }) t.a = 15 t.b = 20 return `{log.a},{log.b}`"#,
            expected: r#"30,40"#,
        },
        ScriptTestCase {
            name: "mt_newindex_table",
            code: r#"local sink = {} local proxy = setmetatable({}, { __newindex = sink }) proxy.key = 'saved' return sink.key"#,
            expected: r#"saved"#,
        },
        ScriptTestCase {
            name: "mt_call_object",
            code: r#"local adder = setmetatable({ base = 100 }, { __call = function(self, a, b) return self.base + a + b end }) return adder(20, 3)"#,
            expected: r#"123"#,
        },
        ScriptTestCase {
            name: "mt_arith_overloads",
            code: r#"local mt = {} mt.__add = function(a, b) return a.v + b.v end mt.__sub = function(a, b) return a.v - b.v end mt.__mul = function(a, b) return a.v * b.v end mt.__unm = function(a) return -a.v end local x = setmetatable({v = 10}, mt) local y = setmetatable({v = 3}, mt) return `{x + y},{x - y},{x * y},{-x}`"#,
            expected: r#"13,7,30,-10"#,
        },
        ScriptTestCase {
            name: "mt_div_idiv_mod_pow",
            code: r#"local mt = { __div = function(a,b) return a.v / b.v end, __idiv = function(a,b) return a.v // b.v end, __mod = function(a,b) return a.v % b.v end, __pow = function(a,b) return a.v ^ b.v end } local a = setmetatable({v=10}, mt) local b = setmetatable({v=3}, mt) return `{a // b},{a % b},{a ^ b}`"#,
            expected: r#"3,1,1000"#,
        },
        ScriptTestCase {
            name: "mt_eq_lt_le",
            code: r#"local mt = { __eq = function(a, b) return a.v == b.v end, __lt = function(a, b) return a.v < b.v end, __le = function(a, b) return a.v <= b.v end } local a = setmetatable({v = 5}, mt) local b = setmetatable({v = 5}, mt) local c = setmetatable({v = 9}, mt) return `{a == b},{a < c},{c > a},{a <= b}`"#,
            expected: r#"true,true,true,true"#,
        },
        ScriptTestCase {
            name: "mt_concat_len_tostring",
            code: r#"local mt = { __len = function(self) return 77 end, __concat = function(a, b) return a.s .. '+' .. b.s end, __tostring = function(self) return 'Custom(' .. self.s .. ')' end } local x = setmetatable({s = 'A'}, mt) local y = setmetatable({s = 'B'}, mt) return `{#x},{x .. y},{tostring(x)}`"#,
            expected: r#"77,A+B,Custom(A)"#,
        },
        ScriptTestCase {
            name: "mt_iter_for_in",
            code: r#"local obj = setmetatable({ data = {10, 20, 30} }, { __iter = function(self) return ipairs(self.data) end }) local s = 0 for i, v in obj do s += i * v end return s"#,
            expected: r#"140"#,
        },
        ScriptTestCase {
            name: "mt_protected_metatable",
            code: r#"local t = setmetatable({}, { __metatable = 'locked' }) local ok = pcall(function() setmetatable(t, {}) end) return `{getmetatable(t)},{ok}`"#,
            expected: r#"locked,false"#,
        },
        ScriptTestCase {
            name: "mt_weak_values_gc",
            code: r#"local wt = setmetatable({}, { __mode = 'v' }) do local temp = { x = 123 } wt[1] = temp end collectgarbage() return tostring(wt[1])"#,
            expected: r#"nil"#,
        },
        ScriptTestCase {
            name: "co_basic_resume_yield",
            code: r#"local co = coroutine.create(function(a, b) local r = coroutine.yield(a + b, a * b) return r + 100 end) local ok1, s, p = coroutine.resume(co, 3, 4) local st1 = coroutine.status(co) local ok2, final = coroutine.resume(co, s + p) local st2 = coroutine.status(co) return `{ok1},{s},{p},{st1},{ok2},{final},{st2}`"#,
            expected: r#"true,7,12,suspended,true,119,dead"#,
        },
        ScriptTestCase {
            name: "co_wrap_iter",
            code: r#"local gen = coroutine.wrap(function() for i = 1, 4 do coroutine.yield(i * 10) end end) return `{gen()},{gen()},{gen()},{gen()},{tostring((gen()))}`"#,
            expected: r#"10,20,30,40,nil"#,
        },
        ScriptTestCase {
            name: "co_yield_across_pcall",
            code: r#"local co = coroutine.create(function() local ok, val = pcall(function() local x = coroutine.yield('paused') return x * 3 end) return ok, val end) local _, y = coroutine.resume(co) local _, ok, res = coroutine.resume(co, 14) return `{y},{ok},{res}`"#,
            expected: r#"paused,true,42"#,
        },
        ScriptTestCase {
            name: "co_error_propagation",
            code: r#"local co = coroutine.create(function() error('boom', 0) end) local ok, err = coroutine.resume(co) return `{ok},{err},{coroutine.status(co)}`"#,
            expected: r#"false,boom,dead"#,
        },
        ScriptTestCase {
            name: "co_running_isyieldable",
            code: r#"local _, mainFlag = coroutine.running() local mainYield = coroutine.isyieldable() local coYield = false local co = coroutine.create(function() coYield = coroutine.isyieldable() end) coroutine.resume(co) return `{mainFlag},{mainYield},{coYield}`"#,
            expected: r#"true,false,true"#,
        },
        ScriptTestCase {
            name: "co_close_suspended",
            code: r#"local co = coroutine.create(function() coroutine.yield(1) end) coroutine.resume(co) local ok = coroutine.close(co) return `{ok},{coroutine.status(co)}`"#,
            expected: r#"true,dead"#,
        },
        ScriptTestCase {
            name: "co_producer_consumer",
            code: r#"local prod = coroutine.create(function() for i = 1, 5 do coroutine.yield(i * i) end end) local sum = 0 while true do local ok, v = coroutine.resume(prod) if not ok or v == nil then break end sum += v end return sum"#,
            expected: r#"55"#,
        },
        ScriptTestCase {
            name: "str_basic_methods",
            code: r#"local s = 'Hello Luau' return `{s:len()},{s:lower()},{s:upper()},{('abc'):reverse()}`"#,
            expected: r#"10,hello luau,HELLO LUAU,cba"#,
        },
        ScriptTestCase {
            name: "str_sub_neg",
            code: r#"local s = 'abcdefg' return `{s:sub(2, 5)},{s:sub(-3)},{s:sub(-5, -2)}`"#,
            expected: r#"bcde,efg,cdef"#,
        },
        ScriptTestCase {
            name: "str_byte_char",
            code: r#"local a, b, c = ('XYZ'):byte(1, 3) return string.char(a + 1, b + 1, c + 1)"#,
            expected: r#"YZ["#,
        },
        ScriptTestCase {
            name: "str_rep_sep",
            code: r#"return string.rep('ab', 3, '-')"#,
            expected: r#"ab-ab-ab"#,
        },
        ScriptTestCase {
            name: "str_split",
            code: r#"local parts = ('a,bb,,ccc'):split(',') return `{#parts},{parts[1]},{parts[2]},{parts[3]},{parts[4]}`"#,
            expected: r#"4,a,bb,,ccc"#,
        },
        ScriptTestCase {
            name: "str_find_plain",
            code: r#"local a, b = string.find('hello.world', '.', 1, true) return `{a},{b}`"#,
            expected: r#"6,6"#,
        },
        ScriptTestCase {
            name: "str_find_pattern_caps",
            code: r#"local s, e, k, v = string.find('  key123 = 456  ', '(%w+)%s*=%s*(%d+)') return `{s},{e},{k},{v}`"#,
            expected: r#"3,14,key123,456"#,
        },
        ScriptTestCase {
            name: "str_match_classes",
            code: r#"return string.match('id_987_ok', '%a+_(%d+)_%a+')"#,
            expected: r#"987"#,
        },
        ScriptTestCase {
            name: "str_match_pos_capture",
            code: r#"local a, w, b = string.match('  hello  ', '()(%a+)()') return `{a},{w},{b}`"#,
            expected: r#"3,hello,8"#,
        },
        ScriptTestCase {
            name: "str_match_balanced",
            code: r#"return string.match('foo (a (b (c) d) e) bar', '%b()')"#,
            expected: r#"(a (b (c) d) e)"#,
        },
        ScriptTestCase {
            name: "str_match_frontier",
            code: r#"return string.match('THE QUICK brown FOX', '%f[%l]%w+')"#,
            expected: r#"brown"#,
        },
        ScriptTestCase {
            name: "str_match_backref",
            code: r#"local q, content = string.match([[say 'hello "world"' now]], [[(['"])(.-)%1]]) return `{q},{content}`"#,
            expected: r#"',hello "world""#,
        },
        ScriptTestCase {
            name: "str_gmatch_words",
            code: r#"local out = {} for w in string.gmatch('one two three four', '%a+') do table.insert(out, w) end return table.concat(out, ':')"#,
            expected: r#"one:two:three:four"#,
        },
        ScriptTestCase {
            name: "str_gsub_string_repl",
            code: r#"local r, n = string.gsub('hello 123 world 456', '(%d+)', '[%1]') return `{r},{n}`"#,
            expected: r#"hello [123] world [456],2"#,
        },
        ScriptTestCase {
            name: "str_gsub_func_repl",
            code: r#"local r = string.gsub('10 and 25', '%d+', function(m) return tostring(tonumber(m) * 2) end) return r"#,
            expected: r#"20 and 50"#,
        },
        ScriptTestCase {
            name: "str_gsub_table_repl",
            code: r#"local t = { name = 'Luau', ver = '1.0' } return (string.gsub('$name v$ver!', '%$(%w+)', t))"#,
            expected: r#"Luau v1.0!"#,
        },
        ScriptTestCase {
            name: "str_format_types",
            code: r#"return string.format('%d %04x %.2f %s %%', -42, 255, 3.14159, 'ok')"#,
            expected: r#"-42 00ff 3.14 ok %"#,
        },
        ScriptTestCase {
            name: "str_format_q",
            code: r#"return string.format('%q', 'a"b\nc')"#,
            expected: r#""a\"b\
c""#,
        },
        ScriptTestCase {
            name: "str_pack_unpack_le_be",
            code: r#"local p = string.pack('<bHi4d', -5, 50000, -123456, 2.5) local a, b, c, d = string.unpack('<bHi4d', p) return `{a},{b},{c},{d},{string.packsize('<bHi4d')}`"#,
            expected: r#"-5,50000,-123456,2.5,15"#,
        },
        ScriptTestCase {
            name: "tab_create_find_clear",
            code: r#"local t = table.create(4, 'x') t[3] = 'y' local idx = table.find(t, 'y') table.clear(t) return `{idx},{#t}`"#,
            expected: r#"3,0"#,
        },
        ScriptTestCase {
            name: "tab_insert_remove",
            code: r#"local t = {1, 2, 4} table.insert(t, 3, 3) local rem = table.remove(t, 2) return `{rem},{table.concat(t, ',')}`"#,
            expected: r#"2,1,3,4"#,
        },
        ScriptTestCase {
            name: "tab_sort_custom",
            code: r#"local t = {5, 1, 4, 2, 3} table.sort(t, function(a, b) return a > b end) return table.concat(t, '')"#,
            expected: r#"54321"#,
        },
        ScriptTestCase {
            name: "tab_move_overlap",
            code: r#"local t = {1, 2, 3, 4, 5} table.move(t, 1, 3, 2) return table.concat(t, ',')"#,
            expected: r#"1,1,2,3,5"#,
        },
        ScriptTestCase {
            name: "tab_freeze_clone",
            code: r#"local t = table.freeze({a = 10, b = 20}) local c = table.clone(t) c.a = 99 local ok = pcall(function() t.a = 1 end) return `{table.isfrozen(t)},{table.isfrozen(c)},{ok},{t.a},{c.a}`"#,
            expected: r#"true,false,false,10,99"#,
        },
        ScriptTestCase {
            name: "tab_pack_unpack",
            code: r#"local p = table.pack('a', nil, 'c') local x, y, z = table.unpack(p, 1, p.n) return `{p.n},{x},{tostring(y)},{z}`"#,
            expected: r#"3,a,nil,c"#,
        },
        ScriptTestCase {
            name: "math_clamp_sign_round_lerp",
            code: r#"return `{math.clamp(15, 0, 10)},{math.sign(-9)},{math.round(3.6)},{math.lerp(10, 20, 0.25)}`"#,
            expected: r#"10,-1,4,12.5"#,
        },
        ScriptTestCase {
            name: "math_min_max_modf_frexp",
            code: r#"local i, f = math.modf(3.75) local m, e = math.frexp(8) return `{math.min(9, 2, 5)},{math.max(9, 2, 5)},{i},{f},{ math.ldexp(m, e) }`"#,
            expected: r#"2,9,3,0.75,8"#,
        },
        ScriptTestCase {
            name: "math_random_seeded",
            code: r#"math.randomseed(12345) local a = math.random(1, 1000) local b = math.random(1, 1000) math.randomseed(12345) local a2 = math.random(1, 1000) local b2 = math.random(1, 1000) return `{a == a2},{b == b2}`"#,
            expected: r#"true,true"#,
        },
        ScriptTestCase {
            name: "math_noise_perlin",
            code: r#"local n0 = math.noise(0, 0, 0) local n1 = math.noise(1.25, 2.5, 3.75) return `{n0 == 0},{n1 > -1 and n1 < 1}`"#,
            expected: r#"true,true"#,
        },
        ScriptTestCase {
            name: "bit32_ops",
            code: r#"return `{bit32.band(0xFF, 0x0F)},{bit32.bor(0xF0, 0x0F)},{bit32.bxor(0xFF, 0x0F)},{bit32.btest(0x10, 0x10)}`"#,
            expected: r#"15,255,240,true"#,
        },
        ScriptTestCase {
            name: "bit32_shifts_rot",
            code: r#"return `{bit32.lshift(1, 8)},{bit32.rshift(256, 4)},{bit32.arshift(0x80000000, 31)},{bit32.lrotate(0x80000001, 1)}`"#,
            expected: r#"256,16,4294967295,3"#,
        },
        ScriptTestCase {
            name: "bit32_extract_replace_lz_rz_swap",
            code: r#"local v = bit32.replace(0x11223344, 0xAA, 8, 8) local ex = bit32.extract(v, 8, 8) return `{ex},{bit32.countlz(16)},{bit32.countrz(16)},{bit32.byteswap(0x01020304) == 0x04030201}`"#,
            expected: r#"170,27,4,true"#,
        },
        ScriptTestCase {
            name: "utf8_char_len_codepoint",
            code: r#"local s = utf8.char(65, 0x20AC, 0x1F600) local a, b, c = utf8.codepoint(s, 1, #s) return `{utf8.len(s)},{#s},{a},{b},{c}`"#,
            expected: r#"3,8,65,8364,128512"#,
        },
        ScriptTestCase {
            name: "utf8_codes_offset",
            code: r#"local s = utf8.char(100, 1000, 10000) local sum = 0 for p, cp in utf8.codes(s) do sum += cp end return `{sum},{utf8.offset(s, 2)},{utf8.offset(s, 3)}`"#,
            expected: r#"11100,2,4"#,
        },
        ScriptTestCase {
            name: "buf_rw_integers_floats",
            code: r#"local b = buffer.create(32) buffer.writei8(b, 0, -42) buffer.writeu8(b, 1, 200) buffer.writei16(b, 2, -12345) buffer.writeu16(b, 4, 54321) buffer.writei32(b, 8, -987654321) buffer.writeu32(b, 12, 3000000000) buffer.writef32(b, 16, 1.5) buffer.writef64(b, 24, 123.456) return `{buffer.readi8(b, 0)},{buffer.readu8(b, 1)},{buffer.readi16(b, 2)},{buffer.readu16(b, 4)},{buffer.readi32(b, 8)},{buffer.readu32(b, 12)},{buffer.readf32(b, 16)},{buffer.readf64(b, 24)}`"#,
            expected: r#"-42,200,-12345,54321,-987654321,3000000000,1.5,123.456"#,
        },
        ScriptTestCase {
            name: "buf_string_fill_copy_bits",
            code: r#"local b = buffer.fromstring('hello world') buffer.writestring(b, 6, 'LUAU!') buffer.writebits(b, 0, 8, 72) return `{buffer.tostring(b)},{buffer.readbits(b, 0, 8)},{#b}`"#,
            expected: r#"Hello LUAU!,72,11"#,
        },
        ScriptTestCase {
            name: "vec_create_ops",
            code: r#"local a = vector.create(1, 2, 3) local b = vector.create(4, 5, 6) local c = a + b * 2 return `{c.x},{c.y},{c.z},{vector.dot(a, b)}`"#,
            expected: r#"9,12,15,32"#,
        },
        ScriptTestCase {
            name: "vec_cross_mag_norm",
            code: r#"local x = vector.create(1, 0, 0) local y = vector.create(0, 1, 0) local z = vector.cross(x, y) local v = vector.create(3, 4, 0) local u = vector.normalize(v) return `{z.x},{z.y},{z.z},{vector.magnitude(v)},{u.x},{u.y}`"#,
            expected: r#"0,0,1,5,0.60000002384186,0.80000001192093"#,
        },
        ScriptTestCase {
            name: "vec_helpers",
            code: r#"local v = vector.create(-1.5, 0, 2.5) local fl = vector.floor(v) local sg = vector.sign(v) return `{fl.x},{fl.z},{sg.x},{sg.y},{sg.z}`"#,
            expected: r#"-2,2,-1,0,1"#,
        },
        ScriptTestCase {
            name: "pcall_xpcall_traceback",
            code: r#"local ok, res = xpcall(function() error('custom_err', 0) end, function(e) return 'handled:' .. tostring(e) end) return `{ok},{res}`"#,
            expected: r#"false,handled:custom_err"#,
        },
        ScriptTestCase {
            name: "loadstring_dynamic",
            code: r#"local fn = assert(loadstring('local a, b = ... return a * b + 5')) return fn(6, 7)"#,
            expected: r#"47"#,
        },
        ScriptTestCase {
            name: "ext_parser_long_comment_nested",
            code: r#"--[==[ ]] --[=[ ]=] ]==] return 7"#,
            expected: r#"7"#,
        },
        ScriptTestCase {
            name: "ext_parser_method_chain_newline",
            code: r#"local t = {v = 5}
function t:inc(n) self.v += n return self end
return t:inc(2)
        :inc(3).v"#,
            expected: r#"10"#,
        },
        ScriptTestCase {
            name: "ext_compiler_multiline_call_args",
            code: r#"local function f(a,b,c) return a*100+b*10+c end return f(
1,
2,
3)"#,
            expected: r#"123"#,
        },
        ScriptTestCase {
            name: "ext_compiler_string_call_sugar",
            code: r#"local function id(x) return x end return id'hi' .. id[[!]]"#,
            expected: r#"hi!"#,
        },
        ScriptTestCase {
            name: "ext_compiler_table_call_sugar",
            code: r#"local function first(t) return t[1] end return first{9, 8}"#,
            expected: r#"9"#,
        },
        ScriptTestCase {
            name: "ext_parser_table_trailing_semicolon",
            code: r#"local t = {1, 2; a = 3,} return #t + t.a"#,
            expected: r#"5"#,
        },
        ScriptTestCase {
            name: "ext_parser_unary_not_double",
            code: r#"return tostring(not not 0) .. ',' .. tostring(not not nil)"#,
            expected: r#"true,false"#,
        },
        ScriptTestCase {
            name: "ext_parser_precedence_compare_concat",
            code: r#"return tostring(1 + 2 * 3 ^ 2 == 19) .. ',' .. tostring('a' .. 'b' == 'ab') .. ',' .. tostring(2 ^ 3 ^ 2 == 512) .. ',' .. tostring(-3 // 2 == -2)"#,
            expected: r#"true,true,true,true"#,
        },
        ScriptTestCase {
            name: "ext_parser_escaped_nul_string",
            code: r#"local s = "a\0b" return #s .. ',' .. string.byte(s, 2) .. ',' .. s:sub(1, 1) .. s:sub(3, 3)"#,
            expected: r#"3,0,ab"#,
        },
        ScriptTestCase {
            name: "ext_parser_string_method_chain",
            code: r#"local s = '  AbC  ' local t = string.gsub(s, '%s+', '') return t:lower():upper() .. ',' .. t:len()"#,
            expected: r#"ABC,3"#,
        },
        ScriptTestCase {
            name: "ext_parser_numeric_for_float_step",
            code: r#"local s = 0 for x = 1, 2, 0.5 do s += x end return s"#,
            expected: r#"4.5"#,
        },
        ScriptTestCase {
            name: "ext_parser_multiret_table_and_assign",
            code: r#"local function f() return 1, 2 end local t = {0, f()} t[1] = f() return t[1] .. ',' .. t[2] .. ',' .. t[3]"#,
            expected: r#"1,1,2"#,
        },
        ScriptTestCase {
            name: "ext_parser_vararg_table_holes",
            code: r#"local function f(...) return {...}, select('#', ...) end
local t, n = f(1, nil, 3)
return tostring(n) .. ',' .. tostring(t[1]) .. ',' .. tostring(t[2]) .. ',' .. tostring(t[3])"#,
            expected: r#"3,1,nil,3"#,
        },
        ScriptTestCase {
            name: "ext_compiler_multiret_swap_function",
            code: r#"local a, b = 1, 2
local function f() a, b = b, a return a, b end
local x, y = f()
return x .. ',' .. y .. ',' .. a .. ',' .. b"#,
            expected: r#"2,1,2,1"#,
        },
        ScriptTestCase {
            name: "ext_closure_continue_capture_mutate",
            code: r#"local fns = {}
for i = 1, 6 do
    if i % 2 == 0 then continue end
    local captured = i * 10
    fns[#fns + 1] = function() captured += 1 return captured end
end
return fns[1]() .. ',' .. fns[1]() .. ',' .. fns[2]() .. ',' .. fns[3]()"#,
            expected: r#"11,12,31,51"#,
        },
        ScriptTestCase {
            name: "ext_vararg_select_pack_forward",
            code: r#"local function pack(...) return select('#', ...), ... end
local function forward(fn, ...) return fn(...) end
local n, a, b, c = pack(1, nil, 3)
local sum = forward(function(...)
    local s = 0
    for _, v in ipairs({...}) do s += v end
    return s
end, 2, 4, 6)
return n .. ',' .. tostring(a) .. ',' .. tostring(b) .. ',' .. tostring(c) .. ',' .. sum"#,
            expected: r#"3,1,nil,3,12"#,
        },
        ScriptTestCase {
            name: "ext_loops_repeat_continue_nested_break",
            code: r#"local r = {}
local i = 0
repeat
    i += 1
    if i % 2 == 0 then continue end
    r[#r + 1] = i
until i >= 5
local count = 0
for a = 1, 3 do
    for b = 1, 3 do
        if b == 2 then break end
        count += 1
    end
end
return table.concat(r, ',') .. '|' .. count"#,
            expected: r#"1,3,5|3"#,
        },
        ScriptTestCase {
            name: "ext_if_expr_nested_precedence",
            code: r#"local function f(n)
    return if n < 0 then 'neg' elseif n == 0 then 'zero' else (if n > 10 then 'big' else 'small')
end
return f(-1) .. ',' .. f(0) .. ',' .. f(5) .. ',' .. f(20) .. ',' .. tostring((if true then 2 else 3) * 4)"#,
            expected: r#"neg,zero,small,big,8"#,
        },
        ScriptTestCase {
            name: "ext_mt_mixed_index_newindex_existing",
            code: r#"local log = {}
local base = {x = 1}
local mid = setmetatable({y = 2}, {__index = base})
local top = setmetatable({}, {__index = function(self, k) return mid[k] or ('missing:' .. k) end})
local t = setmetatable({existing = 10}, {__newindex = function(self, k, v) log[#log + 1] = k rawset(self, k, v) end})
t.existing = 11
t.newkey = 22
return tostring(top.x) .. ',' .. tostring(top.y) .. ',' .. top.z .. ',' .. tostring(t.existing) .. ',' .. tostring(t.newkey) .. ',' .. #log .. ',' .. log[1]"#,
            expected: r#"1,2,missing:z,11,22,1,newkey"#,
        },
        ScriptTestCase {
            name: "ext_mt_getset_raw_protection",
            code: r#"local t = setmetatable({}, {__metatable = 'locked'})
local mt = debug.getmetatable(t)
return tostring(getmetatable(t)) .. ',' .. tostring(type(mt)) .. ',' .. tostring(mt.__metatable)"#,
            expected: r#"locked,table,locked"#,
        },
        ScriptTestCase {
            name: "ext_mt_debug_setmetatable_bypass",
            code: r#"local t = setmetatable({}, {__metatable = 'locked'})
local mt = {__index = function() return 77 end}
debug.setmetatable(t, mt)
return tostring(t.x) .. ',' .. tostring(debug.getmetatable(t) == mt)"#,
            expected: r#"77,true"#,
        },
        ScriptTestCase {
            name: "ext_loadstring_error_env",
            code: r#"local bad, err = loadstring('return (')
local fn = assert(loadstring('return x + 1'))
local env = setmetatable({}, {__index = _G})
env.x = 10
setfenv(fn, env)
return tostring(bad) .. ',' .. tostring(err ~= nil) .. ',' .. fn() .. ',' .. tostring(getfenv(fn) == env)"#,
            expected: r#"nil,true,11,true"#,
        },
        ScriptTestCase {
            name: "ext_getfenv_level_current",
            code: r#"local function envtest() local f = getfenv(1) return f == _G end return tostring(envtest())"#,
            expected: r#"true"#,
        },
        ScriptTestCase {
            name: "ext_sandbox_setfenv_isolation",
            code: r#"local env = {x = 5}
local fn = assert(loadstring('return x, print'))
setfenv(fn, env)
local a, b = fn()
return tostring(a) .. ',' .. tostring(b)"#,
            expected: r#"5,nil"#,
        },
        ScriptTestCase {
            name: "ext_gc_weak_keys_ephemeron",
            code: r#"local wk = setmetatable({}, {__mode = 'k'})
local strong = {}
wk[strong] = 1
do local weak = {} wk[weak] = 2 end
collectgarbage()
local n = 0
for _ in pairs(wk) do n += 1 end
return tostring(n) .. ',' .. tostring(wk[strong])"#,
            expected: r#"1,1"#,
        },
        ScriptTestCase {
            name: "ext_error_table_value_and_xpcall",
            code: r#"local ok, e = pcall(function() error({code = 42}, 0) end)
local ok2, e2 = xpcall(function() error('inner', 0) end, function(m) return 'wrap:' .. tostring(m) end)
local ok3 = pcall(function() error('outer', 0) end)
return tostring(ok) .. ',' .. e.code .. ',' .. tostring(e2) .. ',' .. tostring(ok3)"#,
            expected: r#"false,42,wrap:inner,false"#,
        },
        ScriptTestCase {
            name: "ext_error_assert_passthrough",
            code: r#"local function multi() return 1, 2, 3 end
local a, b, c = assert(multi())
local ok, msg = pcall(function() assert(false, 'boom_assert') end)
return a .. ',' .. b .. ',' .. c .. ',' .. tostring(ok) .. ',' .. tostring(string.find(msg, 'boom_assert', 1, true) ~= nil)"#,
            expected: r#"1,2,3,false,true"#,
        },
        ScriptTestCase {
            name: "ext_str_pattern_upper_lower_digit",
            code: r#"local a, b, c = string.match('Az9 !', '(%u)(%l)(%d)') return a .. b .. c"#,
            expected: r#"Az9"#,
        },
        ScriptTestCase {
            name: "ext_str_gsub_max_and_anchor",
            code: r#"local r, n = string.gsub('aaa', 'a', 'b', 2) local q = string.gsub('abc', '^a', 'X') return r .. ',' .. n .. ',' .. q"#,
            expected: r#"bba,2,Xbc"#,
        },
        ScriptTestCase {
            name: "ext_str_find_negative_init",
            code: r#"local s, e = string.find('abcabc', 'bc', -3) return tostring(s) .. ',' .. tostring(e)"#,
            expected: r#"5,6"#,
        },
        ScriptTestCase {
            name: "ext_str_format_flags_precision",
            code: r#"return string.format('[%5s][%-4s][%#x][%+d][%.3f]', 'ab', 'cd', 255, 7, 1.25)"#,
            expected: r#"[   ab][cd  ][0xff][+7][1.250]"#,
        },
        ScriptTestCase {
            name: "ext_str_format_c_o_x",
            code: r#"return string.format('%c%c,%o,%X', 65, 66, 64, 255)"#,
            expected: r#"AB,100,FF"#,
        },
        ScriptTestCase {
            name: "ext_str_pack_endian_unpack_pos",
            code: r#"local p = string.pack('>I2I2', 0x0102, 0x0304)
local a, pos = string.unpack('>I2', p)
local b = string.unpack('>I2', p, pos)
return tostring(#p) .. ',' .. tostring(#p == 4) .. ',' .. a .. ',' .. pos .. ',' .. b .. ',' .. string.byte(p, 1) .. ',' .. string.byte(p, 2)"#,
            expected: r#"4,true,258,3,772,1,2"#,
        },
        ScriptTestCase {
            name: "ext_str_pack_z_and_signed",
            code: r#"local p = string.pack('<i2zs1', -1234, 'hi', 'xyz')
local n, s1, z = string.unpack('<i2zs1', p)
return n .. ',' .. s1 .. ',' .. z .. ',' .. #p"#,
            expected: r#"-1234,hi,xyz,9"#,
        },
        ScriptTestCase {
            name: "ext_tab_find_init_foreach",
            code: r#"local t = {1, 2, 3, 2}
local f = table.find(t, 2, 3)
local seen = 0
table.foreachi(t, function(i, v) seen += v end)
return tostring(f) .. ',' .. seen"#,
            expected: r#"4,8"#,
        },
        ScriptTestCase {
            name: "ext_tab_maxn_getn_unpack",
            code: r#"local t = {[1] = 'a', [5] = 'b', [2] = 'c'}
return table.maxn(t) .. ',' .. table.getn({1, 2, 3}) .. ',' .. table.concat({table.unpack({7, 8, 9}, 2, 3)}, '-')"#,
            expected: r#"5,3,8-9"#,
        },
        ScriptTestCase {
            name: "ext_math_map_and_classifiers",
            code: r#"local nan = 0 / 0
local inf = 1 / 0
return string.format('%.1f', math.map(5, 0, 10, 0, 100)) .. ',' .. tostring(math.isnan(nan)) .. ',' .. tostring(math.isnan(1)) .. ',' .. tostring(math.isinf(inf)) .. ',' .. tostring(math.isinf(-inf)) .. ',' .. tostring(math.isfinite(1)) .. ',' .. tostring(math.isfinite(nan))"#,
            expected: r#"50.0,true,false,true,true,true,false"#,
        },
        ScriptTestCase {
            name: "ext_math_log_base_and_atan2",
            code: r#"return string.format('%.0f', math.log(1000, 10)) .. ',' .. string.format('%.0f', math.deg(math.atan2(1, 1))) .. ',' .. string.format('%.1f', math.abs(math.cos(0) - 1))"#,
            expected: r#"3,45,0.0"#,
        },
        ScriptTestCase {
            name: "ext_bit32_zero_args_and_wrap",
            code: r#"return tostring(bit32.band()) .. ',' .. tostring(bit32.bor()) .. ',' .. tostring(bit32.bxor()) .. ',' .. tostring(bit32.btest()) .. ',' .. bit32.bnot(0) .. ',' .. bit32.lshift(1, 32) .. ',' .. bit32.rrotate(1, 1)"#,
            expected: r#"4294967295,0,0,true,4294967295,0,2147483648"#,
        },
        ScriptTestCase {
            name: "ext_bit32_negative_shift_extract_replace",
            code: r#"return bit32.lshift(8, -1) .. ',' .. bit32.rshift(8, -1) .. ',' .. bit32.extract(0xF0, 4) .. ',' .. bit32.replace(0, 1, 3)"#,
            expected: r#"4,16,1,8"#,
        },
        ScriptTestCase {
            name: "ext_utf8_levels_and_invalid",
            code: r#"local s = utf8.char(0x7F, 0x80, 0x7FF, 0x800, 0x1F600)
local sizes = {#utf8.char(0x7F), #utf8.char(0x80), #utf8.char(0x7FF), #utf8.char(0x800)}
local l, p = utf8.len('\xFF')
return #s .. ',' .. utf8.len(s) .. ',' .. sizes[1] .. ',' .. sizes[2] .. ',' .. sizes[3] .. ',' .. sizes[4] .. ',' .. tostring(l) .. ',' .. tostring(p)"#,
            expected: r#"12,5,1,2,2,3,nil,1"#,
        },
        ScriptTestCase {
            name: "ext_utf8_codepoint_range_offset",
            code: r#"local s = utf8.char(65, 66, 67, 68)
local a, b, c = utf8.codepoint(s, 2, 4)
return a .. ',' .. b .. ',' .. c .. ',' .. utf8.offset(s, 3) .. ',' .. tostring(utf8.offset(s, 9))"#,
            expected: r#"66,67,68,3,nil"#,
        },
        ScriptTestCase {
            name: "ext_buffer_vector_roundtrip",
            code: r#"local b = buffer.create(24)
local v = vector.create(1.5, -2.25, 3.75)
buffer.writevectorf32x3(b, 4, v)
local r = buffer.readvectorf32x3(b, 4)
local v2 = buffer.readvectorf32x2(b, 4)
return tostring(r.x) .. ',' .. tostring(r.y) .. ',' .. tostring(r.z) .. ',' .. tostring(v2.x) .. ',' .. tostring(v2.y)"#,
            expected: r#"1.5,-2.25,3.75,1.5,-2.25"#,
        },
        ScriptTestCase {
            name: "ext_buffer_copy_overlap_bounds",
            code: r#"local b = buffer.fromstring('abcdef')
buffer.copy(b, 2, b, 0, 4)
local ok = pcall(function() buffer.readu32(b, 4) end)
return buffer.tostring(b) .. ',' .. tostring(ok)"#,
            expected: r#"ababcd,false"#,
        },
        ScriptTestCase {
            name: "ext_buffer_string_count_ops",
            code: r#"local b = buffer.fromstring('0123456789')
local s = buffer.readstring(b, 3, 4)
buffer.writestring(b, 0, 'XYZ', 2)
return s .. ',' .. buffer.tostring(b)"#,
            expected: r#"3456,XY23456789"#,
        },
        ScriptTestCase {
            name: "ext_buffer_fill_subrange_len",
            code: r#"local b = buffer.fromstring('WXYZ')
buffer.fill(b, 1, 65, 2)
return buffer.tostring(b) .. ',' .. buffer.len(b)"#,
            expected: r#"WAAZ,4"#,
        },
        ScriptTestCase {
            name: "ext_vector_constants_clamp_minmax",
            code: r#"local z = vector.zero
local o = vector.one
local a = vector.create(2, 4, 6)
local b = vector.clamp(a, z, vector.create(3, 3, 3))
local mn = vector.min(a, vector.create(5, 1, 7))
local mx = vector.max(a, vector.create(1, 5, 5))
local cl = vector.ceil(vector.create(1.2, 2.8, -0.5))
local ab = vector.abs(vector.create(-1, 2, -3))
return string.format('%.0f', z.x) .. ',' .. o.z .. ',' .. b.y .. ',' .. mn.x .. ',' .. mx.z .. ',' .. cl.y .. ',' .. ab.z"#,
            expected: r#"0,1,3,2,6,3,3"#,
        },
        ScriptTestCase {
            name: "ext_vector_lerp_angle_eq",
            code: r#"local v = vector.lerp(vector.create(0, 0, 0), vector.create(10, 20, 30), 0.5)
local ang = vector.angle(vector.create(1, 0, 0), vector.create(0, 1, 0))
local e = vector.create(1, 2, 3) == vector.create(1, 2, 3)
return string.format('%.0f,%.0f,%.0f', v.x, v.y, v.z) .. ',' .. string.format('%.2f', ang) .. ',' .. tostring(e)"#,
            expected: r#"5,10,15,1.57,true"#,
        },
        ScriptTestCase {
            name: "ext_co_nested_status_normal",
            code: r#"local outer, innerStatus
outer = coroutine.create(function()
    local inner = coroutine.create(function()
        innerStatus = coroutine.status(outer)
        return 5
    end)
    local ok, v = coroutine.resume(inner)
    return ok, v
end)
local ok, a, b = coroutine.resume(outer)
return tostring(ok) .. ',' .. tostring(a) .. ',' .. tostring(b) .. ',' .. tostring(innerStatus) .. ',' .. coroutine.status(outer)"#,
            expected: r#"true,true,5,normal,dead"#,
        },
        ScriptTestCase {
            name: "ext_co_dead_resume_error",
            code: r#"local co = coroutine.create(function(a, b) return coroutine.yield(a + b) end)
local ok1, v = coroutine.resume(co, 3, 4)
local ok2 = coroutine.resume(co)
local ok3, err = coroutine.resume(co)
return tostring(ok1) .. ',' .. tostring(v) .. ',' .. tostring(ok2) .. ',' .. tostring(ok3) .. ',' .. tostring(err ~= nil)"#,
            expected: r#"true,7,true,false,true"#,
        },
        ScriptTestCase {
            name: "ext_debug_library_surface",
            code: r#"local names = {'info','getinfo','traceback','getupvalue','getupvalues','upvalues','setupvalue','getconstant','getconstants','setconstant','getproto','getprotos','getstack','setstack','getmetatable','setmetatable','sethook','gethook','getregistry'}
local missing = ''
for _, n in ipairs(names) do
    if type(debug[n]) ~= 'function' then missing ..= n .. ',' end
end
return missing == ''"#,
            expected: r#"true"#,
        },
        ScriptTestCase {
            name: "ext_debug_info_options",
            code: r#"local function f(a, b, ...)
    local src, line, name, nparams, isvar = debug.info(1, 'slna')
    return {src, line, name, nparams, isvar}
end
local r = f(1, 2)
return tostring(r[1] ~= '') .. ',' .. tostring(r[2] > 0) .. ',' .. tostring(r[3] ~= '') .. ',' .. r[4] .. ',' .. tostring(r[5])"#,
            expected: r#"true,true,true,2,true"#,
        },
        ScriptTestCase {
            name: "ext_debug_getinfo_alias",
            code: r#"local function f(x) return x end
local src, line, fn = debug.getinfo(f, 'slf')
return tostring(src ~= '') .. ',' .. tostring(line >= 1) .. ',' .. tostring(fn == f)"#,
            expected: r#"true,true,true"#,
        },
        ScriptTestCase {
            name: "ext_debug_upvalues_get_set",
            code: r#"local x = 10
local function get() return x end
local before = debug.getupvalue(get, 1)
debug.setupvalue(get, 1, 42)
local up = debug.getupvalues(get)
return tostring(before) .. ',' .. tostring(get()) .. ',' .. tostring(up[1])"#,
            expected: r#"10,42,42"#,
        },
        ScriptTestCase {
            name: "ext_debug_upvalues_iterator",
            code: r#"local a = 'A'
local b = 5
local function f() return a, b end
local out = {}
for i, name, val in debug.upvalues(f) do out[#out + 1] = i .. ':' .. tostring(val) end
return table.concat(out, '|')"#,
            expected: r#"1:A|2:5"#,
        },
        ScriptTestCase {
            name: "ext_debug_constants_get_set",
            code: r#"local function f() return 12345, 'hello_const' end
local consts = debug.getconstants(f)
local found = false
local idx = nil
for i = 1, #consts do
    if consts[i] == 'hello_const' then found = true idx = i break end
end
debug.setconstant(f, idx, 'changed_const')
local a, b = f()
return tostring(found) .. ',' .. tostring(a) .. ',' .. b"#,
            expected: r#"true,12345,changed_const"#,
        },
        ScriptTestCase {
            name: "ext_debug_constants_out_of_range",
            code: r#"local function f() return 1 end
local ok1 = pcall(debug.getconstant, f, 999)
local ok2 = pcall(debug.getconstant, f, 0)
return tostring(ok1) .. ',' .. tostring(ok2)"#,
            expected: r#"false,false"#,
        },
        ScriptTestCase {
            name: "ext_debug_constants_native_error",
            code: r#"local ok, e = pcall(function() return debug.getconstants(print) end)
return tostring(ok) .. ',' .. tostring(string.find(e, 'C function', 1, true) ~= nil)"#,
            expected: r#"false,true"#,
        },
        ScriptTestCase {
            name: "ext_debug_protos_proxy",
            code: r#"local function outer()
    local function inner1() return 11 end
    local function inner2() return 22 end
    return inner1, inner2
end
local protos = debug.getprotos(outer)
local p1 = debug.getproto(outer, 1)
return #protos .. ',' .. type(p1) .. ',' .. type(debug.getinfo(p1, 'f')) .. ',' .. type(debug.getinfo(outer, 'f'))"#,
            expected: r#"2,userdata,userdata,function"#,
        },
        ScriptTestCase {
            name: "ext_debug_proto_active_closures",
            code: r#"local function outer() return function() return 7 end end
local c1 = outer()
local c2 = outer()
local active = debug.getproto(outer, 1, true)
local count = 0
for _, fn in ipairs(active) do
    if fn() == 7 then count += 1 end
end
return tostring(count)"#,
            expected: r#"2"#,
        },
        ScriptTestCase {
            name: "ext_debug_proto_proxy_call",
            code: r#"local function outer() return function(x) return x * 3 end end
local p = debug.getproto(outer, 1, false)
local inactiveResults = select('#', p(7))
local active = debug.getproto(outer, 1, true)
return tostring(inactiveResults) .. ',' .. tostring(active[1](7))"#,
            expected: r#"0,21"#,
        },
        ScriptTestCase {
            name: "ext_debug_getstack_slots",
            code: r#"local function inspect(a, b)
    local all = debug.getstack(1)
    return type(all) .. ',' .. tostring(#all >= 2) .. ',' .. tostring(debug.getstack(1, 1)) .. ',' .. tostring(debug.getstack(1, 2))
end
return inspect(111, 222)"#,
            expected: r#"table,true,111,222"#,
        },
        ScriptTestCase {
            name: "ext_debug_setstack_mutates_local",
            code: r#"local function mutate(x)
    debug.setstack(1, 1, 99)
    return x
end
return mutate(5)"#,
            expected: r#"99"#,
        },
        ScriptTestCase {
            name: "ext_debug_traceback_names",
            code: r#"local function marker() return debug.traceback('TB', 1) end
local tb = marker()
return tostring(string.find(tb, 'TB', 1, true) ~= nil) .. ',' .. tostring(string.find(tb, 'stack traceback:', 1, true) ~= nil)"#,
            expected: r#"true,true"#,
        },
        ScriptTestCase {
            name: "ext_debug_sethook_count_gethook",
            code: r#"local hits = 0
debug.sethook(function(ev) hits += 1 end, '', 5)
local s = 0
for i = 1, 100 do s += i end
debug.sethook()
return tostring(hits > 0) .. ',' .. s .. ',' .. tostring(debug.gethook())"#,
            expected: r#"true,5050,nil"#,
        },
        ScriptTestCase {
            name: "ext_debug_sethook_line_events",
            code: r#"local events = 0
debug.sethook(function(ev, line)
    if ev == 'line' and type(line) == 'number' then events += 1 end
end, 'l')
local x = 0
for i = 1, 3 do x += i end
debug.sethook()
return tostring(events > 0)"#,
            expected: r#"true"#,
        },
        ScriptTestCase {
            name: "ext_debug_gethook_metadata",
            code: r#"local f = function() end
debug.sethook(f, 'l', 3)
local h, m, c = debug.gethook()
debug.sethook()
return tostring(h == f) .. ',' .. m .. ',' .. c"#,
            expected: r#"true,l,3"#,
        },
        ScriptTestCase {
            name: "ext_debug_getregistry",
            code: r#"local r = debug.getregistry() return type(r) .. ',' .. tostring(r == debug.getregistry())"#,
            expected: r#"table,true"#,
        },
        ScriptTestCase {
            name: "ext_task_api_surface",
            code: r#"return type(task.spawn) .. ',' .. type(task.defer) .. ',' .. type(task.delay) .. ',' .. type(task.wait) .. ',' .. type(task.cancel) .. ',' .. type(task.synchronize) .. ',' .. type(task.desynchronize)"#,
            expected: r#"function,function,function,function,function,function,function"#,
        },
        ScriptTestCase {
            name: "ext_task_spawn_immediate_args",
            code: r#"local log = ''
local th = task.spawn(function(a, b) log ..= 'run' .. a .. b end, 1, 2)
return log .. ',' .. coroutine.status(th)"#,
            expected: r#"run12,dead"#,
        },
        ScriptTestCase {
            name: "ext_task_spawn_yield_wait",
            code: r#"local x = 0
local th = task.spawn(function() x += 1 task.wait(0.1) x += 10 end)
local s1 = coroutine.status(th)
task.wait(0.2)
return x .. ',' .. s1 .. ',' .. coroutine.status(th)"#,
            expected: r#"11,suspended,dead"#,
        },
        ScriptTestCase {
            name: "ext_task_defer_runs_on_wait",
            code: r#"local log = ''
task.defer(function() log ..= 'defer' end)
log ..= 'before'
task.wait(0)
return log"#,
            expected: r#"beforedefer"#,
        },
        ScriptTestCase {
            name: "ext_task_delay_order_args",
            code: r#"local order = {}
task.delay(0.2, function(v) order[#order + 1] = 'b' .. v end, 2)
task.delay(0.1, function(v) order[#order + 1] = 'a' .. v end, 1)
task.wait(0.5)
return table.concat(order, '-')"#,
            expected: r#"a1-b2"#,
        },
        ScriptTestCase {
            name: "ext_task_wait_returns_elapsed_main",
            code: r#"local e = task.wait(0.25) return string.format('%.2f', e)"#,
            expected: r#"0.25"#,
        },
        ScriptTestCase {
            name: "ext_task_wait_in_coroutine_elapsed",
            code: r#"local got = -1
task.spawn(function() local t = task.wait(0.5) got = t end)
task.wait(1)
return string.format('%.2f', got)"#,
            expected: r#"0.50"#,
        },
        ScriptTestCase {
            name: "ext_task_delay_chain_wait",
            code: r#"local x = 0
task.delay(0.1, function()
    x = 1
    task.wait(0.2)
    x = 2
end)
task.wait(1)
return x"#,
            expected: r#"2"#,
        },
        ScriptTestCase {
            name: "ext_task_cancel_delayed",
            code: r#"local ran = false
local th = task.delay(0.2, function() ran = true end)
task.cancel(th)
task.wait(0.5)
return tostring(ran) .. ',' .. coroutine.status(th)"#,
            expected: r#"false,dead"#,
        },
        ScriptTestCase {
            name: "ext_task_cancel_waiting",
            code: r#"local x = 0
local th = task.spawn(function() task.wait(0.5) x = 1 end)
task.cancel(th)
task.wait(1)
return x .. ',' .. coroutine.status(th)"#,
            expected: r#"0,dead"#,
        },
        ScriptTestCase {
            name: "ext_task_sync_desync_and_thread",
            code: r#"local log = ''
task.desynchronize()
task.synchronize()
task.spawn(function() task.desynchronize() log ..= 'ok' task.synchronize() end)
local co = coroutine.create(function(a) local b = coroutine.yield(a + 1) return b * 2 end)
local th = task.spawn(co, 9)
local ok1, v1 = coroutine.resume(co, 5)
return log .. ',' .. tostring(th == co) .. ',' .. tostring(ok1) .. ',' .. tostring(v1) .. ',' .. coroutine.status(co)"#,
            expected: r#"ok,true,true,10,dead"#,
        },
        ScriptTestCase {
            name: "ext_co_finally_finished_values",
            code: r#"local log = {}
local co = coroutine.create(function(a) coroutine.yield(a) return 10, 20 end)
coroutine.finally(co, function(status, ...)
    log[#log + 1] = status .. ':' .. select('#', ...) .. ':' .. tostring((...))
end)
coroutine.resume(co, 5)
coroutine.resume(co)
return table.concat(log, '|')"#,
            expected: r#"finished:2:10"#,
        },
        ScriptTestCase {
            name: "ext_co_finally_error_and_cancel",
            code: r#"local log = {}
local co1 = coroutine.create(function() error('bad', 0) end)
local co2 = coroutine.create(function() coroutine.yield() end)
coroutine.finally(co1, function(status, err) log[#log + 1] = status .. ':' .. tostring(err) end)
coroutine.finally(co2, function(status) log[#log + 1] = status end)
coroutine.resume(co1)
coroutine.resume(co2)
coroutine.close(co2)
return table.concat(log, ',')"#,
            expected: r#"error:bad,cancelled"#,
        },
        ScriptTestCase {
            name: "algo_bit_loop_1",
            code: r#"local n, k = 4, 1
local acc = 0
for i = 1, n do
    acc += bit32.bxor(i * k, i + k)
end
return acc"#,
            expected: r#"12"#,
        },
        ScriptTestCase {
            name: "algo_bit_loop_2",
            code: r#"local n, k = 5, 2
local acc = 0
for i = 1, n do
    acc += bit32.bxor(i * k, i + k)
end
return acc"#,
            expected: r#"31"#,
        },
        ScriptTestCase {
            name: "algo_bit_loop_3",
            code: r#"local n, k = 6, 3
local acc = 0
for i = 1, n do
    acc += bit32.bxor(i * k, i + k)
end
return acc"#,
            expected: r#"70"#,
        },
        ScriptTestCase {
            name: "algo_bit_loop_4",
            code: r#"local n, k = 7, 4
local acc = 0
for i = 1, n do
    acc += bit32.bxor(i * k, i + k)
end
return acc"#,
            expected: r#"120"#,
        },
        ScriptTestCase {
            name: "algo_bit_loop_5",
            code: r#"local n, k = 8, 5
local acc = 0
for i = 1, n do
    acc += bit32.bxor(i * k, i + k)
end
return acc"#,
            expected: r#"176"#,
        },
        ScriptTestCase {
            name: "algo_bit_loop_6",
            code: r#"local n, k = 9, 6
local acc = 0
for i = 1, n do
    acc += bit32.bxor(i * k, i + k)
end
return acc"#,
            expected: r#"269"#,
        },
        ScriptTestCase {
            name: "algo_bit_loop_7",
            code: r#"local n, k = 10, 7
local acc = 0
for i = 1, n do
    acc += bit32.bxor(i * k, i + k)
end
return acc"#,
            expected: r#"414"#,
        },
        ScriptTestCase {
            name: "algo_bit_loop_8",
            code: r#"local n, k = 11, 8
local acc = 0
for i = 1, n do
    acc += bit32.bxor(i * k, i + k)
end
return acc"#,
            expected: r#"554"#,
        },
        ScriptTestCase {
            name: "algo_bit_loop_9",
            code: r#"local n, k = 12, 9
local acc = 0
for i = 1, n do
    acc += bit32.bxor(i * k, i + k)
end
return acc"#,
            expected: r#"700"#,
        },
        ScriptTestCase {
            name: "algo_bit_loop_10",
            code: r#"local n, k = 13, 10
local acc = 0
for i = 1, n do
    acc += bit32.bxor(i * k, i + k)
end
return acc"#,
            expected: r#"907"#,
        },
        ScriptTestCase {
            name: "algo_bit_loop_11",
            code: r#"local n, k = 14, 11
local acc = 0
for i = 1, n do
    acc += bit32.bxor(i * k, i + k)
end
return acc"#,
            expected: r#"1190"#,
        },
        ScriptTestCase {
            name: "algo_bit_loop_12",
            code: r#"local n, k = 3, 12
local acc = 0
for i = 1, n do
    acc += bit32.bxor(i * k, i + k)
end
return acc"#,
            expected: r#"66"#,
        },
        ScriptTestCase {
            name: "algo_bit_loop_13",
            code: r#"local n, k = 4, 13
local acc = 0
for i = 1, n do
    acc += bit32.bxor(i * k, i + k)
end
return acc"#,
            expected: r#"116"#,
        },
        ScriptTestCase {
            name: "algo_bit_loop_14",
            code: r#"local n, k = 5, 14
local acc = 0
for i = 1, n do
    acc += bit32.bxor(i * k, i + k)
end
return acc"#,
            expected: r#"199"#,
        },
        ScriptTestCase {
            name: "algo_bit_loop_15",
            code: r#"local n, k = 6, 15
local acc = 0
for i = 1, n do
    acc += bit32.bxor(i * k, i + k)
end
return acc"#,
            expected: r#"330"#,
        },
        ScriptTestCase {
            name: "algo_bit_loop_16",
            code: r#"local n, k = 7, 16
local acc = 0
for i = 1, n do
    acc += bit32.bxor(i * k, i + k)
end
return acc"#,
            expected: r#"460"#,
        },
        ScriptTestCase {
            name: "algo_bit_loop_17",
            code: r#"local n, k = 8, 17
local acc = 0
for i = 1, n do
    acc += bit32.bxor(i * k, i + k)
end
return acc"#,
            expected: r#"608"#,
        },
        ScriptTestCase {
            name: "algo_bit_loop_18",
            code: r#"local n, k = 9, 18
local acc = 0
for i = 1, n do
    acc += bit32.bxor(i * k, i + k)
end
return acc"#,
            expected: r#"797"#,
        },
        ScriptTestCase {
            name: "algo_bit_loop_19",
            code: r#"local n, k = 10, 19
local acc = 0
for i = 1, n do
    acc += bit32.bxor(i * k, i + k)
end
return acc"#,
            expected: r#"1010"#,
        },
        ScriptTestCase {
            name: "algo_bit_loop_20",
            code: r#"local n, k = 11, 20
local acc = 0
for i = 1, n do
    acc += bit32.bxor(i * k, i + k)
end
return acc"#,
            expected: r#"1318"#,
        },
        ScriptTestCase {
            name: "algo_bit_loop_21",
            code: r#"local n, k = 12, 21
local acc = 0
for i = 1, n do
    acc += bit32.bxor(i * k, i + k)
end
return acc"#,
            expected: r#"1508"#,
        },
        ScriptTestCase {
            name: "algo_bit_loop_22",
            code: r#"local n, k = 13, 22
local acc = 0
for i = 1, n do
    acc += bit32.bxor(i * k, i + k)
end
return acc"#,
            expected: r#"2083"#,
        },
        ScriptTestCase {
            name: "algo_bit_loop_23",
            code: r#"local n, k = 14, 23
local acc = 0
for i = 1, n do
    acc += bit32.bxor(i * k, i + k)
end
return acc"#,
            expected: r#"2458"#,
        },
        ScriptTestCase {
            name: "algo_bit_loop_24",
            code: r#"local n, k = 3, 24
local acc = 0
for i = 1, n do
    acc += bit32.bxor(i * k, i + k)
end
return acc"#,
            expected: r#"126"#,
        },
        ScriptTestCase {
            name: "algo_bit_loop_25",
            code: r#"local n, k = 4, 25
local acc = 0
for i = 1, n do
    acc += bit32.bxor(i * k, i + k)
end
return acc"#,
            expected: r#"252"#,
        },
        ScriptTestCase {
            name: "algo_bit_loop_26",
            code: r#"local n, k = 5, 26
local acc = 0
for i = 1, n do
    acc += bit32.bxor(i * k, i + k)
end
return acc"#,
            expected: r#"399"#,
        },
        ScriptTestCase {
            name: "algo_bit_loop_27",
            code: r#"local n, k = 6, 27
local acc = 0
for i = 1, n do
    acc += bit32.bxor(i * k, i + k)
end
return acc"#,
            expected: r#"542"#,
        },
        ScriptTestCase {
            name: "algo_bit_loop_28",
            code: r#"local n, k = 7, 28
local acc = 0
for i = 1, n do
    acc += bit32.bxor(i * k, i + k)
end
return acc"#,
            expected: r#"736"#,
        },
        ScriptTestCase {
            name: "algo_bit_loop_29",
            code: r#"local n, k = 8, 29
local acc = 0
for i = 1, n do
    acc += bit32.bxor(i * k, i + k)
end
return acc"#,
            expected: r#"1008"#,
        },
        ScriptTestCase {
            name: "algo_bit_loop_30",
            code: r#"local n, k = 9, 30
local acc = 0
for i = 1, n do
    acc += bit32.bxor(i * k, i + k)
end
return acc"#,
            expected: r#"1325"#,
        },
        ScriptTestCase {
            name: "algo_bit_loop_31",
            code: r#"local n, k = 10, 31
local acc = 0
for i = 1, n do
    acc += bit32.bxor(i * k, i + k)
end
return acc"#,
            expected: r#"1750"#,
        },
        ScriptTestCase {
            name: "algo_bit_loop_32",
            code: r#"local n, k = 11, 32
local acc = 0
for i = 1, n do
    acc += bit32.bxor(i * k, i + k)
end
return acc"#,
            expected: r#"2146"#,
        },
        ScriptTestCase {
            name: "algo_bit_loop_33",
            code: r#"local n, k = 12, 33
local acc = 0
for i = 1, n do
    acc += bit32.bxor(i * k, i + k)
end
return acc"#,
            expected: r#"2540"#,
        },
        ScriptTestCase {
            name: "algo_bit_loop_34",
            code: r#"local n, k = 13, 34
local acc = 0
for i = 1, n do
    acc += bit32.bxor(i * k, i + k)
end
return acc"#,
            expected: r#"3067"#,
        },
        ScriptTestCase {
            name: "algo_bit_loop_35",
            code: r#"local n, k = 14, 35
local acc = 0
for i = 1, n do
    acc += bit32.bxor(i * k, i + k)
end
return acc"#,
            expected: r#"3726"#,
        },
        ScriptTestCase {
            name: "algo_bit_loop_36",
            code: r#"local n, k = 3, 36
local acc = 0
for i = 1, n do
    acc += bit32.bxor(i * k, i + k)
end
return acc"#,
            expected: r#"186"#,
        },
        ScriptTestCase {
            name: "algo_bit_loop_37",
            code: r#"local n, k = 4, 37
local acc = 0
for i = 1, n do
    acc += bit32.bxor(i * k, i + k)
end
return acc"#,
            expected: r#"372"#,
        },
        ScriptTestCase {
            name: "algo_bit_loop_38",
            code: r#"local n, k = 5, 38
local acc = 0
for i = 1, n do
    acc += bit32.bxor(i * k, i + k)
end
return acc"#,
            expected: r#"519"#,
        },
        ScriptTestCase {
            name: "algo_bit_loop_39",
            code: r#"local n, k = 6, 39
local acc = 0
for i = 1, n do
    acc += bit32.bxor(i * k, i + k)
end
return acc"#,
            expected: r#"834"#,
        },
        ScriptTestCase {
            name: "algo_bit_loop_40",
            code: r#"local n, k = 7, 40
local acc = 0
for i = 1, n do
    acc += bit32.bxor(i * k, i + k)
end
return acc"#,
            expected: r#"1108"#,
        },
        ScriptTestCase {
            name: "algo_bit_loop_41",
            code: r#"local n, k = 8, 41
local acc = 0
for i = 1, n do
    acc += bit32.bxor(i * k, i + k)
end
return acc"#,
            expected: r#"1472"#,
        },
        ScriptTestCase {
            name: "algo_bit_loop_42",
            code: r#"local n, k = 9, 42
local acc = 0
for i = 1, n do
    acc += bit32.bxor(i * k, i + k)
end
return acc"#,
            expected: r#"1757"#,
        },
        ScriptTestCase {
            name: "algo_bit_loop_43",
            code: r#"local n, k = 10, 43
local acc = 0
for i = 1, n do
    acc += bit32.bxor(i * k, i + k)
end
return acc"#,
            expected: r#"2474"#,
        },
        ScriptTestCase {
            name: "algo_bit_loop_44",
            code: r#"local n, k = 11, 44
local acc = 0
for i = 1, n do
    acc += bit32.bxor(i * k, i + k)
end
return acc"#,
            expected: r#"2878"#,
        },
        ScriptTestCase {
            name: "algo_bit_loop_45",
            code: r#"local n, k = 12, 45
local acc = 0
for i = 1, n do
    acc += bit32.bxor(i * k, i + k)
end
return acc"#,
            expected: r#"3524"#,
        },
        ScriptTestCase {
            name: "algo_bit_loop_46",
            code: r#"local n, k = 13, 46
local acc = 0
for i = 1, n do
    acc += bit32.bxor(i * k, i + k)
end
return acc"#,
            expected: r#"4163"#,
        },
        ScriptTestCase {
            name: "algo_bit_loop_47",
            code: r#"local n, k = 14, 47
local acc = 0
for i = 1, n do
    acc += bit32.bxor(i * k, i + k)
end
return acc"#,
            expected: r#"5026"#,
        },
        ScriptTestCase {
            name: "algo_bit_loop_48",
            code: r#"local n, k = 3, 48
local acc = 0
for i = 1, n do
    acc += bit32.bxor(i * k, i + k)
end
return acc"#,
            expected: r#"246"#,
        },
        ScriptTestCase {
            name: "algo_bit_loop_49",
            code: r#"local n, k = 4, 49
local acc = 0
for i = 1, n do
    acc += bit32.bxor(i * k, i + k)
end
return acc"#,
            expected: r#"492"#,
        },
        ScriptTestCase {
            name: "algo_bit_loop_50",
            code: r#"local n, k = 5, 50
local acc = 0
for i = 1, n do
    acc += bit32.bxor(i * k, i + k)
end
return acc"#,
            expected: r#"703"#,
        },
        ScriptTestCase {
            name: "algo_bit_loop_51",
            code: r#"local n, k = 6, 51
local acc = 0
for i = 1, n do
    acc += bit32.bxor(i * k, i + k)
end
return acc"#,
            expected: r#"982"#,
        },
        ScriptTestCase {
            name: "algo_bit_loop_52",
            code: r#"local n, k = 7, 52
local acc = 0
for i = 1, n do
    acc += bit32.bxor(i * k, i + k)
end
return acc"#,
            expected: r#"1416"#,
        },
        ScriptTestCase {
            name: "algo_bit_loop_53",
            code: r#"local n, k = 8, 53
local acc = 0
for i = 1, n do
    acc += bit32.bxor(i * k, i + k)
end
return acc"#,
            expected: r#"1808"#,
        },
        ScriptTestCase {
            name: "algo_bit_loop_54",
            code: r#"local n, k = 9, 54
local acc = 0
for i = 1, n do
    acc += bit32.bxor(i * k, i + k)
end
return acc"#,
            expected: r#"2349"#,
        },
        ScriptTestCase {
            name: "algo_bit_loop_55",
            code: r#"local n, k = 10, 55
local acc = 0
for i = 1, n do
    acc += bit32.bxor(i * k, i + k)
end
return acc"#,
            expected: r#"3054"#,
        },
        ScriptTestCase {
            name: "algo_bit_loop_56",
            code: r#"local n, k = 11, 56
local acc = 0
for i = 1, n do
    acc += bit32.bxor(i * k, i + k)
end
return acc"#,
            expected: r#"3546"#,
        },
        ScriptTestCase {
            name: "algo_bit_loop_57",
            code: r#"local n, k = 12, 57
local acc = 0
for i = 1, n do
    acc += bit32.bxor(i * k, i + k)
end
return acc"#,
            expected: r#"4476"#,
        },
        ScriptTestCase {
            name: "algo_bit_loop_58",
            code: r#"local n, k = 13, 58
local acc = 0
for i = 1, n do
    acc += bit32.bxor(i * k, i + k)
end
return acc"#,
            expected: r#"5003"#,
        },
        ScriptTestCase {
            name: "algo_bit_loop_59",
            code: r#"local n, k = 14, 59
local acc = 0
for i = 1, n do
    acc += bit32.bxor(i * k, i + k)
end
return acc"#,
            expected: r#"6038"#,
        },
        ScriptTestCase {
            name: "algo_bit_loop_60",
            code: r#"local n, k = 3, 60
local acc = 0
for i = 1, n do
    acc += bit32.bxor(i * k, i + k)
end
return acc"#,
            expected: r#"210"#,
        },
    ]
}
