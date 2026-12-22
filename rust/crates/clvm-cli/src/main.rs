//! CLVM command-line driver, ported from `CLVM/main.cpp`.
//!
//! Modes: `--tests [--verbose]`, `--fuzz [n]`, `--bench`, `--disasm <file>`,
//! `--run <file>`, `-h`/`--help`, or a bare script path.

mod bench;
mod conformance;
mod fuzz;

use std::io::Write;

use clvm_stdlib::open_standard_libraries;
use clvm_vm::{HostVM, VM};

/// Read a script file as bytes; an unreadable file yields an empty vector,
/// exactly like the C++ `readTextFile`.
fn read_text_file(path: &str) -> Vec<u8> {
    std::fs::read(path).unwrap_or_default()
}

/// Compile and either disassemble or run one script file.
fn run_script(path: &str, disassemble: bool) -> i32 {
    let bytes = read_text_file(path);
    if bytes.is_empty() {
        eprintln!("cannot read script: {path}");
        return 2;
    }
    // The C++ lexer accepts arbitrary bytes; this port's compiler takes &str,
    // so a non-UTF-8 script is refused with the same message as unreadable.
    let Ok(source) = String::from_utf8(bytes) else {
        eprintln!("cannot read script: {path}");
        return 2;
    };

    let mut host = HostVM::new();
    open_standard_libraries(host.state_mut());
    let chunk_name = format!("={path}");

    if disassemble {
        return match host.disassemble(&source, &chunk_name) {
            Ok(text) => {
                println!("{text}");
                0
            }
            Err(err) => {
                eprintln!("{err}");
                1
            }
        };
    }

    let result = host.eval_string(&source, &chunk_name, &[]);
    if !result.ok {
        eprintln!("{}", result.error_message);
        if !result.traceback.is_empty() {
            eprintln!("{}", result.traceback);
        }
        return 1;
    }

    let main = host.state().main_thread();
    let mut out = Vec::new();
    for (i, value) in result.values.iter().enumerate() {
        if i > 0 {
            out.push(b'\t');
        }
        match VM::new(host.state_mut()).value_to_string(main, *value) {
            Ok(bytes) => out.extend_from_slice(&bytes),
            Err(err) => {
                eprintln!("{err}");
                return 1;
            }
        }
    }
    if !result.values.is_empty() {
        out.push(b'\n');
    }
    let mut stdout = std::io::stdout();
    let _ = stdout.write_all(&out);
    0
}

/// C `atoi` semantics: optional whitespace and sign, then digits, saturating
/// instead of relying on overflow being undefined.
fn c_atoi(text: &str) -> i32 {
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() && matches!(bytes[i], b' ' | b'\t' | b'\n' | b'\x0b' | b'\x0c' | b'\r') {
        i += 1;
    }
    let mut sign = 1i64;
    if i < bytes.len() && (bytes[i] == b'+' || bytes[i] == b'-') {
        if bytes[i] == b'-' {
            sign = -1;
        }
        i += 1;
    }
    let mut value = 0i64;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        value = value
            .saturating_mul(10)
            .saturating_add((bytes[i] - b'0') as i64);
        i += 1;
    }
    value
        .saturating_mul(sign)
        .clamp(i32::MIN as i64, i32::MAX as i64) as i32
}

/// Dispatch on the first argument.
fn run() -> i32 {
    let args: Vec<String> = std::env::args().collect();
    let mode = args.get(1).map(String::as_str).unwrap_or("--tests");

    match mode {
        "--tests" => {
            let verbose = args.get(2).map(String::as_str) == Some("--verbose");
            let summary = conformance::run_conformance_suite(verbose);
            println!(
                "CLVM conformance: {}/{} passed, {} failed",
                summary.passed, summary.total, summary.failed
            );
            if summary.failed != 0 {
                for failure in &summary.failures {
                    eprintln!("FAIL {failure}");
                }
                return 1;
            }
            0
        }
        "--fuzz" => {
            let mut iterations = args.get(2).map(|s| c_atoi(s)).unwrap_or(250);
            if iterations < 1 {
                iterations = 250;
            }
            if fuzz::run_fuzzer(iterations, 0) {
                0
            } else {
                1
            }
        }
        "--bench" => {
            bench::run_benchmarks();
            0
        }
        "--disasm" => {
            if args.len() < 3 {
                eprintln!("usage: clvm_cli --disasm <file>");
                return 2;
            }
            run_script(&args[2], true)
        }
        "--run" => {
            if args.len() < 3 {
                eprintln!("usage: clvm_cli --run <file>");
                return 2;
            }
            run_script(&args[2], false)
        }
        "-h" | "--help" => {
            println!("usage: clvm_cli [--tests|--fuzz [n]|--bench|--disasm <file>|--run <file>]");
            0
        }
        _ => run_script(mode, false),
    }
}

fn main() {
    std::process::exit(run());
}
