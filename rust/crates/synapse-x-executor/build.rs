use std::env;
use std::fs;
use std::path::PathBuf;

fn long_open(source: &[u8], at: usize) -> Option<(usize, usize)> {
    if source.get(at) != Some(&b'[') { return None; }
    let mut end = at + 1;
    while source.get(end) == Some(&b'=') { end += 1; }
    (source.get(end) == Some(&b'[')).then_some((end + 1, end - at - 1))
}

fn long_close(source: &[u8], at: usize, equals: usize) -> bool {
    source.get(at) == Some(&b']')
        && source.get(at + 1..at + 1 + equals)
            .is_some_and(|middle| middle.iter().all(|&byte| byte == b'='))
        && source.get(at + 1 + equals) == Some(&b']')
}

fn blank_comment(output: &mut [u8], source: &[u8], start: usize, end: usize) {
    for at in start..end {
        if source[at] != b'\n' && source[at] != b'\r' { output[at] = b' '; }
    }
}

fn preserved_comment(source: &[u8], line_start: usize, comment: usize, end: usize) -> bool {
    if comment != line_start { return false; }
    let line = &source[comment..end];
    line.starts_with(b"-- @section ")
        || line.starts_with(b"-- @chunk")
        || line.starts_with(b"-- @wrapper ")
        || line.starts_with(b"-- @vendor UniversalSynSaveInstance ")
        || line.starts_with(b"-- UniversalSynSaveInstance ")
        || line.starts_with(b"-- Upstream: Solo-SLH/UniversalSynSaveInstance")
        || line.starts_with(b"-- Modified 2026-11-30 for local providers")
        || line.starts_with(b"-- License and original source: ")
}

                                                                           
                                                                     
pub(crate) fn strip_luau_comments(source: &str) -> Result<String, String> {
    let input = source.as_bytes();
    let mut output = input.to_vec();
    let mut at = 0usize;
    let mut line_start = 0usize;
    while at < input.len() {
        match input[at] {
            b'\n' => { at += 1; line_start = at; },
            b'\'' | b'"' | b'`' => {
                let quote = input[at];
                at += 1;
                let mut closed = false;
                while at < input.len() {
                    if input[at] == b'\\' {
                        at += 1;
                        if at >= input.len() { break; }
                        if input[at] == b'\n' { line_start = at + 1; }
                        at += 1;
                    } else if input[at] == quote {
                        at += 1;
                        closed = true;
                        break;
                    } else {
                        if input[at] == b'\n' { line_start = at + 1; }
                        at += 1;
                    }
                }
                if !closed { return Err("unterminated quoted Luau string".into()); }
            },
            b'[' => {
                if let Some((open_end, equals)) = long_open(input, at) {
                    at = open_end;
                    let mut closed = false;
                    while at < input.len() {
                        if long_close(input, at, equals) {
                            at += equals + 2;
                            closed = true;
                            break;
                        }
                        if input[at] == b'\n' { line_start = at + 1; }
                        at += 1;
                    }
                    if !closed { return Err("unterminated long Luau string".into()); }
                } else { at += 1; }
            },
            b'-' if input.get(at + 1) == Some(&b'-') => {
                let start = at;
                if let Some((open_end, equals)) = long_open(input, at + 2) {
                    at = open_end;
                    let mut closed = false;
                    while at < input.len() {
                        if long_close(input, at, equals) {
                            at += equals + 2;
                            closed = true;
                            break;
                        }
                        if input[at] == b'\n' { line_start = at + 1; }
                        at += 1;
                    }
                    if !closed { return Err("unterminated long Luau comment".into()); }
                    blank_comment(&mut output, input, start, at);
                } else {
                    while at < input.len() && input[at] != b'\n' { at += 1; }
                    if !preserved_comment(input, line_start, start, at) {
                        blank_comment(&mut output, input, start, at);
                    }
                }
            },
            _ => at += 1,
        }
    }
    String::from_utf8(output).map_err(|error| format!("comment stripping broke UTF-8: {error}"))
}

fn main() {
    let manifest = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let luau_dir = manifest.join("../../../.build/luau-0.750-build/Release");
    assert!(luau_dir.join("luau.lib").is_file(), "pinned Luau 0.750 library is missing");
    println!("cargo:rustc-link-search=native={}", luau_dir.display());
    println!("cargo:rustc-link-lib=static=luau");
    let source_path = manifest.join("../../env/init.lua");
    println!("cargo:rerun-if-changed={}", source_path.display());
    println!("cargo:rerun-if-env-changed=PROFILE");
    let source = fs::read_to_string(&source_path).expect("read env/init.lua");
    // Keep generated markers LF-only so runtime wrapper lookups match on Windows checkouts.
    let source = source.replace("\r\n", "\n").replace('\r', "\n");
    let output = if env::var("PROFILE").as_deref() == Ok("release") {
        strip_luau_comments(&source).expect("strip release Luau comments")
    } else { source };
    for marker in [
        "-- @section bootstrap", "-- @section prelude", "-- @section post-http",
        "-- @section httpget-guard", "-- @section runtime-wrappers",
    ] {
        assert_eq!(output.matches(marker).count(), 1, "missing or repeated marker {marker}");
    }
    assert_eq!(output.matches("-- @chunk").count(), 4, "bootstrap marker count changed");
    // 29 RUNTIME_WRAPPER_NAMES plus actor.SOURCE_PREFIX and actor.SOURCE_SUFFIX.
    assert_eq!(output.matches("\n-- @wrapper ").count(), 31, "wrapper marker count changed");
    let output_path = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR")).join("init.lua");
    fs::write(output_path, output).expect("write prepared init.lua");
}
