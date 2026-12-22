//! Grammar and mutation fuzzer, ported from `runFuzzer` in
//! `CLVM/VM/src/tests_and_bench.cpp`.
//!
//! Each round generates a syntactically plausible program from a small
//! expression grammar, runs it, then flips one character to noise and runs the
//! mangled variant. Both runs go through the ordinary [`HostVM::eval_string`]
//! path, which reports errors as values, so hostile input never panics here.

use clvm_stdlib::open_standard_libraries;
use clvm_vm::HostVM;

/// xorshift32, the same generator as the C++ `nextRand` lambda.
struct Rng(u32);

impl Rng {
    fn new(seed: u32) -> Self {
        Self(if seed != 0 { seed } else { 0x1357_9BDF })
    }

    fn next(&mut self) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0
    }
}

/// Generate one expression of at most `depth` nesting levels.
fn gen_expr(rng: &mut Rng, depth: i32) -> String {
    if depth <= 0 {
        return match rng.next() % 6 {
            0 => (rng.next() % 100 + 1).to_string(),
            1 => format!("0x{}", rng.next() % 9 + 1),
            2 => "0b1011".to_string(),
            3 => format!("'s{}'", rng.next() % 20),
            4 => {
                if rng.next() & 1 != 0 {
                    "true".to_string()
                } else {
                    "false".to_string()
                }
            }
            _ => "a".to_string(),
        };
    }
    match rng.next() % 6 {
        0 => {
            const OPS: [&str; 9] = [
                " + ", " - ", " * ", " % ", " == ", " ~= ", " < ", " and ", " or ",
            ];
            let op = OPS[(rng.next() % 9) as usize];
            let lhs = gen_expr(rng, depth - 1);
            let rhs = gen_expr(rng, depth - 1);
            format!("({lhs}{op}{rhs})")
        }
        1 => {
            let cond = gen_expr(rng, depth - 1);
            let then = gen_expr(rng, depth - 1);
            let otherwise = gen_expr(rng, depth - 1);
            format!("(if {cond} then {then} else {otherwise})")
        }
        2 => format!("not ({})", gen_expr(rng, depth - 1)),
        3 => format!("`v={{{}}}`", gen_expr(rng, depth - 1)),
        4 => format!("#{{1, 2, {}}}", gen_expr(rng, depth - 1)),
        _ => "(function(x: number): any return x end)(42)".to_string(),
    }
}

/// Run `iterations` grammar plus mutation rounds. Returns true when at least
/// one generated program executed successfully.
pub fn run_fuzzer(iterations: i32, seed: u32) -> bool {
    let mut rng = Rng::new(seed);

    let mut host = HostVM::new();
    open_standard_libraries(host.state_mut());
    host.set_instruction_limit(50_000);
    host.set_memory_limit(16 * 1024 * 1024);

    // Noise bytes injected into a valid program to exercise error paths.
    const NOISE: [u8; 12] = *b"{}[]()`:=~@\\";

    let mut valid_executions = 0;
    for i in 0..iterations {
        let mut program = String::new();
        program.push_str(&format!("local a: any = {}\n", rng.next() % 50));
        program.push_str("local t = { x = 1, y = 2, 10, 20 }\n");
        program.push_str("for idx = 1, 4 do\n");
        program.push_str(&format!("  local r = {}\n", gen_expr(&mut rng, 3)));
        program.push_str("  if r then t.x += 1 else t.y += 1 end\n");
        program.push_str("end\n");
        program.push_str("return t.x + t.y\n");

        let res = host.eval_string(&program, &format!("=fuzz_valid_{i}"), &[]);
        if res.ok {
            valid_executions += 1;
        }

        // Mutate one byte to noise and make sure the error paths survive it.
        let mut mutated = program.into_bytes();
        if !mutated.is_empty() {
            let pos = (rng.next() as usize) % mutated.len();
            mutated[pos] = NOISE[(rng.next() % NOISE.len() as u32) as usize];
        }
        let mutated = String::from_utf8_lossy(&mutated).into_owned();
        let _ = host.eval_string(&mutated, &format!("=fuzz_mut_{i}"), &[]);
    }

    println!(
        "[Fuzzer] Completed {iterations} grammar + mutation rounds ({valid_executions} valid scripts executed, 0 crashes)."
    );
    valid_executions > 0
}
