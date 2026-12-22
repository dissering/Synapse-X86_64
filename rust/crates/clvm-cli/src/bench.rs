//! Benchmark driver, ported from `runBenchmarks` in
//! `CLVM/VM/src/tests_and_bench.cpp`.
//!
//! Three workloads run on one host VM: recursive/iterative Fibonacci, an
//! N-body simulation and a string-heavy loop. Each prints elapsed wall time
//! and the first returned value.

use std::time::Instant;

use clvm_stdlib::open_standard_libraries;
use clvm_vm::{HostVM, VM};

/// One benchmark: display name and Luau source.
struct BenchItem {
    name: &'static str,
    code: &'static str,
}

const BENCHES: [BenchItem; 3] = [
    BenchItem {
        name: "fib(26) recursive + iterative",
        code: r##"
                local function fib(n: number): number
                    if n < 2 then return n end
                    return fib(n - 1) + fib(n - 2)
                end
                local r1 = fib(26)
                local a, b = 0, 1
                for i = 1, 10000 do
                    a, b = b, (a + b) % 1000000007
                end
                return r1, a
            "##,
    },
    BenchItem {
        name: "nbody(2000 steps, 4 bodies)",
        code: r##"
                local bodies = {
                    { x = 0.0, y = 0.0, z = 0.0, vx = 0.0, vy = 0.0, vz = 0.0, m = 1000.0 },
                    { x = 4.8, y = -1.1, z = -0.1, vx = 0.001, vy = 0.007, vz = 0.0, m = 0.95 },
                    { x = 8.3, y = 4.1, z = -0.4, vx = -0.002, vy = 0.004, vz = 0.0, m = 0.28 },
                    { x = 12.8, y = -15.1, z = 0.2, vx = 0.002, vy = 0.002, vz = 0.0, m = 0.04 }
                }
                local dt = 0.01
                local n = #bodies
                for step = 1, 2000 do
                    for i = 1, n do
                        local bi = bodies[i]
                        for j = i + 1, n do
                            local bj = bodies[j]
                            local dx = bi.x - bj.x
                            local dy = bi.y - bj.y
                            local dz = bi.z - bj.z
                            local d2 = dx * dx + dy * dy + dz * dz + 0.0001
                            local mag = dt / (d2 * math.sqrt(d2))
                            bi.vx -= dx * bj.m * mag
                            bi.vy -= dy * bj.m * mag
                            bi.vz -= dz * bj.m * mag
                            bj.vx += dx * bi.m * mag
                            bj.vy += dy * bi.m * mag
                            bj.vz += dz * bi.m * mag
                        end
                    end
                    for i = 1, n do
                        local b = bodies[i]
                        b.x += dt * b.vx
                        b.y += dt * b.vy
                        b.z += dt * b.vz
                    end
                end
                return string.format("%.4f", bodies[2].x)
            "##,
    },
    BenchItem {
        name: "string_ops (pattern match, gsub, format, pack)",
        code: r##"
                local acc = 0
                for i = 1, 1500 do
                    local s = string.format("item_%04d = %d; tag=%s", i, i * 7, "luau")
                    local k, v = string.match(s, "(%w+)%s*=%s*(%d+)")
                    local r, cnt = string.gsub(s, "%d+", "#")
                    local packed = string.pack("<I4I4", i, cnt)
                    local u1, u2 = string.unpack("<I4I4", packed)
                    acc += u1 + u2 + #r + (#k or 0) + (tonumber(v) or 0)
                end
                return acc
            "##,
    },
];

/// Run every benchmark, printing name, milliseconds and result.
pub fn run_benchmarks() {
    let mut host = HostVM::new();
    open_standard_libraries(host.state_mut());
    println!("=== CLVM Benchmark Suite ===");
    for bench in &BENCHES {
        let start = Instant::now();
        let res = host.eval_string(bench.code, bench.name, &[]);
        let ms = start.elapsed().as_secs_f64() * 1000.0;

        let out_val = if !res.ok {
            format!("ERROR: {}", res.error_message)
        } else if res.values.is_empty() {
            "nil".to_string()
        } else {
            let main = host.state().main_thread();
            match VM::new(host.state_mut()).value_to_string(main, res.values[0]) {
                Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
                Err(err) => format!("ERROR: {err}"),
            }
        };

        println!(
            "  {:<42} | {:>8.2} ms | result = {}",
            bench.name, ms, out_val
        );
    }
}
