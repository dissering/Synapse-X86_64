//! String, bit32, utf8, os, buffer, vector and debug libraries.
//!
//! Mirrors `CLVM/VM/src/stdlib_str_ext.cpp`. [`open_string_and_ext_libs`]
//! registers every library the C++ function opens, with the same names and
//! the same error messages.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Instant;

use clvm_core::{
    format_number, GcKind, GcRef, NativeFunc, UserdataPayload, VMState, Value, VmSignal,
};
use clvm_vm::vm::VM;

use crate::helpers::{register_lib_func, register_lib_func_dyn, return_values, table_set_global};

type NativeResult = Result<i32, VmSignal>;

// ============================================================================
// Shared argument helpers
// ============================================================================

/// C `isalpha` in the "C" locale.
fn c_isalpha(c: u8) -> bool {
    c.is_ascii_alphabetic()
}

/// C `iscntrl` in the "C" locale.
fn c_iscntrl(c: u8) -> bool {
    c < 0x20 || c == 0x7f
}

/// C `isgraph` in the "C" locale.
fn c_isgraph(c: u8) -> bool {
    (0x21..=0x7e).contains(&c)
}

/// C `ispunct` in the "C" locale.
fn c_ispunct(c: u8) -> bool {
    c_isgraph(c) && !c.is_ascii_alphanumeric()
}

/// C `isspace` in the "C" locale (includes the vertical tab Rust omits).
fn c_isspace(c: u8) -> bool {
    matches!(c, b' ' | b'\t' | b'\n' | 0x0b | 0x0c | b'\r')
}

/// C `tolower` for one byte in the "C" locale.
fn c_tolower(c: u8) -> u8 {
    c.to_ascii_lowercase()
}

/// C `toupper` for one byte in the "C" locale.
fn c_toupper(c: u8) -> u8 {
    c.to_ascii_uppercase()
}

/// Read argument `idx` as a string, mirroring `requireString`.
///
/// Numbers are formatted like `VM::formatNumber`, exactly as the C++ helper
/// does, so `string.len(42)` is `2`.
fn require_string(
    vm: &mut VMState,
    co: GcRef,
    nargs: i32,
    base: usize,
    idx: i32,
    fn_name: &str,
) -> Result<Vec<u8>, VmSignal> {
    if idx >= nargs {
        return VM::new(vm).raise(
            Some(co),
            format!(
                "missing argument #{} to '{}' (string expected)",
                idx + 1,
                fn_name
            ),
            1,
        );
    }
    let v = vm.co_get(co, base + idx as usize);
    if let Value::String(r) = v {
        if let Some(bytes) = vm.string_bytes(r) {
            return Ok(bytes.to_vec());
        }
    }
    if let Value::Number(n) = v {
        return Ok(format_number(n).into_bytes());
    }
    let name = vm.type_name(v);
    VM::new(vm).raise(
        Some(co),
        format!(
            "invalid argument #{} to '{}' (string expected, got {})",
            idx + 1,
            fn_name,
            name
        ),
        1,
    )
}

/// Read argument `idx` as a number with coercion, mirroring `requireNumArg`.
fn require_num_arg(
    vm: &mut VMState,
    co: GcRef,
    nargs: i32,
    base: usize,
    idx: i32,
    fn_name: &str,
) -> Result<f64, VmSignal> {
    if idx >= nargs {
        return VM::new(vm).raise(
            Some(co),
            format!(
                "missing argument #{} to '{}' (number expected)",
                idx + 1,
                fn_name
            ),
            1,
        );
    }
    let v = vm.co_get(co, base + idx as usize);
    if let Some(n) = VM::new(vm).try_coerce_number(v) {
        return Ok(n);
    }
    let name = vm.type_name(v);
    VM::new(vm).raise(
        Some(co),
        format!(
            "invalid argument #{} to '{}' (number expected, got {})",
            idx + 1,
            fn_name,
            name
        ),
        1,
    )
}

/// The C++ `static_cast<int64_t>` of a double.
///
/// Out-of-range conversions are undefined behaviour in C++; x86-64 compiles
/// them to `cvttsd2si`, which yields `INT64_MIN`, so the port reproduces that
/// instead of picking a different arbitrary value.
fn to_i64_cast(n: f64) -> i64 {
    if n.is_nan() || n >= 9_223_372_036_854_775_808.0 || n < -9_223_372_036_854_775_808.0 {
        i64::MIN
    } else {
        n as i64
    }
}

/// The C++ `static_cast<int>` of a double, with the same x86-64 behaviour as
/// [`to_i64_cast`] (`INT32_MIN` when the value is not representable).
fn to_i32_cast(n: f64) -> i32 {
    if n.is_nan() || n >= 2_147_483_648.0 || n < -2_147_483_648.0 {
        i32::MIN
    } else {
        n as i32
    }
}

/// The C++ `toUint32` helper: reduce modulo 2^32 and wrap negatives.
fn to_uint32(d: f64) -> u32 {
    let mut i = (d % 4_294_967_296.0) as i64;
    if i < 0 {
        i += 4_294_967_296;
    }
    i as u32
}

/// The C++ `relativeStringPos`: translate a Lua string index into a 0-based
/// position, clamping negatives to the front.
fn relative_string_pos(pos: i64, len: usize) -> i64 {
    let slen = len as i64;
    if pos >= 0 {
        return pos;
    }
    if pos.unsigned_abs() > slen as u64 {
        return 0;
    }
    slen + pos + 1
}

/// Find `needle` in `hay` at or after `start`, like `std::string::find`.
fn find_subslice(hay: &[u8], needle: &[u8], start: usize) -> Option<usize> {
    if needle.is_empty() {
        return if start <= hay.len() {
            Some(start)
        } else {
            None
        };
    }
    if start >= hay.len() {
        return None;
    }
    hay[start..]
        .windows(needle.len())
        .position(|w| w == needle)
        .map(|i| i + start)
}

// ============================================================================
// Full Lua pattern matching engine
// ============================================================================

const MAX_CAPTURES: usize = 32;
const CAP_UNFINISHED: isize = -1;
const CAP_POSITION: isize = -2;
/// Recursion guard of the C++ engine.
const MAX_PATTERN_DEPTH: i32 = 200;

/// State of one pattern match, mirroring the C++ `MatchState`.
///
/// Source and pattern are byte slices addressed by index; the C++ code walks
/// pointers into NUL-terminated `std::string`s, and every out-of-range read it
/// performs lands on that terminator, so [`MatchState::src_byte`] and
/// [`MatchState::pat_byte`] return 0 past the end.
struct MatchState<'a> {
    src: &'a [u8],
    pat: &'a [u8],
    src_end: usize,
    pat_end: usize,
    co: GcRef,
    depth: i32,
    level: i32,
    capture: [(usize, isize); MAX_CAPTURES],
}

impl<'a> MatchState<'a> {
    fn new(src: &'a [u8], pat: &'a [u8], co: GcRef) -> Self {
        Self {
            src,
            pat,
            src_end: src.len(),
            pat_end: pat.len(),
            co,
            depth: 0,
            level: 0,
            capture: [(0, 0); MAX_CAPTURES],
        }
    }

    fn src_byte(&self, i: usize) -> u8 {
        self.src.get(i).copied().unwrap_or(0)
    }

    fn pat_byte(&self, i: usize) -> u8 {
        self.pat.get(i).copied().unwrap_or(0)
    }

    fn error(&self, vm: &mut VMState, msg: &str) -> VmSignal {
        VM::new(vm).runtime_error(Some(self.co), msg, 1)
    }
}

/// C `matchClass`: match one byte against a `%`-class letter.
fn match_class(c: u8, cl: u8) -> bool {
    let res = match c_tolower(cl) {
        b'a' => c_isalpha(c),
        b'c' => c_iscntrl(c),
        b'd' => c.is_ascii_digit(),
        b'g' => c_isgraph(c),
        b'l' => c.is_ascii_lowercase(),
        b'p' => c_ispunct(c),
        b's' => c_isspace(c),
        b'u' => c.is_ascii_uppercase(),
        b'w' => c.is_ascii_alphanumeric(),
        b'x' => c.is_ascii_hexdigit(),
        b'z' => c == 0,
        _ => return cl == c,
    };
    if cl.is_ascii_lowercase() {
        res
    } else {
        !res
    }
}

/// C `classEnd`: one past the end of the class starting at `p`.
fn class_end(vm: &mut VMState, ms: &MatchState<'_>, mut p: usize) -> Result<usize, VmSignal> {
    let c = ms.pat_byte(p);
    p += 1;
    match c {
        b'%' => {
            if p == ms.pat_end {
                return Err(ms.error(vm, "malformed pattern (ends with '%')"));
            }
            Ok(p + 1)
        }
        b'[' => {
            if ms.pat_byte(p) == b'^' {
                p += 1;
            }
            loop {
                if p == ms.pat_end {
                    return Err(ms.error(vm, "malformed pattern (missing ']')"));
                }
                let ch = ms.pat_byte(p);
                p += 1;
                if ch == b'%' && p < ms.pat_end {
                    p += 1;
                }
                if ms.pat_byte(p) == b']' {
                    break;
                }
            }
            Ok(p + 1)
        }
        _ => Ok(p),
    }
}

/// C `matchBracketClass`: `p` points at `[`, `ec` at the closing `]`.
fn match_bracket_class(c: u8, pat: &[u8], mut p: usize, ec: usize) -> bool {
    let byte = |i: usize| pat.get(i).copied().unwrap_or(0);
    let mut sig = true;
    if byte(p + 1) == b'^' {
        sig = false;
        p += 1;
    }
    loop {
        p += 1;
        if p >= ec {
            break;
        }
        if byte(p) == b'%' {
            p += 1;
            if match_class(c, byte(p)) {
                return sig;
            }
        } else if byte(p + 1) == b'-' && p + 2 < ec {
            p += 2;
            if byte(p - 2) <= c && c <= byte(p) {
                return sig;
            }
        } else if byte(p) == c {
            return sig;
        }
    }
    !sig
}

/// C `singleMatch`: does the class at `p` match `s`?
fn single_match(ms: &MatchState<'_>, s: usize, p: usize, ep: usize) -> bool {
    if s >= ms.src_end {
        return false;
    }
    let c = ms.src[s];
    match ms.pat_byte(p) {
        b'.' => true,
        b'%' => match_class(c, ms.pat_byte(p + 1)),
        b'[' => match_bracket_class(c, ms.pat, p, ep - 1),
        other => other == c,
    }
}

/// C `matchBalance`: match `%bxy` starting at `s`.
fn match_balance(
    vm: &mut VMState,
    ms: &MatchState<'_>,
    s: usize,
    p: usize,
) -> Result<Option<usize>, VmSignal> {
    if p + 1 >= ms.pat_end {
        return Err(ms.error(vm, "malformed pattern (missing arguments to '%b')"));
    }
    if ms.src_byte(s) != ms.pat_byte(p) {
        return Ok(None);
    }
    let open = ms.pat_byte(p);
    let close = ms.pat_byte(p + 1);
    let mut cont = 1i32;
    let mut s = s;
    loop {
        s += 1;
        if s >= ms.src_end {
            break;
        }
        if ms.src[s] == close {
            cont -= 1;
            if cont == 0 {
                return Ok(Some(s + 1));
            }
        } else if ms.src[s] == open {
            cont += 1;
        }
    }
    Ok(None)
}

/// Forward declaration of the recursive matcher.
fn match_pattern(
    vm: &mut VMState,
    ms: &mut MatchState<'_>,
    s: usize,
    p: usize,
) -> Result<Option<usize>, VmSignal> {
    ms.depth += 1;
    if ms.depth > MAX_PATTERN_DEPTH {
        ms.depth -= 1;
        return Err(ms.error(vm, "pattern too complex"));
    }
    let result = match_pattern_inner(vm, ms, s, p);
    ms.depth -= 1;
    result
}

/// Greedy repetition, mirroring `maxExpand`.
fn max_expand(
    vm: &mut VMState,
    ms: &mut MatchState<'_>,
    s: usize,
    p: usize,
    ep: usize,
) -> Result<Option<usize>, VmSignal> {
    let mut i = 0usize;
    while single_match(ms, s + i, p, ep) {
        i += 1;
    }
    loop {
        if let Some(res) = match_pattern(vm, ms, s + i, ep + 1)? {
            return Ok(Some(res));
        }
        if i == 0 {
            return Ok(None);
        }
        i -= 1;
    }
}

/// Lazy repetition, mirroring `minExpand`.
fn min_expand(
    vm: &mut VMState,
    ms: &mut MatchState<'_>,
    mut s: usize,
    p: usize,
    ep: usize,
) -> Result<Option<usize>, VmSignal> {
    loop {
        if let Some(res) = match_pattern(vm, ms, s, ep + 1)? {
            return Ok(Some(res));
        }
        if single_match(ms, s, p, ep) {
            s += 1;
        } else {
            return Ok(None);
        }
    }
}

/// Index of the innermost unfinished capture.
fn capture_to_close(vm: &mut VMState, ms: &MatchState<'_>) -> Result<usize, VmSignal> {
    let mut l = ms.level - 1;
    while l >= 0 {
        if ms.capture[l as usize].1 == CAP_UNFINISHED {
            return Ok(l as usize);
        }
        l -= 1;
    }
    Err(ms.error(vm, "invalid pattern capture"))
}

/// Open a capture and continue matching, mirroring `startCapture`.
fn start_capture(
    vm: &mut VMState,
    ms: &mut MatchState<'_>,
    s: usize,
    p: usize,
    what: isize,
) -> Result<Option<usize>, VmSignal> {
    let level = ms.level;
    if level >= MAX_CAPTURES as i32 {
        return Err(ms.error(vm, "too many captures"));
    }
    ms.capture[level as usize] = (s, what);
    ms.level = level + 1;
    let res = match_pattern(vm, ms, s, p)?;
    if res.is_none() {
        ms.level -= 1;
    }
    Ok(res)
}

/// Close the innermost unfinished capture, mirroring `endCapture`.
fn end_capture(
    vm: &mut VMState,
    ms: &mut MatchState<'_>,
    s: usize,
    p: usize,
) -> Result<Option<usize>, VmSignal> {
    let l = capture_to_close(vm, ms)?;
    ms.capture[l].1 = (s - ms.capture[l].0) as isize;
    let res = match_pattern(vm, ms, s, p)?;
    if res.is_none() {
        ms.capture[l].1 = CAP_UNFINISHED;
    }
    Ok(res)
}

/// Validate a `%N` back-reference, mirroring `checkCapture`.
fn check_capture(vm: &mut VMState, ms: &MatchState<'_>, l: u8) -> Result<usize, VmSignal> {
    let idx = l as i32 - b'1' as i32;
    if idx < 0
        || idx >= ms.level
        || ms.capture.get(idx as usize).map(|c| c.1) == Some(CAP_UNFINISHED)
    {
        return Err(ms.error(vm, &format!("invalid capture index %{}", idx + 1)));
    }
    Ok(idx as usize)
}

/// Match a `%N` back-reference, mirroring `matchCapture`.
fn match_capture(
    vm: &mut VMState,
    ms: &mut MatchState<'_>,
    s: usize,
    l: u8,
) -> Result<Option<usize>, VmSignal> {
    let idx = check_capture(vm, ms, l)?;
    let (init, len) = ms.capture[idx];
    let len = len as usize;
    if ms.src_end - s >= len && ms.src[init..init + len] == ms.src[s..s + len] {
        return Ok(Some(s + len));
    }
    Ok(None)
}

/// The `matchPattern` dispatch loop, with the C++ `goto init` as `continue`.
fn match_pattern_inner(
    vm: &mut VMState,
    ms: &mut MatchState<'_>,
    mut s: usize,
    mut p: usize,
) -> Result<Option<usize>, VmSignal> {
    loop {
        if p == ms.pat_end {
            return Ok(Some(s));
        }
        match ms.pat_byte(p) {
            b'(' => {
                if ms.pat_byte(p + 1) == b')' {
                    return start_capture(vm, ms, s, p + 2, CAP_POSITION);
                }
                return start_capture(vm, ms, s, p + 1, CAP_UNFINISHED);
            }
            b')' => return end_capture(vm, ms, s, p + 1),
            b'$' => {
                if p + 1 == ms.pat_end {
                    return Ok(if s == ms.src_end { Some(s) } else { None });
                }
            }
            b'%' => match ms.pat_byte(p + 1) {
                b'b' => match match_balance(vm, ms, s, p + 2)? {
                    Some(ns) => {
                        s = ns;
                        p += 4;
                        continue;
                    }
                    None => return Ok(None),
                },
                b'f' => {
                    p += 2;
                    if p == ms.pat_end || ms.pat_byte(p) != b'[' {
                        return Err(ms.error(vm, "missing '[' after '%f' in pattern"));
                    }
                    let ep = class_end(vm, ms, p)?;
                    let previous = if s == 0 { 0 } else { ms.src[s - 1] };
                    let current = if s == ms.src_end { 0 } else { ms.src[s] };
                    if !match_bracket_class(previous, ms.pat, p, ep - 1)
                        && match_bracket_class(current, ms.pat, p, ep - 1)
                    {
                        p = ep;
                        continue;
                    }
                    return Ok(None);
                }
                c @ b'0'..=b'9' => match match_capture(vm, ms, s, c)? {
                    Some(ns) => {
                        s = ns;
                        p += 2;
                        continue;
                    }
                    None => return Ok(None),
                },
                _ => {}
            },
            _ => {}
        }

        let ep = class_end(vm, ms, p)?;
        if !single_match(ms, s, p, ep) {
            let ec = ms.pat_byte(ep);
            if ec == b'*' || ec == b'?' || ec == b'-' {
                p = ep + 1;
                continue;
            }
            return Ok(None);
        }

        match ms.pat_byte(ep) {
            b'?' => {
                if let Some(res) = match_pattern(vm, ms, s + 1, ep + 1)? {
                    return Ok(Some(res));
                }
                p = ep + 1;
                continue;
            }
            b'+' => return max_expand(vm, ms, s + 1, p, ep),
            b'*' => return max_expand(vm, ms, s, p, ep),
            b'-' => return min_expand(vm, ms, s, p, ep),
            _ => {
                s += 1;
                p = ep;
                continue;
            }
        }
    }
}

/// One capture as a value, mirroring `getOneCapture`.
fn get_one_capture(
    vm: &mut VMState,
    ms: &MatchState<'_>,
    i: i32,
    s: Option<usize>,
    e: Option<usize>,
) -> Result<Value, VmSignal> {
    if i >= ms.level {
        if i == 0 {
            let from = s.unwrap_or(0);
            let to = e.unwrap_or(from);
            let key = vm.intern_string(&ms.src[from..to]);
            return Ok(Value::String(key));
        }
        return Err(ms.error(vm, "invalid capture index"));
    }
    let (init, len) = ms.capture[i as usize];
    if len == CAP_UNFINISHED {
        return Err(ms.error(vm, "unfinished capture"));
    }
    if len == CAP_POSITION {
        return Ok(Value::Number((init + 1) as f64));
    }
    let key = vm.intern_string(&ms.src[init..init + len as usize]);
    Ok(Value::String(key))
}

/// Push every capture of a finished match, mirroring `pushCaptures`.
fn push_captures(
    vm: &mut VMState,
    ms: &MatchState<'_>,
    s: Option<usize>,
    e: Option<usize>,
    out: &mut Vec<Value>,
) -> Result<(), VmSignal> {
    let nlevels = if ms.level == 0 && s.is_some() {
        1
    } else {
        ms.level
    };
    for i in 0..nlevels {
        out.push(get_one_capture(vm, ms, i, s, e)?);
    }
    Ok(())
}

// ============================================================================
// String library
// ============================================================================

fn str_len(vm: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let s = require_string(vm, co, nargs, base, 0, "string.len")?;
    Ok(return_values(vm, co, &[Value::Number(s.len() as f64)]))
}

fn str_lower(vm: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let s = require_string(vm, co, nargs, base, 0, "string.lower")?;
    let out: Vec<u8> = s.iter().map(|&c| c_tolower(c)).collect();
    let key = vm.intern_string(&out);
    Ok(return_values(vm, co, &[Value::String(key)]))
}

fn str_upper(vm: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let s = require_string(vm, co, nargs, base, 0, "string.upper")?;
    let out: Vec<u8> = s.iter().map(|&c| c_toupper(c)).collect();
    let key = vm.intern_string(&out);
    Ok(return_values(vm, co, &[Value::String(key)]))
}

fn str_reverse(vm: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let mut s = require_string(vm, co, nargs, base, 0, "string.reverse")?;
    s.reverse();
    let key = vm.intern_string(&s);
    Ok(return_values(vm, co, &[Value::String(key)]))
}

fn str_sub(vm: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let s = require_string(vm, co, nargs, base, 0, "string.sub")?;
    let i = require_num_arg(vm, co, nargs, base, 1, "string.sub")? as i64;
    let j = if nargs >= 3 && !vm.co_get(co, base + 2).is_nil() {
        require_num_arg(vm, co, nargs, base, 2, "string.sub")? as i64
    } else {
        s.len() as i64
    };
    let mut start = relative_string_pos(i, s.len());
    let mut end = relative_string_pos(j, s.len());
    if start < 1 {
        start = 1;
    }
    if end > s.len() as i64 {
        end = s.len() as i64;
    }
    if start > end {
        let empty = vm.intern_string(b"");
        return Ok(return_values(vm, co, &[Value::String(empty)]));
    }
    let from = (start - 1) as usize;
    let to = (end as usize).min(s.len());
    let key = vm.intern_string(&s[from..to]);
    Ok(return_values(vm, co, &[Value::String(key)]))
}

fn str_byte(vm: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let s = require_string(vm, co, nargs, base, 0, "string.byte")?;
    let i = if nargs >= 2 && !vm.co_get(co, base + 1).is_nil() {
        require_num_arg(vm, co, nargs, base, 1, "string.byte")? as i64
    } else {
        1
    };
    let j = if nargs >= 3 && !vm.co_get(co, base + 2).is_nil() {
        require_num_arg(vm, co, nargs, base, 2, "string.byte")? as i64
    } else {
        i
    };
    let mut start = relative_string_pos(i, s.len());
    let mut end = relative_string_pos(j, s.len());
    if start < 1 {
        start = 1;
    }
    if end > s.len() as i64 {
        end = s.len() as i64;
    }
    if start > end {
        return Ok(0);
    }
    let count = (end - start + 1) as usize;
    let mut top = vm.co_top(co);
    vm.co_ensure_stack(co, top + count + 4);
    for k in start..=end {
        let b = s[(k - 1) as usize];
        vm.co_set(co, top, Value::Number(b as f64));
        top += 1;
    }
    vm.co_set_top(co, top);
    Ok(count as i32)
}

fn str_char(vm: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let mut out: Vec<u8> = Vec::with_capacity(nargs.max(0) as usize);
    for i in 0..nargs {
        let code = require_num_arg(vm, co, nargs, base, i, "string.char")?;
        if !code.is_finite() || code.floor() != code || code < 0.0 || code > 255.0 {
            return VM::new(vm).raise(
                Some(co),
                format!("bad argument #{} to 'string.char' (invalid value)", i + 1),
                1,
            );
        }
        out.push(code as u8);
    }
    let key = vm.intern_string(&out);
    Ok(return_values(vm, co, &[Value::String(key)]))
}

fn str_rep(vm: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let s = require_string(vm, co, nargs, base, 0, "string.rep")?;
    let count_d = require_num_arg(vm, co, nargs, base, 1, "string.rep")?;
    if !count_d.is_finite() || count_d.floor() != count_d {
        return VM::new(vm).raise(
            Some(co),
            "bad argument #2 to 'string.rep' (number has no integer representation)",
            1,
        );
    }
    let count = count_d.min(1e15) as i64;
    let sep = if nargs >= 3 && !vm.co_get(co, base + 2).is_nil() {
        require_string(vm, co, nargs, base, 2, "string.rep")?
    } else {
        Vec::new()
    };
    if count <= 0 {
        let empty = vm.intern_string(b"");
        return Ok(return_values(vm, co, &[Value::String(empty)]));
    }
    // The C++ cap on the result size; it also bounds the build loop below.
    const MAX_STRING_REP: usize = 100 * 1024 * 1024;
    let c = count as usize;
    if s.len() > MAX_STRING_REP / c {
        return VM::new(vm).raise(Some(co), "resulting string too large", 1);
    }
    let total = s
        .len()
        .saturating_mul(c)
        .saturating_add(sep.len().saturating_mul(c - 1));
    if total > MAX_STRING_REP {
        return VM::new(vm).raise(Some(co), "resulting string too large", 1);
    }
    if s.is_empty() && sep.is_empty() {
        // Repeating nothing is nothing; skipping the loop keeps a huge count
        // from spinning without producing bytes.
        let empty = vm.intern_string(b"");
        return Ok(return_values(vm, co, &[Value::String(empty)]));
    }
    let mut out: Vec<u8> = Vec::with_capacity(total);
    for i in 0..count {
        if i > 0 && !sep.is_empty() {
            out.extend_from_slice(&sep);
        }
        out.extend_from_slice(&s);
    }
    let key = vm.intern_string(&out);
    Ok(return_values(vm, co, &[Value::String(key)]))
}

fn str_split(vm: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let s = require_string(vm, co, nargs, base, 0, "string.split")?;
    let sep = if nargs >= 2 && !vm.co_get(co, base + 1).is_nil() {
        require_string(vm, co, nargs, base, 1, "string.split")?
    } else {
        b",".to_vec()
    };
    let res = vm.new_table(0, 8);
    vm.push_temp_root(res);
    let outcome = str_split_body(vm, co, &s, &sep, res);
    vm.pop_temp_root(1);
    outcome
}

fn str_split_body(vm: &mut VMState, co: GcRef, s: &[u8], sep: &[u8], res: GcRef) -> NativeResult {
    if sep.is_empty() {
        for i in 0..s.len() {
            let ch = vm.intern_string(&s[i..i + 1]);
            vm.table_set(res, Value::Number((i + 1) as f64), Value::String(ch));
        }
        if s.is_empty() {
            let empty = vm.intern_string(b"");
            vm.table_set(res, Value::Number(1.0), Value::String(empty));
        }
        return Ok(return_values(vm, co, &[Value::Table(res)]));
    }
    let mut pos = 0usize;
    let mut idx = 1usize;
    loop {
        match find_subslice(s, sep, pos) {
            None => {
                let part = vm.intern_string(&s[pos..]);
                vm.table_set(res, Value::Number(idx as f64), Value::String(part));
                break;
            }
            Some(found) => {
                let part = vm.intern_string(&s[pos..found]);
                vm.table_set(res, Value::Number(idx as f64), Value::String(part));
                idx += 1;
                pos = found + sep.len();
            }
        }
    }
    Ok(return_values(vm, co, &[Value::Table(res)]))
}

/// Pattern characters that make `string.find` switch to the pattern engine.
const PATTERN_SPECIALS: &[u8] = b"^$*+?.([%-";

fn str_find(vm: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let hay = require_string(vm, co, nargs, base, 0, "string.find")?;
    let pat = require_string(vm, co, nargs, base, 1, "string.find")?;
    let init_arg = if nargs >= 3 && !vm.co_get(co, base + 2).is_nil() {
        require_num_arg(vm, co, nargs, base, 2, "string.find")? as i64
    } else {
        1
    };
    let plain = nargs >= 4 && vm.co_get(co, base + 3).truthy();

    let mut init_pos = relative_string_pos(init_arg, hay.len());
    if init_pos < 1 {
        init_pos = 1;
    }
    if init_pos > hay.len() as i64 + 1 {
        return Ok(return_values(vm, co, &[Value::Nil]));
    }
    let start_offset = (init_pos - 1) as usize;

    if plain || !pat.iter().any(|c| PATTERN_SPECIALS.contains(c)) {
        if pat.is_empty() {
            return Ok(return_values(
                vm,
                co,
                &[
                    Value::Number(init_pos as f64),
                    Value::Number((init_pos - 1) as f64),
                ],
            ));
        }
        return match find_subslice(&hay, &pat, start_offset) {
            Some(found) => Ok(return_values(
                vm,
                co,
                &[
                    Value::Number((found + 1) as f64),
                    Value::Number((found + pat.len()) as f64),
                ],
            )),
            None => Ok(return_values(vm, co, &[Value::Nil])),
        };
    }

    let mut ms = MatchState::new(&hay, &pat, co);
    let mut p_start = 0usize;
    let anchor = ms.pat_byte(0) == b'^';
    if anchor {
        p_start = 1;
    }
    let mut s1 = start_offset;
    loop {
        ms.level = 0;
        ms.depth = 0;
        if let Some(res) = match_pattern(vm, &mut ms, s1, p_start)? {
            let mut out = vec![Value::Number((s1 + 1) as f64), Value::Number(res as f64)];
            push_captures(vm, &ms, None, None, &mut out)?;
            return Ok(return_values(vm, co, &out));
        }
        // The C++ do/while compares before the post-increment, so positions
        // start_offset..=srcEnd are all tried.
        let more = s1 < ms.src_end && !anchor;
        s1 += 1;
        if !more {
            break;
        }
    }
    Ok(return_values(vm, co, &[Value::Nil]))
}

fn str_match(vm: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let hay = require_string(vm, co, nargs, base, 0, "string.match")?;
    let pat = require_string(vm, co, nargs, base, 1, "string.match")?;
    let init_arg = if nargs >= 3 && !vm.co_get(co, base + 2).is_nil() {
        require_num_arg(vm, co, nargs, base, 2, "string.match")? as i64
    } else {
        1
    };
    let mut init_pos = relative_string_pos(init_arg, hay.len());
    if init_pos < 1 {
        init_pos = 1;
    }
    if init_pos > hay.len() as i64 + 1 {
        return Ok(return_values(vm, co, &[Value::Nil]));
    }

    let mut ms = MatchState::new(&hay, &pat, co);
    let mut p_start = 0usize;
    let anchor = !pat.is_empty() && pat[0] == b'^';
    if anchor {
        p_start = 1;
    }
    let mut s1 = (init_pos - 1) as usize;
    loop {
        ms.level = 0;
        ms.depth = 0;
        if let Some(res) = match_pattern(vm, &mut ms, s1, p_start)? {
            let mut out = Vec::new();
            push_captures(vm, &ms, Some(s1), Some(res), &mut out)?;
            return Ok(return_values(vm, co, &out));
        }
        let more = s1 < ms.src_end && !anchor;
        s1 += 1;
        if !more {
            break;
        }
    }
    Ok(return_values(vm, co, &[Value::Nil]))
}

fn str_gmatch(vm: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let src = require_string(vm, co, nargs, base, 0, "string.gmatch")?;
    let pat = require_string(vm, co, nargs, base, 1, "string.gmatch")?;
    let state = Rc::new(RefCell::new((0usize, -1isize)));
    let shared = Rc::clone(&state);
    let iter = vm.new_native(
        "gmatch_iterator",
        NativeFunc::Dynamic(Rc::new(
            move |st: &mut VMState, caller_co: GcRef, _nargs: i32, _base: usize| {
                gmatch_iter(st, caller_co, &src, &pat, &shared)
            },
        )),
    );
    Ok(return_values(vm, co, &[Value::Native(iter)]))
}

fn gmatch_iter(
    vm: &mut VMState,
    co: GcRef,
    src_text: &[u8],
    pat: &[u8],
    state: &Rc<RefCell<(usize, isize)>>,
) -> NativeResult {
    let mut ms = MatchState::new(src_text, pat, co);
    let (first, last) = *state.borrow();
    let mut src = first;
    while src <= ms.src_end {
        ms.level = 0;
        ms.depth = 0;
        if let Some(e) = match_pattern(vm, &mut ms, src, 0)? {
            if e as isize != last {
                *state.borrow_mut() = (e, e as isize);
                let mut out = Vec::new();
                push_captures(vm, &ms, Some(src), Some(e), &mut out)?;
                return Ok(return_values(vm, co, &out));
            }
        }
        src += 1;
    }
    Ok(0)
}

fn str_gsub(vm: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let text = require_string(vm, co, nargs, base, 0, "string.gsub")?;
    let pat = require_string(vm, co, nargs, base, 1, "string.gsub")?;
    if nargs < 3 {
        return VM::new(vm).raise(Some(co), "missing argument #3 to 'string.gsub'", 1);
    }
    let repl = vm.co_get(co, base + 2);
    let max_s = if nargs >= 4 && !vm.co_get(co, base + 3).is_nil() {
        require_num_arg(vm, co, nargs, base, 3, "string.gsub")? as i64
    } else {
        text.len() as i64 + 1
    };

    let mut ms = MatchState::new(&text, &pat, co);
    let mut p_start = 0usize;
    let anchor = !pat.is_empty() && pat[0] == b'^';
    if anchor {
        p_start = 1;
    }

    let mut out: Vec<u8> = Vec::new();
    let mut n_subst: i64 = 0;
    let mut src: usize = 0;

    while n_subst < max_s {
        ms.level = 0;
        ms.depth = 0;
        let e = match_pattern(vm, &mut ms, src, p_start)?;
        if let Some(e) = e {
            n_subst += 1;
            gsub_subst(vm, co, repl, &ms, &text, src, e, &mut out)?;
        }

        match e {
            Some(e) if e > src => src = e,
            _ => {
                if src < ms.src_end {
                    out.push(text[src]);
                    src += 1;
                } else {
                    break;
                }
            }
        }
        if anchor {
            break;
        }
    }

    if src < ms.src_end {
        out.extend_from_slice(&text[src..]);
    }

    let key = vm.intern_string(&out);
    Ok(return_values(
        vm,
        co,
        &[Value::String(key), Value::Number(n_subst as f64)],
    ))
}

/// Append one `gsub` replacement for the match `src..e`.
#[allow(clippy::too_many_arguments)]
fn gsub_subst(
    vm: &mut VMState,
    co: GcRef,
    repl: Value,
    ms: &MatchState<'_>,
    text: &[u8],
    src: usize,
    e: usize,
    out: &mut Vec<u8>,
) -> Result<(), VmSignal> {
    match repl {
        Value::String(r) => {
            let r_str = vm.string_bytes(r).map(|b| b.to_vec()).unwrap_or_default();
            gsub_subst_text(vm, co, ms, &r_str, text, src, e, out)
        }
        Value::Number(n) => {
            let r_str = format_number(n).into_bytes();
            gsub_subst_text(vm, co, ms, &r_str, text, src, e, out)
        }
        Value::Table(t) if vm.table(t).is_some() => {
            let cap0 = get_one_capture(vm, ms, 0, Some(src), Some(e))?;
            let looked = VM::new(vm).get_table(co, repl, cap0)?;
            if looked.truthy() {
                match looked {
                    Value::String(r) => {
                        if let Some(bytes) = vm.string_bytes(r) {
                            out.extend_from_slice(bytes);
                        }
                    }
                    Value::Number(n) => out.extend_from_slice(format_number(n).as_bytes()),
                    _ => {
                        let msg = format!("invalid replacement value (a {})", vm.type_name(looked));
                        return Err(ms.error(vm, &msg));
                    }
                }
            } else {
                out.extend_from_slice(&text[src..e]);
            }
            Ok(())
        }
        _ if repl.is_callable() => {
            let mut call_args = Vec::new();
            push_captures(vm, ms, Some(src), Some(e), &mut call_args)?;
            let res = VM::new(vm).call_value(Some(co), repl, &call_args, 1)?;
            let rv = res.first().copied().unwrap_or(Value::Nil);
            if rv.truthy() {
                match rv {
                    Value::String(r) => {
                        if let Some(bytes) = vm.string_bytes(r) {
                            out.extend_from_slice(bytes);
                        }
                    }
                    Value::Number(n) => out.extend_from_slice(format_number(n).as_bytes()),
                    _ => {
                        let msg = format!("invalid replacement value (a {})", vm.type_name(rv));
                        return Err(ms.error(vm, &msg));
                    }
                }
            } else {
                out.extend_from_slice(&text[src..e]);
            }
            Ok(())
        }
        _ => Err(ms.error(
            vm,
            "bad argument #3 to 'string.gsub' (string/function/table expected)",
        )),
    }
}

/// Expand a `%`-escaped replacement string.
#[allow(clippy::too_many_arguments)]
fn gsub_subst_text(
    vm: &mut VMState,
    co: GcRef,
    ms: &MatchState<'_>,
    r_str: &[u8],
    text: &[u8],
    src: usize,
    e: usize,
    out: &mut Vec<u8>,
) -> Result<(), VmSignal> {
    let mut i = 0usize;
    while i < r_str.len() {
        if r_str[i] != b'%' {
            out.push(r_str[i]);
            i += 1;
            continue;
        }
        i += 1;
        if i >= r_str.len() {
            return Err(ms.error(vm, "invalid use of '%' in replacement string"));
        }
        let esc = r_str[i];
        i += 1;
        match esc {
            b'%' => out.push(b'%'),
            b'0' => out.extend_from_slice(&text[src..e]),
            b'1'..=b'9' => {
                let cap = get_one_capture(vm, ms, (esc - b'1') as i32, Some(src), Some(e))?;
                let text = VM::new(vm).value_to_string(co, cap)?;
                out.extend_from_slice(&text);
            }
            _ => return Err(ms.error(vm, "invalid use of '%' in replacement string")),
        }
    }
    Ok(())
}

// ============================================================================
// printf-compatible formatting used by string.format
//
// The C++ code hands the specifier to std::snprintf. Rust has no printf, so
// the conversions the format string can reach are reimplemented here with C99
// semantics, including the 512-byte (and string-sized) output caps that the
// C++ buffers impose.
// ============================================================================

/// Flags of one printf conversion.
#[derive(Clone, Copy, Default)]
struct PrintFlags {
    minus: bool,
    plus: bool,
    space: bool,
    hash: bool,
    zero: bool,
}

/// Parse a conversion specifier (`%` flags width `.` precision conv).
fn parse_printf_spec(spec: &[u8]) -> (PrintFlags, Option<usize>, Option<usize>, u8) {
    let mut i = 1usize;
    let mut flags = PrintFlags::default();
    while i < spec.len() {
        match spec[i] {
            b'-' => flags.minus = true,
            b'+' => flags.plus = true,
            b' ' => flags.space = true,
            b'#' => flags.hash = true,
            b'0' => flags.zero = true,
            _ => break,
        }
        i += 1;
    }
    let mut width: Option<usize> = None;
    while i < spec.len() && spec[i].is_ascii_digit() {
        let d = (spec[i] - b'0') as usize;
        width = Some(width.unwrap_or(0).saturating_mul(10).saturating_add(d));
        i += 1;
    }
    let mut prec: Option<usize> = None;
    if i < spec.len() && spec[i] == b'.' {
        i += 1;
        let mut p = 0usize;
        while i < spec.len() && spec[i].is_ascii_digit() {
            p = p
                .saturating_mul(10)
                .saturating_add((spec[i] - b'0') as usize);
            i += 1;
        }
        prec = Some(p);
    }
    (flags, width, prec, spec.get(i).copied().unwrap_or(0))
}

/// Digits of `v` in `radix`, most significant first.
fn radix_digits(mut v: u64, radix: u32, upper: bool) -> Vec<u8> {
    if v == 0 {
        return vec![b'0'];
    }
    let mut buf = Vec::new();
    while v > 0 {
        let d = (v % radix as u64) as u8;
        buf.push(match d {
            0..=9 => b'0' + d,
            _ if upper => b'A' + d - 10,
            _ => b'a' + d - 10,
        });
        v /= radix as u64;
    }
    buf.reverse();
    buf
}

/// Assemble sign/prefix, zero padding and body, then apply width and the
/// buffer cap. `zero_ok` is false for `inf`/`nan`, which C never zero-pads.
fn assemble_padded(
    prefix: &[u8],
    body: &[u8],
    flags: PrintFlags,
    width: usize,
    limit: usize,
    zero_ok: bool,
) -> Vec<u8> {
    let pad = width.saturating_sub(prefix.len() + body.len());
    let zero_pad = flags.zero && !flags.minus && zero_ok;
    let mut out = Vec::new();
    if !flags.minus && !zero_pad {
        out.extend(std::iter::repeat_n(b' ', pad.min(limit)));
    }
    out.extend_from_slice(prefix);
    if zero_pad {
        out.extend(std::iter::repeat_n(b'0', pad.min(limit)));
    }
    out.extend_from_slice(body);
    if flags.minus {
        out.extend(std::iter::repeat_n(b' ', pad.min(limit)));
    }
    out.truncate(limit);
    out
}

/// `%d`, `%i`, `%u`, `%o`, `%x`, `%X` with C99 semantics.
fn printf_integer(
    flags: PrintFlags,
    width: usize,
    prec: Option<usize>,
    conv: u8,
    value: u64,
    limit: usize,
) -> Vec<u8> {
    let signed = matches!(conv, b'd' | b'i');
    let negative = signed && (value as i64) < 0;
    let magnitude = if negative {
        (value as i64).unsigned_abs()
    } else {
        value
    };
    let radix: u32 = match conv {
        b'o' => 8,
        b'x' | b'X' => 16,
        _ => 10,
    };
    let upper = conv == b'X';

    let mut digits: Vec<u8> = if magnitude == 0 && prec == Some(0) {
        Vec::new()
    } else {
        radix_digits(magnitude, radix, upper)
    };
    if flags.hash && conv == b'o' && digits.first() != Some(&b'0') {
        digits.insert(0, b'0');
    }

    let sign: &[u8] = if negative {
        b"-"
    } else if signed && flags.plus {
        b"+"
    } else if signed && flags.space {
        b" "
    } else {
        b""
    };
    let mut prefix = sign.to_vec();
    if flags.hash && magnitude != 0 {
        match conv {
            b'x' => prefix.extend_from_slice(b"0x"),
            b'X' => prefix.extend_from_slice(b"0X"),
            _ => {}
        }
    }

    let min_digits = prec.unwrap_or(0).min(limit);
    let mut body = Vec::new();
    body.extend(std::iter::repeat_n(
        b'0',
        min_digits.saturating_sub(digits.len()),
    ));
    body.extend_from_slice(&digits);

    // A precision disables the `0` flag for integer conversions.
    let zero_ok = prec.is_none();
    assemble_padded(&prefix, &body, flags, width, limit, zero_ok)
}

/// `%e`/`%E` body, with a two-digit minimum exponent like C.
fn format_e_style(abs: f64, p: usize, upper: bool, hash: bool) -> Vec<u8> {
    let sci = format!("{:.*e}", p, abs);
    let (mant, exp) = sci.split_once('e').unwrap_or((sci.as_str(), "0"));
    let e: i32 = exp.parse().unwrap_or(0);
    let mut out = mant.as_bytes().to_vec();
    if hash && p == 0 {
        out.push(b'.');
    }
    out.push(if upper { b'E' } else { b'e' });
    out.push(if e < 0 { b'-' } else { b'+' });
    let ea = e.unsigned_abs();
    if ea < 10 {
        out.push(b'0');
    }
    out.extend_from_slice(ea.to_string().as_bytes());
    out
}

/// Strip the trailing zeros `%g` removes without the `#` flag.
fn strip_g_zeros(s: &mut String) {
    if !s.contains('.') {
        return;
    }
    while s.ends_with('0') {
        s.pop();
    }
    if s.ends_with('.') {
        s.pop();
    }
}

/// Finite `%f`, `%e`, `%g` body for a non-negative value.
fn format_finite_float(conv: u8, abs: f64, prec: Option<usize>, hash: bool) -> Vec<u8> {
    let upper = matches!(conv, b'E' | b'G');
    match conv {
        b'f' | b'F' => {
            let p = prec.unwrap_or(6);
            let mut s = format!("{:.*}", p, abs);
            if hash && p == 0 {
                s.push('.');
            }
            s.into_bytes()
        }
        b'e' | b'E' => format_e_style(abs, prec.unwrap_or(6), upper, hash),
        _ => {
            let p = match prec {
                Some(0) => 1,
                Some(p) => p,
                None => 6,
            };
            let sci = format!("{:.*e}", p - 1, abs);
            let exp: i32 = sci
                .split_once('e')
                .and_then(|(_, e)| e.parse().ok())
                .unwrap_or(0);
            if exp >= -4 && exp < p as i32 {
                let decimals = (p as i32 - 1 - exp).max(0) as usize;
                let mut s = format!("{:.*}", decimals, abs);
                if !hash {
                    strip_g_zeros(&mut s);
                }
                s.into_bytes()
            } else {
                let mut s = format_e_style(abs, p - 1, upper, hash);
                if !hash {
                    // Strip zeros from the mantissa, keeping the exponent.
                    let split = s
                        .iter()
                        .position(|&b| b == b'e' || b == b'E')
                        .unwrap_or(s.len());
                    let mut mant = String::from_utf8_lossy(&s[..split]).into_owned();
                    strip_g_zeros(&mut mant);
                    let mut out = mant.into_bytes();
                    out.extend_from_slice(&s[split..]);
                    s = out;
                }
                s
            }
        }
    }
}

/// `%e`, `%E`, `%f`, `%g`, `%G` with C99 semantics.
fn printf_float(
    flags: PrintFlags,
    width: usize,
    prec: Option<usize>,
    conv: u8,
    value: f64,
    limit: usize,
) -> Vec<u8> {
    let upper = matches!(conv, b'E' | b'G');
    let negative = value.is_sign_negative();
    let abs = value.abs();
    let finite = abs.is_finite();
    let body = if abs.is_nan() {
        if upper {
            b"NAN".to_vec()
        } else {
            b"nan".to_vec()
        }
    } else if abs.is_infinite() {
        if upper {
            b"INF".to_vec()
        } else {
            b"inf".to_vec()
        }
    } else {
        format_finite_float(conv, abs, prec, flags.hash)
    };
    let sign: &[u8] = if negative {
        b"-"
    } else if flags.plus {
        b"+"
    } else if flags.space {
        b" "
    } else {
        b""
    };
    assemble_padded(sign, &body, flags, width, limit, finite)
}

/// `%s` with C99 width/precision semantics.
///
/// MSVC's `snprintf` (the reference this C++ builds against) also honours the
/// `0` flag for `%s`, which the C standard leaves undefined; the port keeps
/// that behaviour so `string.format("%05s", "ab")` stays "000ab".
fn printf_string(
    flags: PrintFlags,
    width: usize,
    prec: Option<usize>,
    s: &[u8],
    limit: usize,
) -> Vec<u8> {
    let body = match prec {
        Some(p) => &s[..s.len().min(p)],
        None => s,
    };
    let pad = width.saturating_sub(body.len());
    let pad_byte = if flags.zero { b'0' } else { b' ' };
    let mut out = Vec::new();
    if !flags.minus {
        out.extend(std::iter::repeat_n(pad_byte, pad.min(limit)));
    }
    out.extend_from_slice(body);
    if flags.minus {
        out.extend(std::iter::repeat_n(b' ', pad.min(limit)));
    }
    out.truncate(limit);
    out
}

/// `string.format`.
fn str_format(vm: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let fmt = require_string(vm, co, nargs, base, 0, "string.format")?;
    let mut out: Vec<u8> = Vec::new();
    let mut arg_idx = 1i32;
    let mut i = 0usize;

    while i < fmt.len() {
        if fmt[i] != b'%' {
            out.push(fmt[i]);
            i += 1;
            continue;
        }
        if i + 1 < fmt.len() && fmt[i + 1] == b'%' {
            out.push(b'%');
            i += 2;
            continue;
        }

        let spec_start = i;
        i += 1;
        while i < fmt.len() && matches!(fmt[i], b'-' | b'+' | b' ' | b'#' | b'0') {
            i += 1;
        }
        while i < fmt.len() && fmt[i].is_ascii_digit() {
            i += 1;
        }
        if i < fmt.len() && fmt[i] == b'.' {
            i += 1;
            while i < fmt.len() && fmt[i].is_ascii_digit() {
                i += 1;
            }
        }
        if i >= fmt.len() {
            return VM::new(vm).raise(Some(co), "invalid format string (unfinished specifier)", 1);
        }
        let conv = fmt[i];
        i += 1;
        let sub_fmt = &fmt[spec_start..i];

        if arg_idx >= nargs {
            return VM::new(vm).raise(Some(co), "missing argument to 'string.format'", 1);
        }
        let v = vm.co_get(co, base + arg_idx as usize);
        arg_idx += 1;
        let (flags, width, prec, _) = parse_printf_spec(sub_fmt);
        let width = width.unwrap_or(0);

        match conv {
            b'd' | b'i' => {
                let n = require_num_arg(vm, co, nargs, base, arg_idx - 1, "string.format")?;
                let text = printf_integer(flags, width, prec, b'd', to_i64_cast(n) as u64, 511);
                out.extend_from_slice(&text);
            }
            b'u' | b'o' | b'x' | b'X' => {
                let n = require_num_arg(vm, co, nargs, base, arg_idx - 1, "string.format")?;
                let text = printf_integer(flags, width, prec, conv, to_i64_cast(n) as u64, 511);
                out.extend_from_slice(&text);
            }
            b'e' | b'E' | b'f' | b'g' | b'G' => {
                let n = require_num_arg(vm, co, nargs, base, arg_idx - 1, "string.format")?;
                let text = printf_float(flags, width, prec, conv, n, 511);
                out.extend_from_slice(&text);
            }
            b'c' => {
                let n = require_num_arg(vm, co, nargs, base, arg_idx - 1, "string.format")?;
                out.push(to_i32_cast(n) as u8);
            }
            b'q' => {
                let q_str = require_string(vm, co, nargs, base, arg_idx - 1, "string.format")?;
                out.push(b'"');
                for &ch in &q_str {
                    if ch == b'"' || ch == b'\\' || ch == b'\n' {
                        out.push(b'\\');
                        out.push(ch);
                    } else if c_iscntrl(ch) {
                        out.extend_from_slice(format!("\\{:03}", ch as i32).as_bytes());
                    } else {
                        out.push(ch);
                    }
                }
                out.push(b'"');
            }
            b's' | b'*' => {
                let sv = VM::new(vm).value_to_string(co, v)?;
                if sub_fmt == b"%s" || sub_fmt == b"%*" {
                    out.extend_from_slice(&sv);
                } else {
                    // snprintf("%s", sv.c_str()) stops at an embedded NUL.
                    let cut = sv.iter().position(|&b| b == 0).unwrap_or(sv.len());
                    let text = printf_string(flags, width, prec, &sv[..cut], sv.len() + 255);
                    out.extend_from_slice(&text);
                }
            }
            _ => {
                let mut msg = b"invalid option '%".to_vec();
                msg.push(conv);
                msg.extend_from_slice(b"' to 'format'");
                return VM::new(vm).raise(Some(co), String::from_utf8_lossy(&msg).into_owned(), 1);
            }
        }
    }

    let key = vm.intern_string(&out);
    Ok(return_values(vm, co, &[Value::String(key)]))
}

// ============================================================================
// string.pack / string.unpack / string.packsize
// ============================================================================

/// Append `raw` in the selected byte order.
fn append_pack_bytes(out: &mut Vec<u8>, raw: &[u8], little_endian: bool) {
    if little_endian {
        out.extend_from_slice(raw);
    } else {
        out.extend(raw.iter().rev());
    }
}

fn str_pack(vm: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let fmt = require_string(vm, co, nargs, base, 0, "string.pack")?;
    let mut out: Vec<u8> = Vec::new();
    let mut arg_idx = 1i32;
    let mut little_endian = true;
    let mut i = 0usize;

    while i < fmt.len() {
        let c = fmt[i];
        match c {
            b' ' | b'=' | b'<' => {
                little_endian = true;
                i += 1;
                continue;
            }
            b'>' => {
                little_endian = false;
                i += 1;
                continue;
            }
            b'x' => {
                out.push(0);
                i += 1;
                continue;
            }
            _ => {}
        }
        match c {
            b'b' | b'B' => {
                let v = require_num_arg(vm, co, nargs, base, arg_idx, "string.pack")?;
                arg_idx += 1;
                out.push(to_i64_cast(v) as u8);
            }
            b'h' | b'H' => {
                let v = require_num_arg(vm, co, nargs, base, arg_idx, "string.pack")?;
                arg_idx += 1;
                let u = to_i64_cast(v) as u16;
                append_pack_bytes(&mut out, &u.to_le_bytes(), little_endian);
            }
            b'i' | b'I' | b'l' | b'L' => {
                let mut width = 4usize;
                if i + 1 < fmt.len() && fmt[i + 1].is_ascii_digit() {
                    i += 1;
                    width = (fmt[i] - b'0') as usize;
                }
                let v = require_num_arg(vm, co, nargs, base, arg_idx, "string.pack")?;
                arg_idx += 1;
                let iv = to_i64_cast(v);
                // The C++ appends min(width, 8) of the eight bytes.
                append_pack_bytes(&mut out, &iv.to_le_bytes()[..width.min(8)], little_endian);
            }
            b'j' | b'J' | b'T' => {
                let v = require_num_arg(vm, co, nargs, base, arg_idx, "string.pack")?;
                arg_idx += 1;
                let iv = to_i64_cast(v);
                append_pack_bytes(&mut out, &iv.to_le_bytes(), little_endian);
            }
            b'f' => {
                let v = require_num_arg(vm, co, nargs, base, arg_idx, "string.pack")?;
                arg_idx += 1;
                let fv = v as f32;
                append_pack_bytes(&mut out, &fv.to_le_bytes(), little_endian);
            }
            b'd' | b'n' => {
                let v = require_num_arg(vm, co, nargs, base, arg_idx, "string.pack")?;
                arg_idx += 1;
                append_pack_bytes(&mut out, &v.to_le_bytes(), little_endian);
            }
            b'z' => {
                let sv = require_string(vm, co, nargs, base, arg_idx, "string.pack")?;
                arg_idx += 1;
                out.extend_from_slice(&sv);
                out.push(0);
            }
            b'c' => {
                let mut flen = 0usize;
                while i + 1 < fmt.len() && fmt[i + 1].is_ascii_digit() {
                    i += 1;
                    flen = flen * 10 + (fmt[i] - b'0') as usize;
                }
                let sv = require_string(vm, co, nargs, base, arg_idx, "string.pack")?;
                arg_idx += 1;
                if sv.len() >= flen {
                    out.extend_from_slice(&sv[..flen]);
                } else {
                    out.extend_from_slice(&sv);
                    out.extend(std::iter::repeat_n(b'\0', flen - sv.len()));
                }
            }
            b's' => {
                let mut len_bytes = 4usize;
                if i + 1 < fmt.len() && fmt[i + 1].is_ascii_digit() {
                    i += 1;
                    len_bytes = (fmt[i] - b'0') as usize;
                }
                let sv = require_string(vm, co, nargs, base, arg_idx, "string.pack")?;
                arg_idx += 1;
                let sl = sv.len() as u64;
                let raw = sl.to_le_bytes();
                append_pack_bytes(&mut out, &raw[..len_bytes.min(8)], little_endian);
                out.extend_from_slice(&sv);
            }
            _ => {
                let mut msg = b"invalid format option '".to_vec();
                msg.push(c);
                msg.extend_from_slice(b"' in string.pack");
                return VM::new(vm).raise(Some(co), String::from_utf8_lossy(&msg).into_owned(), 1);
            }
        }
        i += 1;
    }

    let key = vm.intern_string(&out);
    Ok(return_values(vm, co, &[Value::String(key)]))
}

/// Copy `dst.len()` bytes out of `data` at `offset` in the selected order.
fn read_pack_bytes(
    vm: &mut VMState,
    co: GcRef,
    data: &[u8],
    offset: &mut usize,
    little_endian: bool,
    dst: &mut [u8],
) -> Result<(), VmSignal> {
    let n = dst.len();
    if *offset + n > data.len() {
        return VM::new(vm).raise(Some(co), "data string too short in 'string.unpack'", 1);
    }
    if little_endian {
        dst.copy_from_slice(&data[*offset..*offset + n]);
    } else {
        for k in 0..n {
            dst[k] = data[*offset + n - 1 - k];
        }
    }
    *offset += n;
    Ok(())
}

/// Parse an optional width digit sequence for `string.unpack`.
fn parse_int_width(
    vm: &mut VMState,
    co: GcRef,
    fmt: &[u8],
    index: usize,
    default_width: usize,
    max_width: usize,
) -> Result<(usize, usize), VmSignal> {
    let mut width = 0usize;
    let mut has_digits = false;
    let mut next = index + 1;
    while next < fmt.len() && fmt[next].is_ascii_digit() {
        has_digits = true;
        if width <= 1000 {
            width = width * 10 + (fmt[next] - b'0') as usize;
        }
        next += 1;
    }
    if !has_digits {
        return Ok((default_width, index));
    }
    if width == 0 || width > max_width {
        return VM::new(vm).raise(
            Some(co),
            "integral size out of limits [1,8] in string.unpack",
            1,
        );
    }
    Ok((width, next - 1))
}

fn str_unpack(vm: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let fmt = require_string(vm, co, nargs, base, 0, "string.unpack")?;
    let data = require_string(vm, co, nargs, base, 1, "string.unpack")?;
    let pos_arg = if nargs >= 3 && !vm.co_get(co, base + 2).is_nil() {
        require_num_arg(vm, co, nargs, base, 2, "string.unpack")? as i64
    } else {
        1
    };
    let rel = relative_string_pos(pos_arg, data.len());
    if rel < 1 || (rel - 1) as u64 > data.len() as u64 {
        return VM::new(vm).raise(
            Some(co),
            "initial position out of string in 'string.unpack'",
            1,
        );
    }
    let mut offset = (rel - 1) as usize;
    let mut little_endian = true;
    let mut results: Vec<Value> = Vec::new();
    let mut i = 0usize;

    while i < fmt.len() {
        let c = fmt[i];
        match c {
            b' ' | b'=' | b'<' => {
                little_endian = true;
                i += 1;
                continue;
            }
            b'>' => {
                little_endian = false;
                i += 1;
                continue;
            }
            b'x' => {
                if offset + 1 > data.len() {
                    return VM::new(vm).raise(Some(co), "data string too short", 1);
                }
                offset += 1;
                i += 1;
                continue;
            }
            _ => {}
        }

        match c {
            b'b' => {
                let mut buf = [0u8; 1];
                read_pack_bytes(vm, co, &data, &mut offset, little_endian, &mut buf)?;
                results.push(Value::Number((buf[0] as i8) as f64));
            }
            b'B' => {
                let mut buf = [0u8; 1];
                read_pack_bytes(vm, co, &data, &mut offset, little_endian, &mut buf)?;
                results.push(Value::Number(buf[0] as f64));
            }
            b'h' => {
                let mut buf = [0u8; 2];
                read_pack_bytes(vm, co, &data, &mut offset, little_endian, &mut buf)?;
                results.push(Value::Number(i16::from_le_bytes(buf) as f64));
            }
            b'H' => {
                let mut buf = [0u8; 2];
                read_pack_bytes(vm, co, &data, &mut offset, little_endian, &mut buf)?;
                results.push(Value::Number(u16::from_le_bytes(buf) as f64));
            }
            b'i' | b'l' => {
                let (w, next_i) = parse_int_width(vm, co, &fmt, i, 4, 8)?;
                i = next_i;
                let mut buf = [0u8; 8];
                read_pack_bytes(vm, co, &data, &mut offset, little_endian, &mut buf[..w])?;
                if w < 8 && (buf[w - 1] & 0x80) != 0 {
                    for slot in buf.iter_mut().skip(w) {
                        *slot = 0xff;
                    }
                }
                results.push(Value::Number(i64::from_le_bytes(buf) as f64));
            }
            b'I' | b'L' => {
                let (w, next_i) = parse_int_width(vm, co, &fmt, i, 4, 8)?;
                i = next_i;
                let mut buf = [0u8; 8];
                read_pack_bytes(vm, co, &data, &mut offset, little_endian, &mut buf[..w])?;
                results.push(Value::Number(u64::from_le_bytes(buf) as f64));
            }
            b'j' => {
                let mut buf = [0u8; 8];
                read_pack_bytes(vm, co, &data, &mut offset, little_endian, &mut buf)?;
                results.push(Value::Number(i64::from_le_bytes(buf) as f64));
            }
            b'J' | b'T' => {
                let mut buf = [0u8; 8];
                read_pack_bytes(vm, co, &data, &mut offset, little_endian, &mut buf)?;
                results.push(Value::Number(u64::from_le_bytes(buf) as f64));
            }
            b'f' => {
                let mut buf = [0u8; 4];
                read_pack_bytes(vm, co, &data, &mut offset, little_endian, &mut buf)?;
                results.push(Value::Number(f32::from_le_bytes(buf) as f64));
            }
            b'd' | b'n' => {
                let mut buf = [0u8; 8];
                read_pack_bytes(vm, co, &data, &mut offset, little_endian, &mut buf)?;
                results.push(Value::Number(f64::from_le_bytes(buf)));
            }
            b'z' => {
                let nul_pos = data[offset..].iter().position(|&b| b == 0);
                let Some(nul_pos) = nul_pos else {
                    return VM::new(vm).raise(Some(co), "unfinished string for format 'z'", 1);
                };
                let nul_pos = offset + nul_pos;
                let key = vm.intern_string(&data[offset..nul_pos]);
                offset = nul_pos + 1;
                results.push(Value::String(key));
            }
            b'c' => {
                let mut flen = 0usize;
                while i + 1 < fmt.len() && fmt[i + 1].is_ascii_digit() {
                    i += 1;
                    flen = flen * 10 + (fmt[i] - b'0') as usize;
                }
                if offset + flen > data.len() {
                    return VM::new(vm).raise(Some(co), "data string too short", 1);
                }
                let key = vm.intern_string(&data[offset..offset + flen]);
                offset += flen;
                results.push(Value::String(key));
            }
            b's' => {
                let (len_bytes, next_i) = parse_int_width(vm, co, &fmt, i, 4, 8)?;
                i = next_i;
                let mut lbuf = [0u8; 8];
                read_pack_bytes(
                    vm,
                    co,
                    &data,
                    &mut offset,
                    little_endian,
                    &mut lbuf[..len_bytes],
                )?;
                let sl = u64::from_le_bytes(lbuf);
                if sl > (data.len() - offset) as u64 {
                    return VM::new(vm).raise(Some(co), "data string too short", 1);
                }
                let sl = sl as usize;
                let key = vm.intern_string(&data[offset..offset + sl]);
                offset += sl;
                results.push(Value::String(key));
            }
            _ => {
                let mut msg = b"invalid format option '".to_vec();
                msg.push(c);
                msg.extend_from_slice(b"' in string.unpack");
                return VM::new(vm).raise(Some(co), String::from_utf8_lossy(&msg).into_owned(), 1);
            }
        }
        i += 1;
    }

    results.push(Value::Number((offset + 1) as f64));
    Ok(return_values(vm, co, &results))
}

fn str_packsize(vm: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let fmt = require_string(vm, co, nargs, base, 0, "string.packsize")?;
    let mut total = 0usize;
    let mut i = 0usize;
    while i < fmt.len() {
        let c = fmt[i];
        match c {
            b' ' | b'=' | b'<' | b'>' => {}
            b'b' | b'B' | b'x' => total += 1,
            b'h' | b'H' => total += 2,
            b'f' => total += 4,
            b'd' | b'n' | b'j' | b'J' | b'T' => total += 8,
            b'i' | b'I' | b'l' | b'L' => {
                let mut w = 4usize;
                if i + 1 < fmt.len() && fmt[i + 1].is_ascii_digit() {
                    i += 1;
                    w = (fmt[i] - b'0') as usize;
                }
                total += w;
            }
            b'c' => {
                let mut flen = 0usize;
                while i + 1 < fmt.len() && fmt[i + 1].is_ascii_digit() {
                    i += 1;
                    flen = flen * 10 + (fmt[i] - b'0') as usize;
                }
                total += flen;
            }
            _ => {
                return VM::new(vm).raise(
                    Some(co),
                    "variable-length format in 'string.packsize'",
                    1,
                )
            }
        }
        i += 1;
    }
    Ok(return_values(vm, co, &[Value::Number(total as f64)]))
}

// ============================================================================
// bit32 library
// ============================================================================

fn bit_bnot(vm: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let x = to_uint32(require_num_arg(vm, co, nargs, base, 0, "bit32.bnot")?);
    Ok(return_values(vm, co, &[Value::Number((!x) as f64)]))
}

fn bit_band(vm: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let mut r = 0xFFFF_FFFFu32;
    for i in 0..nargs {
        r &= to_uint32(require_num_arg(vm, co, nargs, base, i, "bit32.band")?);
    }
    Ok(return_values(vm, co, &[Value::Number(r as f64)]))
}

fn bit_bor(vm: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let mut r = 0u32;
    for i in 0..nargs {
        r |= to_uint32(require_num_arg(vm, co, nargs, base, i, "bit32.bor")?);
    }
    Ok(return_values(vm, co, &[Value::Number(r as f64)]))
}

fn bit_bxor(vm: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let mut r = 0u32;
    for i in 0..nargs {
        r ^= to_uint32(require_num_arg(vm, co, nargs, base, i, "bit32.bxor")?);
    }
    Ok(return_values(vm, co, &[Value::Number(r as f64)]))
}

fn bit_btest(vm: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let mut r = 0xFFFF_FFFFu32;
    for i in 0..nargs {
        r &= to_uint32(require_num_arg(vm, co, nargs, base, i, "bit32.btest")?);
    }
    Ok(return_values(vm, co, &[Value::Boolean(r != 0)]))
}

fn bit_lshift(vm: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let x = to_uint32(require_num_arg(vm, co, nargs, base, 0, "bit32.lshift")?);
    let disp = to_i32_cast(require_num_arg(vm, co, nargs, base, 1, "bit32.lshift")?);
    let r = if disp >= 32 || disp <= -32 {
        0
    } else if disp >= 0 {
        x << disp
    } else {
        x >> (-disp)
    };
    Ok(return_values(vm, co, &[Value::Number(r as f64)]))
}

fn bit_rshift(vm: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let x = to_uint32(require_num_arg(vm, co, nargs, base, 0, "bit32.rshift")?);
    let disp = to_i32_cast(require_num_arg(vm, co, nargs, base, 1, "bit32.rshift")?);
    let r = if disp >= 32 || disp <= -32 {
        0
    } else if disp >= 0 {
        x >> disp
    } else {
        x << (-disp)
    };
    Ok(return_values(vm, co, &[Value::Number(r as f64)]))
}

fn bit_arshift(vm: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let x = to_uint32(require_num_arg(vm, co, nargs, base, 0, "bit32.arshift")?);
    let disp = to_i32_cast(require_num_arg(vm, co, nargs, base, 1, "bit32.arshift")?);
    let r = if disp < 0 {
        if -disp >= 32 {
            0
        } else {
            x << (-disp)
        }
    } else if disp >= 32 {
        if x & 0x8000_0000 != 0 {
            0xFFFF_FFFF
        } else {
            0
        }
    } else {
        ((x as i32) >> disp) as u32
    };
    Ok(return_values(vm, co, &[Value::Number(r as f64)]))
}

fn bit_lrotate(vm: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let x = to_uint32(require_num_arg(vm, co, nargs, base, 0, "bit32.lrotate")?);
    let d = to_i32_cast(require_num_arg(vm, co, nargs, base, 1, "bit32.lrotate")?) as u32 & 31;
    let r = x.rotate_left(d);
    Ok(return_values(vm, co, &[Value::Number(r as f64)]))
}

fn bit_rrotate(vm: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let x = to_uint32(require_num_arg(vm, co, nargs, base, 0, "bit32.rrotate")?);
    let d = to_i32_cast(require_num_arg(vm, co, nargs, base, 1, "bit32.rrotate")?) as u32 & 31;
    let r = x.rotate_right(d);
    Ok(return_values(vm, co, &[Value::Number(r as f64)]))
}

fn bit_extract(vm: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let n = to_uint32(require_num_arg(vm, co, nargs, base, 0, "bit32.extract")?);
    let field = to_i32_cast(require_num_arg(vm, co, nargs, base, 1, "bit32.extract")?);
    let width = if nargs >= 3 && !vm.co_get(co, base + 2).is_nil() {
        to_i32_cast(require_num_arg(vm, co, nargs, base, 2, "bit32.extract")?)
    } else {
        1
    };
    if field < 0 || width <= 0 || width > 32 || field > 32 - width {
        return VM::new(vm).raise(Some(co), "bit32.extract field/width out of range", 1);
    }
    let mask = if width == 32 {
        0xFFFF_FFFFu32
    } else {
        (1u32 << width) - 1
    };
    let r = (n >> field) & mask;
    Ok(return_values(vm, co, &[Value::Number(r as f64)]))
}

fn bit_replace(vm: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let n = to_uint32(require_num_arg(vm, co, nargs, base, 0, "bit32.replace")?);
    let v = to_uint32(require_num_arg(vm, co, nargs, base, 1, "bit32.replace")?);
    let field = to_i32_cast(require_num_arg(vm, co, nargs, base, 2, "bit32.replace")?);
    let width = if nargs >= 4 && !vm.co_get(co, base + 3).is_nil() {
        to_i32_cast(require_num_arg(vm, co, nargs, base, 3, "bit32.replace")?)
    } else {
        1
    };
    if field < 0 || width <= 0 || width > 32 || field > 32 - width {
        return VM::new(vm).raise(Some(co), "bit32.replace field/width out of range", 1);
    }
    let mask = if width == 32 {
        0xFFFF_FFFFu32
    } else {
        (1u32 << width) - 1
    };
    let shifted = mask << field;
    let r = (n & !shifted) | ((v & mask) << field);
    Ok(return_values(vm, co, &[Value::Number(r as f64)]))
}

fn bit_countlz(vm: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let x = to_uint32(require_num_arg(vm, co, nargs, base, 0, "bit32.countlz")?);
    let mut cnt = 0;
    for b in (0..32).rev() {
        if (x & (1u32 << b)) != 0 {
            break;
        }
        cnt += 1;
    }
    Ok(return_values(vm, co, &[Value::Number(cnt as f64)]))
}

fn bit_countrz(vm: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let x = to_uint32(require_num_arg(vm, co, nargs, base, 0, "bit32.countrz")?);
    let mut cnt = 0;
    for b in 0..32 {
        if (x & (1u32 << b)) != 0 {
            break;
        }
        cnt += 1;
    }
    Ok(return_values(vm, co, &[Value::Number(cnt as f64)]))
}

fn bit_byteswap(vm: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let x = to_uint32(require_num_arg(vm, co, nargs, base, 0, "bit32.byteswap")?);
    let r = ((x & 0x0000_00FF) << 24)
        | ((x & 0x0000_FF00) << 8)
        | ((x & 0x00FF_0000) >> 8)
        | ((x & 0xFF00_0000) >> 24);
    Ok(return_values(vm, co, &[Value::Number(r as f64)]))
}

// ============================================================================
// utf8 library
// ============================================================================

/// Pattern matching one well-formed UTF-8 sequence.
const UTF8_CHAR_PATTERN: &[u8] = b"[\x00-\x7F\xC2-\xF4][\x80-\xBF]*";

/// Decode one UTF-8 sequence at `pos`, mirroring the C++ `decodeUtf8One`.
fn decode_utf8_one(s: &[u8], pos: usize) -> Option<(u32, usize)> {
    let c0 = *s.get(pos)?;
    if c0 < 0x80 {
        return Some((c0 as u32, pos + 1));
    }
    if (c0 & 0xE0) == 0xC0 {
        let c1 = *s.get(pos + 1)?;
        if (c1 & 0xC0) != 0x80 {
            return None;
        }
        let cp = ((c0 as u32 & 0x1F) << 6) | (c1 as u32 & 0x3F);
        if cp < 0x80 {
            return None;
        }
        return Some((cp, pos + 2));
    }
    if (c0 & 0xF0) == 0xE0 {
        let c1 = *s.get(pos + 1)?;
        let c2 = *s.get(pos + 2)?;
        if (c1 & 0xC0) != 0x80 || (c2 & 0xC0) != 0x80 {
            return None;
        }
        let cp = ((c0 as u32 & 0x0F) << 12) | ((c1 as u32 & 0x3F) << 6) | (c2 as u32 & 0x3F);
        if cp < 0x800 || (0xD800..=0xDFFF).contains(&cp) {
            return None;
        }
        return Some((cp, pos + 3));
    }
    if (c0 & 0xF8) == 0xF0 {
        let c1 = *s.get(pos + 1)?;
        let c2 = *s.get(pos + 2)?;
        let c3 = *s.get(pos + 3)?;
        if (c1 & 0xC0) != 0x80 || (c2 & 0xC0) != 0x80 || (c3 & 0xC0) != 0x80 {
            return None;
        }
        let cp = ((c0 as u32 & 0x07) << 18)
            | ((c1 as u32 & 0x3F) << 12)
            | ((c2 as u32 & 0x3F) << 6)
            | (c3 as u32 & 0x3F);
        if !(0x10000..=0x10FFFF).contains(&cp) {
            return None;
        }
        return Some((cp, pos + 4));
    }
    None
}

fn utf8_char(vm: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let mut out: Vec<u8> = Vec::new();
    for i in 0..nargs {
        let d = require_num_arg(vm, co, nargs, base, i, "utf8.char")?;
        if d < 0.0 || d > 0x10FFFF as f64 {
            return VM::new(vm).raise(
                Some(co),
                "bad argument to 'utf8.char' (value out of range)",
                1,
            );
        }
        let cp = d as u32;
        if cp <= 0x7F {
            out.push(cp as u8);
        } else if cp <= 0x7FF {
            out.push(0xC0 | (cp >> 6) as u8);
            out.push(0x80 | (cp & 0x3F) as u8);
        } else if cp <= 0xFFFF {
            out.push(0xE0 | (cp >> 12) as u8);
            out.push(0x80 | ((cp >> 6) & 0x3F) as u8);
            out.push(0x80 | (cp & 0x3F) as u8);
        } else {
            out.push(0xF0 | (cp >> 18) as u8);
            out.push(0x80 | ((cp >> 12) & 0x3F) as u8);
            out.push(0x80 | ((cp >> 6) & 0x3F) as u8);
            out.push(0x80 | (cp & 0x3F) as u8);
        }
    }
    let key = vm.intern_string(&out);
    Ok(return_values(vm, co, &[Value::String(key)]))
}

fn utf8_len(vm: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let s = require_string(vm, co, nargs, base, 0, "utf8.len")?;
    let i = if nargs >= 2 && !vm.co_get(co, base + 1).is_nil() {
        require_num_arg(vm, co, nargs, base, 1, "utf8.len")? as i64
    } else {
        1
    };
    let j = if nargs >= 3 && !vm.co_get(co, base + 2).is_nil() {
        require_num_arg(vm, co, nargs, base, 2, "utf8.len")? as i64
    } else {
        s.len() as i64
    };
    let start = relative_string_pos(i, s.len());
    let end = relative_string_pos(j, s.len());
    if start < 1 || start > s.len() as i64 + 1 {
        return VM::new(vm).raise(
            Some(co),
            "bad argument #2 to 'utf8.len' (initial position out of string)",
            1,
        );
    }
    if end > s.len() as i64 {
        return VM::new(vm).raise(
            Some(co),
            "bad argument #3 to 'utf8.len' (final position out of string)",
            1,
        );
    }
    let mut pos = (start - 1) as usize;
    let end = end as usize;
    let mut count = 0usize;
    while pos < end {
        match decode_utf8_one(&s, pos) {
            Some((_cp, nxt)) => {
                pos = nxt;
                count += 1;
            }
            None => {
                return Ok(return_values(
                    vm,
                    co,
                    &[Value::Nil, Value::Number((pos + 1) as f64)],
                ))
            }
        }
    }
    Ok(return_values(vm, co, &[Value::Number(count as f64)]))
}

fn utf8_codepoint(vm: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let s = require_string(vm, co, nargs, base, 0, "utf8.codepoint")?;
    let i = if nargs >= 2 && !vm.co_get(co, base + 1).is_nil() {
        require_num_arg(vm, co, nargs, base, 1, "utf8.codepoint")? as i64
    } else {
        1
    };
    let j = if nargs >= 3 && !vm.co_get(co, base + 2).is_nil() {
        require_num_arg(vm, co, nargs, base, 2, "utf8.codepoint")? as i64
    } else {
        i
    };
    let start = relative_string_pos(i, s.len());
    let end = relative_string_pos(j, s.len());
    if start < 1 {
        return VM::new(vm).raise(Some(co), "out of range in 'utf8.codepoint'", 1);
    }
    if end > s.len() as i64 {
        return VM::new(vm).raise(Some(co), "out of range in 'utf8.codepoint'", 1);
    }
    if start > end {
        return Ok(0);
    }
    let mut pos = (start - 1) as usize;
    let end = end as usize;
    let mut out: Vec<Value> = Vec::new();
    while pos < end {
        match decode_utf8_one(&s, pos) {
            Some((cp, nxt)) => {
                out.push(Value::Number(cp as f64));
                pos = nxt;
            }
            None => return VM::new(vm).raise(Some(co), "invalid UTF-8 code", 1),
        }
    }
    Ok(return_values(vm, co, &out))
}

fn utf8_codes(vm: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let s = require_string(vm, co, nargs, base, 0, "utf8.codes")?;
    let first_arg = vm.co_get(co, base);
    let cur = Rc::new(RefCell::new(0usize));
    let shared = Rc::clone(&cur);
    let iter = vm.new_native(
        "utf8_codes_iter",
        NativeFunc::Dynamic(Rc::new(
            move |st: &mut VMState, caller_co: GcRef, _nargs: i32, _base: usize| {
                utf8_codes_iter(st, caller_co, &s, &shared)
            },
        )),
    );
    Ok(return_values(
        vm,
        co,
        &[Value::Native(iter), first_arg, Value::Number(0.0)],
    ))
}

fn utf8_codes_iter(
    vm: &mut VMState,
    co: GcRef,
    s: &[u8],
    cur: &Rc<RefCell<usize>>,
) -> NativeResult {
    let start_pos = *cur.borrow();
    if start_pos >= s.len() {
        return Ok(0);
    }
    match decode_utf8_one(s, start_pos) {
        Some((cp, nxt)) => {
            *cur.borrow_mut() = nxt;
            Ok(return_values(
                vm,
                co,
                &[
                    Value::Number((start_pos + 1) as f64),
                    Value::Number(cp as f64),
                ],
            ))
        }
        None => VM::new(vm).raise(Some(co), "invalid UTF-8 code", 1),
    }
}

fn utf8_offset(vm: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let s = require_string(vm, co, nargs, base, 0, "utf8.offset")?;
    let n = require_num_arg(vm, co, nargs, base, 1, "utf8.offset")? as i64;
    let i = if nargs >= 3 && !vm.co_get(co, base + 2).is_nil() {
        require_num_arg(vm, co, nargs, base, 2, "utf8.offset")? as i64
    } else if n >= 0 {
        1
    } else {
        s.len() as i64 + 1
    };
    let mut pos = relative_string_pos(i, s.len()) - 1;
    if pos < 0 || pos > s.len() as i64 {
        return VM::new(vm).raise(Some(co), "position out of bounds in 'utf8.offset'", 1);
    }
    let is_cont =
        |p: i64| -> bool { p >= 0 && p < s.len() as i64 && (s[p as usize] & 0xC0) == 0x80 };
    let mut n = n;
    if n == 0 {
        while pos > 0 && is_cont(pos) {
            pos -= 1;
        }
        return Ok(return_values(vm, co, &[Value::Number((pos + 1) as f64)]));
    }
    if is_cont(pos) {
        return VM::new(vm).raise(Some(co), "initial position is a continuation byte", 1);
    }
    if n < 0 {
        while n < 0 && pos > 0 {
            loop {
                pos -= 1;
                if !(pos > 0 && is_cont(pos)) {
                    break;
                }
            }
            n += 1;
        }
    } else {
        n -= 1;
        while n > 0 && pos < s.len() as i64 {
            loop {
                pos += 1;
                if !is_cont(pos) {
                    break;
                }
            }
            n -= 1;
        }
    }
    if n == 0 {
        return Ok(return_values(vm, co, &[Value::Number((pos + 1) as f64)]));
    }
    Ok(return_values(vm, co, &[Value::Nil]))
}

// ============================================================================
// os library
// ============================================================================

/// Broken-down time, mirroring `std::tm` (month and weekday zero-based).
#[derive(Clone, Copy, Debug, Default)]
struct Tm {
    sec: i32,
    min: i32,
    hour: i32,
    mday: i32,
    mon: i32,
    year: i32,
    wday: i32,
    yday: i32,
    isdst: i32,
}

/// Days since 1970-01-01 for a civil date (Howard Hinnant's algorithm).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u64;
    let mp = if m > 2 { m - 3 } else { m + 9 } as u64;
    let doy = (153 * mp + 2) / 5 + d as u64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe as i64 - 719_468
}

/// Civil date from days since 1970-01-01.
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// Seconds since the epoch as UTC, from a broken-down time.
fn timegm(tm: &Tm) -> i64 {
    // `Tm.year` counts years since 1900, like `std::tm`.
    let total_months = (tm.year as i64 + 1900) * 12 + tm.mon as i64;
    let y = total_months.div_euclid(12);
    let m = total_months.rem_euclid(12) + 1;
    let days = days_from_civil(y, m, 1) + (tm.mday as i64 - 1);
    days * 86_400 + tm.hour as i64 * 3600 + tm.min as i64 * 60 + tm.sec as i64
}

/// UTC broken-down time for `t`.
fn gmtime(t: i64) -> Tm {
    let days = t.div_euclid(86_400);
    let secs = t.rem_euclid(86_400);
    let (y, m, d) = civil_from_days(days);
    Tm {
        sec: (secs % 60) as i32,
        min: ((secs % 3600) / 60) as i32,
        hour: (secs / 3600) as i32,
        mday: d as i32,
        mon: m as i32 - 1,
        // `std::tm` counts years since 1900.
        year: (y - 1900) as i32,
        wday: (days + 4).rem_euclid(7) as i32,
        yday: (days - days_from_civil(y, 1, 1)) as i32,
        isdst: 0,
    }
}

/// Seconds east of UTC for the local zone at instant `t`.
///
/// The C++ code calls `localtime_s`/`mktime`, which consult the OS timezone
/// database. This port uses `chrono`'s `Local`, which does the same through
/// the platform's own timezone API, including DST.
fn local_offset(t: i64) -> i64 {
    offset_at(t).0
}

/// Offset east of UTC and DST flag at instant `t`.
fn offset_at(t: i64) -> (i64, bool) {
    let offset = raw_offset(t);
    (offset, is_dst(t, offset))
}

/// Offset east of UTC at instant `t`, from the platform timezone data.
fn raw_offset(t: i64) -> i64 {
    use chrono::{Local, LocalResult, TimeZone};
    match Local.timestamp_opt(t, 0) {
        LocalResult::Single(dt) | LocalResult::Ambiguous(dt, _) => {
            dt.offset().local_minus_utc() as i64
        }
        LocalResult::None => 0,
    }
}

/// Whether `offset` is the daylight-saving offset at `t`.
///
/// The platform exposes the offset but not the DST flag through chrono, so
/// compare against January and July of the same year: when they differ, the
/// larger offset is the daylight one. Zones with negative DST (Ireland) or
/// off-season transitions (Morocco) are reported by the seasonal rule, which
/// is the best a zone-name-free API can do.
fn is_dst(t: i64, offset: i64) -> bool {
    let year = gmtime(t).year as i64 + 1900;
    let jan1 = timegm(&Tm {
        year: (year - 1900) as i32,
        mon: 0,
        mday: 1,
        ..Tm::default()
    });
    let jul1 = timegm(&Tm {
        year: (year - 1900) as i32,
        mon: 6,
        mday: 1,
        ..Tm::default()
    });
    let (jan, jul) = (raw_offset(jan1), raw_offset(jul1));
    jan != jul && offset == jan.max(jul)
}

/// Local broken-down time for `t`.
fn localtime(t: i64) -> Tm {
    let (off, dst) = offset_at(t);
    let mut tm = gmtime(t + off);
    tm.isdst = i32::from(dst);
    tm
}

/// Local time to epoch seconds, mirroring `mktime` (fields are normalized and
/// the offset is re-checked once across a DST boundary).
fn mktime(tm: &Tm) -> i64 {
    let local = timegm(tm);
    let off = local_offset(local);
    let mut t = local - off;
    let off2 = local_offset(t);
    if off2 != off {
        t = local - off2;
    }
    t
}

/// Current wall clock as seconds since the epoch.
fn now_unix() -> i64 {
    match std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH) {
        Ok(d) => d.as_secs() as i64,
        Err(e) => -(e.duration().as_secs() as i64),
    }
}

/// Zone label for `%Z`.
fn tz_label(offset: i64) -> String {
    if let Ok(tz) = std::env::var("TZ") {
        let name: String = tz
            .trim_start_matches('<')
            .chars()
            .take_while(|c| c.is_ascii_alphabetic())
            .collect();
        if !name.is_empty() {
            return name.to_ascii_uppercase();
        }
    }
    if offset == 0 {
        "UTC".to_string()
    } else {
        String::new()
    }
}

const WEEKDAY_SHORT: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
const WEEKDAY_LONG: [&str; 7] = [
    "Sunday",
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
];
const MONTH_SHORT: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];
const MONTH_LONG: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

/// C `strftime` in the "C" locale over a `Tm`.
fn strftime(fmt: &[u8], tm: &Tm, zone: &str) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::new();
    let wday = tm.wday.rem_euclid(7) as usize;
    let mon = tm.mon.rem_euclid(12) as usize;
    let push_num = |out: &mut Vec<u8>, v: i64, width: usize| {
        out.extend_from_slice(format!("{:0width$}", v, width = width).as_bytes());
    };
    let mut i = 0usize;
    while i < fmt.len() {
        if fmt[i] != b'%' {
            out.push(fmt[i]);
            i += 1;
            continue;
        }
        i += 1;
        if i >= fmt.len() {
            out.push(b'%');
            break;
        }
        let spec = fmt[i];
        i += 1;
        match spec {
            b'a' => out.extend_from_slice(WEEKDAY_SHORT[wday].as_bytes()),
            b'A' => out.extend_from_slice(WEEKDAY_LONG[wday].as_bytes()),
            b'b' | b'h' => out.extend_from_slice(MONTH_SHORT[mon].as_bytes()),
            b'B' => out.extend_from_slice(MONTH_LONG[mon].as_bytes()),
            b'c' => out.extend_from_slice(strftime(b"%a %b %e %H:%M:%S %Y", tm, zone).as_slice()),
            b'C' => push_num(&mut out, (tm.year as i64 + 1900).div_euclid(100), 2),
            b'd' => push_num(&mut out, tm.mday as i64, 2),
            b'D' => out.extend_from_slice(strftime(b"%m/%d/%y", tm, zone).as_slice()),
            b'e' => out.extend_from_slice(format!("{:2}", tm.mday).as_bytes()),
            b'F' => out.extend_from_slice(strftime(b"%Y-%m-%d", tm, zone).as_slice()),
            b'H' => push_num(&mut out, tm.hour as i64, 2),
            b'I' => {
                let h12 = match tm.hour % 12 {
                    0 => 12,
                    h => h,
                };
                push_num(&mut out, h12 as i64, 2)
            }
            b'j' => push_num(&mut out, tm.yday as i64 + 1, 3),
            b'm' => push_num(&mut out, tm.mon as i64 + 1, 2),
            b'M' => push_num(&mut out, tm.min as i64, 2),
            b'n' => out.push(b'\n'),
            b'p' => out.extend_from_slice(if tm.hour < 12 { b"AM" } else { b"PM" }),
            b'r' => out.extend_from_slice(strftime(b"%I:%M:%S %p", tm, zone).as_slice()),
            b'R' => out.extend_from_slice(strftime(b"%H:%M", tm, zone).as_slice()),
            b'S' => push_num(&mut out, tm.sec as i64, 2),
            b't' => out.push(b'\t'),
            b'T' => out.extend_from_slice(strftime(b"%H:%M:%S", tm, zone).as_slice()),
            b'u' => push_num(&mut out, if tm.wday == 0 { 7 } else { tm.wday } as i64, 1),
            b'U' => push_num(&mut out, ((tm.yday + 7 - tm.wday) / 7) as i64, 2),
            b'V' => push_num(&mut out, iso_week(tm) as i64, 2),
            b'w' => push_num(&mut out, tm.wday as i64, 1),
            b'W' => push_num(
                &mut out,
                ((tm.yday + 7 - ((tm.wday + 6) % 7)) / 7) as i64,
                2,
            ),
            b'x' => out.extend_from_slice(strftime(b"%m/%d/%y", tm, zone).as_slice()),
            b'X' => out.extend_from_slice(strftime(b"%H:%M:%S", tm, zone).as_slice()),
            b'g' => push_num(&mut out, (iso_week_year(tm) as i64).rem_euclid(100), 2),
            b'G' => push_num(&mut out, iso_week_year(tm) as i64, 4),
            b'y' => push_num(&mut out, (tm.year as i64 + 1900).rem_euclid(100), 2),
            b'Y' => push_num(&mut out, tm.year as i64 + 1900, 4),
            b'z' => {
                let off = local_offset(timegm(tm));
                let sign = if off < 0 { '-' } else { '+' };
                let a = off.abs();
                out.extend_from_slice(
                    format!("{}{:02}{:02}", sign, a / 3600, (a % 3600) / 60).as_bytes(),
                );
            }
            b'Z' => out.extend_from_slice(zone.as_bytes()),
            b'%' => out.push(b'%'),
            other => {
                out.push(b'%');
                out.push(other);
            }
        }
    }
    out
}

/// ISO-8601 week number for `%V`.
fn iso_week(tm: &Tm) -> i32 {
    let wday = if tm.wday == 0 { 7 } else { tm.wday }; // Monday-based 1..7
                                                       // `yday` is zero-based here; the week formula wants the one-based day.
    let week = (tm.yday + 1 - wday + 10) / 7;
    if week < 1 {
        return weeks_in_iso_year(tm.year as i64 + 1900 - 1);
    }
    if week > weeks_in_iso_year(tm.year as i64 + 1900) {
        return 1;
    }
    week
}

/// ISO-8601 week-based year for `%G`/`%g`.
fn iso_week_year(tm: &Tm) -> i32 {
    let year = tm.year as i64 + 1900;
    let wday = if tm.wday == 0 { 7 } else { tm.wday };
    let week = (tm.yday + 1 - wday + 10) / 7;
    if week < 1 {
        return (year - 1) as i32;
    }
    if week > weeks_in_iso_year(year) {
        return (year + 1) as i32;
    }
    year as i32
}

/// 52 or 53 ISO weeks in `year`.
fn weeks_in_iso_year(year: i64) -> i32 {
    // A year has 53 ISO weeks when Jan 1 is a Thursday, or when it is a leap
    // year starting on a Wednesday.
    let jan1_wday = (days_from_civil(year, 1, 1) + 4).rem_euclid(7); // 0 = Sunday
    let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
    if jan1_wday == 4 || (leap && jan1_wday == 3) {
        53
    } else {
        52
    }
}

fn os_time(vm: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    if nargs == 0 || vm.co_get(co, base).is_nil() {
        return Ok(return_values(vm, co, &[Value::Number(now_unix() as f64)]));
    }
    let Value::Table(t) = vm.co_get(co, base) else {
        return VM::new(vm).raise(Some(co), "bad argument #1 to 'os.time' (table expected)", 1);
    };
    if vm.table(t).is_none() {
        return VM::new(vm).raise(Some(co), "bad argument #1 to 'os.time' (table expected)", 1);
    }
    let get_field = |vm: &mut VMState,
                     k: &str,
                     def: i32,
                     required: bool|
     -> Result<i32, VmSignal> {
        let key = vm.intern_str(k);
        let v = vm.table_get(t, Value::String(key));
        if let Value::Number(n) = v {
            return Ok(to_i32_cast(n));
        }
        if required {
            return VM::new(vm).raise(Some(co), format!("field '{}' missing in date table", k), 1);
        }
        Ok(def)
    };
    let tm = Tm {
        year: get_field(vm, "year", 1970, true)? - 1900,
        mon: get_field(vm, "month", 1, true)? - 1,
        mday: get_field(vm, "day", 1, true)?,
        hour: get_field(vm, "hour", 12, false)?,
        min: get_field(vm, "min", 0, false)?,
        sec: get_field(vm, "sec", 0, false)?,
        isdst: -1,
        ..Tm::default()
    };
    let res = mktime(&tm);
    Ok(return_values(vm, co, &[Value::Number(res as f64)]))
}

fn os_difftime(vm: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let t2 = require_num_arg(vm, co, nargs, base, 0, "os.difftime")?;
    let t1 = if nargs >= 2 && !vm.co_get(co, base + 1).is_nil() {
        require_num_arg(vm, co, nargs, base, 1, "os.difftime")?
    } else {
        0.0
    };
    Ok(return_values(vm, co, &[Value::Number(t2 - t1)]))
}

fn os_date(vm: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let mut fmt = if nargs >= 1 && !vm.co_get(co, base).is_nil() {
        require_string(vm, co, nargs, base, 0, "os.date")?
    } else {
        b"%c".to_vec()
    };
    let t = if nargs >= 2 && !vm.co_get(co, base + 1).is_nil() {
        require_num_arg(vm, co, nargs, base, 1, "os.date")? as i64
    } else {
        now_unix()
    };
    let mut utc = false;
    if !fmt.is_empty() && fmt[0] == b'!' {
        utc = true;
        fmt.remove(0);
    }
    let (tm, zone) = if utc {
        (gmtime(t), tz_label(0))
    } else {
        let off = local_offset(t);
        (localtime(t), tz_label(off))
    };

    if fmt == b"*t" {
        let tab = vm.new_table(0, 10);
        vm.push_temp_root(tab);
        let outcome = os_date_table(vm, co, tab, &tm);
        vm.pop_temp_root(1);
        return outcome;
    }

    // strftime takes a C string: the C++ code stops at the first NUL.
    let fmt = &fmt[..fmt.iter().position(|&b| b == 0).unwrap_or(fmt.len())];
    let out = strftime(fmt, &tm, &zone);
    // The C++ buffer is 256 bytes and strftime reports failure by returning 0.
    let out = if out.len() > 255 { Vec::new() } else { out };
    let key = vm.intern_string(&out);
    Ok(return_values(vm, co, &[Value::String(key)]))
}

fn os_date_table(vm: &mut VMState, co: GcRef, tab: GcRef, tm: &Tm) -> NativeResult {
    let fields: [(&str, Value); 9] = [
        ("year", Value::Number((tm.year + 1900) as f64)),
        ("month", Value::Number((tm.mon + 1) as f64)),
        ("day", Value::Number(tm.mday as f64)),
        ("hour", Value::Number(tm.hour as f64)),
        ("min", Value::Number(tm.min as f64)),
        ("sec", Value::Number(tm.sec as f64)),
        ("wday", Value::Number((tm.wday + 1) as f64)),
        ("yday", Value::Number((tm.yday + 1) as f64)),
        ("isdst", Value::Boolean(tm.isdst > 0)),
    ];
    for (name, val) in fields {
        let key = vm.intern_str(name);
        vm.table_set(tab, Value::String(key), val);
        vm.write_barrier(tab, key);
        vm.write_barrier_val(tab, val);
    }
    Ok(return_values(vm, co, &[Value::Table(tab)]))
}

// ============================================================================
// Registration
// ============================================================================

/// Open the string and extension libraries, mirroring the C++
/// `openStringAndExtLibs`.
pub fn open_string_and_ext_libs(vm: &mut VMState) {
    open_string_lib(vm);
    open_bit32_lib(vm);
    open_utf8_lib(vm);
    open_os_lib(vm);
    open_buffer_lib(vm);
    open_vector_lib(vm);
    open_debug_lib(vm);
}

/// Register the `string` library and wire `__index` into the string metatable
/// so `("hello"):upper()` resolves.
fn open_string_lib(vm: &mut VMState) {
    let str_lib = vm.new_table(0, 24);
    if let Some(mt) = vm.string_metatable {
        if let Some(tm_index) = vm.tm_index {
            vm.table_set(mt, Value::String(tm_index), Value::Table(str_lib));
            vm.write_barrier(mt, str_lib);
        }
    }

    register_lib_func(vm, str_lib, "len", str_len);
    register_lib_func(vm, str_lib, "lower", str_lower);
    register_lib_func(vm, str_lib, "upper", str_upper);
    register_lib_func(vm, str_lib, "reverse", str_reverse);
    register_lib_func(vm, str_lib, "sub", str_sub);
    register_lib_func(vm, str_lib, "byte", str_byte);
    register_lib_func(vm, str_lib, "char", str_char);
    register_lib_func(vm, str_lib, "rep", str_rep);
    register_lib_func(vm, str_lib, "split", str_split);
    register_lib_func(vm, str_lib, "find", str_find);
    register_lib_func(vm, str_lib, "match", str_match);
    register_lib_func(vm, str_lib, "gmatch", str_gmatch);
    register_lib_func(vm, str_lib, "gsub", str_gsub);
    register_lib_func(vm, str_lib, "format", str_format);
    register_lib_func(vm, str_lib, "pack", str_pack);
    register_lib_func(vm, str_lib, "unpack", str_unpack);
    register_lib_func(vm, str_lib, "packsize", str_packsize);

    table_set_global(vm, vm.globals(), "string", Value::Table(str_lib));
}

/// Register the `bit32` library.
fn open_bit32_lib(vm: &mut VMState) {
    let bit_lib = vm.new_table(0, 18);
    register_lib_func(vm, bit_lib, "bnot", bit_bnot);
    register_lib_func(vm, bit_lib, "band", bit_band);
    register_lib_func(vm, bit_lib, "bor", bit_bor);
    register_lib_func(vm, bit_lib, "bxor", bit_bxor);
    register_lib_func(vm, bit_lib, "btest", bit_btest);
    register_lib_func(vm, bit_lib, "lshift", bit_lshift);
    register_lib_func(vm, bit_lib, "rshift", bit_rshift);
    register_lib_func(vm, bit_lib, "arshift", bit_arshift);
    register_lib_func(vm, bit_lib, "lrotate", bit_lrotate);
    register_lib_func(vm, bit_lib, "rrotate", bit_rrotate);
    register_lib_func(vm, bit_lib, "extract", bit_extract);
    register_lib_func(vm, bit_lib, "replace", bit_replace);
    register_lib_func(vm, bit_lib, "countlz", bit_countlz);
    register_lib_func(vm, bit_lib, "countrz", bit_countrz);
    register_lib_func(vm, bit_lib, "byteswap", bit_byteswap);
    table_set_global(vm, vm.globals(), "bit32", Value::Table(bit_lib));
}

/// Register the `utf8` library.
fn open_utf8_lib(vm: &mut VMState) {
    let utf8_lib = vm.new_table(0, 10);
    let key = vm.intern_str("charpattern");
    let pattern = vm.intern_string(UTF8_CHAR_PATTERN);
    vm.table_set(utf8_lib, Value::String(key), Value::String(pattern));
    vm.write_barrier(utf8_lib, key);
    vm.write_barrier(utf8_lib, pattern);

    register_lib_func(vm, utf8_lib, "char", utf8_char);
    register_lib_func(vm, utf8_lib, "len", utf8_len);
    register_lib_func(vm, utf8_lib, "codepoint", utf8_codepoint);
    register_lib_func(vm, utf8_lib, "codes", utf8_codes);
    register_lib_func(vm, utf8_lib, "offset", utf8_offset);
    table_set_global(vm, vm.globals(), "utf8", Value::Table(utf8_lib));
}

/// Register the `os` library.
fn open_os_lib(vm: &mut VMState) {
    let os_lib = vm.new_table(0, 8);
    let boot = Instant::now();
    register_lib_func_dyn(
        vm,
        os_lib,
        "clock",
        Vec::new(),
        move |s, co, _nargs, _base| {
            let elapsed = boot.elapsed().as_secs_f64();
            Ok(return_values(s, co, &[Value::Number(elapsed)]))
        },
    );
    register_lib_func(vm, os_lib, "time", os_time);
    register_lib_func(vm, os_lib, "difftime", os_difftime);
    register_lib_func(vm, os_lib, "date", os_date);
    table_set_global(vm, vm.globals(), "os", Value::Table(os_lib));
}

// ============================================================================
// Buffer library
// ============================================================================

/// Read argument `idx` as a buffer, mirroring the C++ `requireBuffer`.
fn require_buffer(
    vm: &mut VMState,
    co: GcRef,
    nargs: i32,
    base: usize,
    idx: i32,
    fn_name: &str,
) -> Result<GcRef, VmSignal> {
    if idx < nargs {
        if let Value::Buffer(r) = vm.co_get(co, base + idx as usize) {
            if vm.buffer(r).is_some() {
                return Ok(r);
            }
        }
    }
    VM::new(vm).raise(
        Some(co),
        format!(
            "bad argument #{} to '{}' (buffer expected)",
            idx + 1,
            fn_name
        ),
        1,
    )
}

/// Validate an offset/count pair, mirroring the C++ `checkBufBounds`.
fn check_buf_bounds(
    vm: &mut VMState,
    co: GcRef,
    b: GcRef,
    off_d: f64,
    width: usize,
    fn_name: &str,
) -> Result<usize, VmSignal> {
    let size = vm.buffer(b).map_or(0, |buf| buf.bytes.len());
    if !off_d.is_finite() || off_d < 0.0 || off_d.floor() != off_d || off_d > size as f64 {
        return VM::new(vm).raise(
            Some(co),
            format!("buffer access out of bounds in '{}'", fn_name),
            1,
        );
    }
    let off = off_d as usize;
    if width > size - off {
        return VM::new(vm).raise(
            Some(co),
            format!("buffer access out of bounds in '{}'", fn_name),
            1,
        );
    }
    Ok(off)
}

/// Fixed-width scalar stored in a buffer (native little-endian on x86).
trait BufferScalar: Copy {
    const WIDTH: usize;
    fn decode(bytes: &[u8]) -> Self;
    fn encode(self, out: &mut [u8]);
    fn as_f64(self) -> f64;
}

impl BufferScalar for i8 {
    const WIDTH: usize = 1;
    fn decode(b: &[u8]) -> Self {
        b[0] as i8
    }
    fn encode(self, o: &mut [u8]) {
        o[0] = self as u8;
    }
    fn as_f64(self) -> f64 {
        self as f64
    }
}

impl BufferScalar for u8 {
    const WIDTH: usize = 1;
    fn decode(b: &[u8]) -> Self {
        b[0]
    }
    fn encode(self, o: &mut [u8]) {
        o[0] = self;
    }
    fn as_f64(self) -> f64 {
        self as f64
    }
}

macro_rules! buffer_scalar {
    ($ty:ty, $width:expr) => {
        impl BufferScalar for $ty {
            const WIDTH: usize = $width;
            fn decode(b: &[u8]) -> Self {
                let mut buf = [0u8; $width];
                buf.copy_from_slice(&b[..$width]);
                <$ty>::from_le_bytes(buf)
            }
            fn encode(self, o: &mut [u8]) {
                o[..$width].copy_from_slice(&self.to_le_bytes());
            }
            fn as_f64(self) -> f64 {
                self as f64
            }
        }
    };
}

buffer_scalar!(i16, 2);
buffer_scalar!(u16, 2);
buffer_scalar!(i32, 4);
buffer_scalar!(u32, 4);
buffer_scalar!(f32, 4);
buffer_scalar!(f64, 8);

fn buffer_read<T: BufferScalar>(
    vm: &mut VMState,
    co: GcRef,
    nargs: i32,
    base: usize,
    fn_name: &str,
) -> NativeResult {
    let b = require_buffer(vm, co, nargs, base, 0, fn_name)?;
    let off_d = require_num_arg(vm, co, nargs, base, 1, fn_name)?;
    let off = check_buf_bounds(vm, co, b, off_d, T::WIDTH, fn_name)?;
    let mut buf = [0u8; 8];
    if let Some(bytes) = vm.buffer(b) {
        buf[..T::WIDTH].copy_from_slice(&bytes.bytes[off..off + T::WIDTH]);
    }
    let v = T::decode(&buf[..T::WIDTH]);
    Ok(return_values(vm, co, &[Value::Number(v.as_f64())]))
}

fn buffer_write<T: BufferScalar>(
    vm: &mut VMState,
    co: GcRef,
    nargs: i32,
    base: usize,
    fn_name: &str,
    convert: fn(f64) -> T,
) -> NativeResult {
    let b = require_buffer(vm, co, nargs, base, 0, fn_name)?;
    let off_d = require_num_arg(vm, co, nargs, base, 1, fn_name)?;
    let off = check_buf_bounds(vm, co, b, off_d, T::WIDTH, fn_name)?;
    let raw = require_num_arg(vm, co, nargs, base, 2, fn_name)?;
    let v = convert(raw);
    let mut buf = [0u8; 8];
    v.encode(&mut buf[..T::WIDTH]);
    if let Some(bytes) = vm.buffer_mut(b) {
        bytes.bytes[off..off + T::WIDTH].copy_from_slice(&buf[..T::WIDTH]);
    }
    Ok(0)
}

fn buf_create(vm: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let sz_d = require_num_arg(vm, co, nargs, base, 0, "buffer.create")?;
    if !sz_d.is_finite() || sz_d < 0.0 || sz_d.floor() != sz_d || sz_d > 1_073_741_824.0 {
        return VM::new(vm).raise(
            Some(co),
            "bad argument #1 to 'buffer.create' (size out of range)",
            1,
        );
    }
    match vm.new_buffer(sz_d as usize) {
        Some(b) => Ok(return_values(vm, co, &[Value::Buffer(b)])),
        None => VM::new(vm).raise(Some(co), "not enough memory", 1),
    }
}

fn buf_fromstring(vm: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let s = require_string(vm, co, nargs, base, 0, "buffer.fromstring")?;
    let Some(b) = vm.new_buffer(s.len()) else {
        return VM::new(vm).raise(Some(co), "not enough memory", 1);
    };
    if !s.is_empty() {
        if let Some(bytes) = vm.buffer_mut(b) {
            bytes.bytes.copy_from_slice(&s);
        }
    }
    Ok(return_values(vm, co, &[Value::Buffer(b)]))
}

fn buf_tostring(vm: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let b = require_buffer(vm, co, nargs, base, 0, "buffer.tostring")?;
    let bytes = vm.buffer(b).map(|x| x.bytes.clone()).unwrap_or_default();
    let key = vm.intern_string(&bytes);
    Ok(return_values(vm, co, &[Value::String(key)]))
}

fn buf_len(vm: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let b = require_buffer(vm, co, nargs, base, 0, "buffer.len")?;
    let len = vm.buffer(b).map_or(0, |x| x.bytes.len());
    Ok(return_values(vm, co, &[Value::Number(len as f64)]))
}

macro_rules! buffer_read_native {
    ($name:ident, $ty:ty, $fn_name:literal) => {
        fn $name(vm: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
            buffer_read::<$ty>(vm, co, nargs, base, $fn_name)
        }
    };
}

buffer_read_native!(buf_readi8, i8, "buffer.readi8");
buffer_read_native!(buf_readu8, u8, "buffer.readu8");
buffer_read_native!(buf_readi16, i16, "buffer.readi16");
buffer_read_native!(buf_readu16, u16, "buffer.readu16");
buffer_read_native!(buf_readi32, i32, "buffer.readi32");
buffer_read_native!(buf_readu32, u32, "buffer.readu32");
buffer_read_native!(buf_readf32, f32, "buffer.readf32");
buffer_read_native!(buf_readf64, f64, "buffer.readf64");

fn buf_writei8(vm: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    buffer_write::<i8>(vm, co, nargs, base, "buffer.writei8", |n| {
        to_i32_cast(n) as i8
    })
}

fn buf_writeu8(vm: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    buffer_write::<u8>(vm, co, nargs, base, "buffer.writeu8", |n| {
        to_uint32(n) as u8
    })
}

fn buf_writei16(vm: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    buffer_write::<i16>(vm, co, nargs, base, "buffer.writei16", |n| {
        to_i32_cast(n) as i16
    })
}

fn buf_writeu16(vm: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    buffer_write::<u16>(vm, co, nargs, base, "buffer.writeu16", |n| {
        to_uint32(n) as u16
    })
}

fn buf_writei32(vm: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    buffer_write::<i32>(vm, co, nargs, base, "buffer.writei32", |n| {
        to_i64_cast(n) as i32
    })
}

fn buf_writeu32(vm: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    buffer_write::<u32>(vm, co, nargs, base, "buffer.writeu32", to_uint32)
}

fn buf_writef32(vm: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    buffer_write::<f32>(vm, co, nargs, base, "buffer.writef32", |n| n as f32)
}

fn buf_writef64(vm: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    buffer_write::<f64>(vm, co, nargs, base, "buffer.writef64", |n| n)
}

fn buf_readstring(vm: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let b = require_buffer(vm, co, nargs, base, 0, "buffer.readstring")?;
    let off_d = require_num_arg(vm, co, nargs, base, 1, "buffer.readstring")?;
    let cnt_d = require_num_arg(vm, co, nargs, base, 2, "buffer.readstring")?;
    if cnt_d < 0.0 {
        return VM::new(vm).raise(Some(co), "buffer access out of bounds", 1);
    }
    let cnt = cnt_d as usize;
    let off = check_buf_bounds(vm, co, b, off_d, cnt, "buffer.readstring")?;
    let chunk = vm
        .buffer(b)
        .map(|x| x.bytes[off..off + cnt].to_vec())
        .unwrap_or_default();
    let key = vm.intern_string(&chunk);
    Ok(return_values(vm, co, &[Value::String(key)]))
}

fn buf_writestring(vm: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let b = require_buffer(vm, co, nargs, base, 0, "buffer.writestring")?;
    let off_d = require_num_arg(vm, co, nargs, base, 1, "buffer.writestring")?;
    let s = require_string(vm, co, nargs, base, 2, "buffer.writestring")?;
    let cnt = if nargs >= 4 && !vm.co_get(co, base + 3).is_nil() {
        require_num_arg(vm, co, nargs, base, 3, "buffer.writestring")? as usize
    } else {
        s.len()
    };
    if cnt > s.len() {
        return VM::new(vm).raise(
            Some(co),
            "string length overflow in 'buffer.writestring'",
            1,
        );
    }
    let off = check_buf_bounds(vm, co, b, off_d, cnt, "buffer.writestring")?;
    if cnt > 0 {
        if let Some(bytes) = vm.buffer_mut(b) {
            bytes.bytes[off..off + cnt].copy_from_slice(&s[..cnt]);
        }
    }
    Ok(0)
}

fn buf_fill(vm: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let b = require_buffer(vm, co, nargs, base, 0, "buffer.fill")?;
    let off_d = require_num_arg(vm, co, nargs, base, 1, "buffer.fill")?;
    let val = to_uint32(require_num_arg(vm, co, nargs, base, 2, "buffer.fill")?) as u8;
    let cnt = if nargs >= 4 && !vm.co_get(co, base + 3).is_nil() {
        require_num_arg(vm, co, nargs, base, 3, "buffer.fill")? as usize
    } else {
        let size = vm.buffer(b).map_or(0, |x| x.bytes.len());
        size.wrapping_sub(off_d.max(0.0) as usize)
    };
    let off = check_buf_bounds(vm, co, b, off_d, cnt, "buffer.fill")?;
    if cnt > 0 {
        if let Some(bytes) = vm.buffer_mut(b) {
            bytes.bytes[off..off + cnt].fill(val);
        }
    }
    Ok(0)
}

fn buf_copy(vm: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let dst = require_buffer(vm, co, nargs, base, 0, "buffer.copy")?;
    let d_off_d = require_num_arg(vm, co, nargs, base, 1, "buffer.copy")?;
    let src = require_buffer(vm, co, nargs, base, 2, "buffer.copy")?;
    let s_off_d = if nargs >= 4 && !vm.co_get(co, base + 3).is_nil() {
        require_num_arg(vm, co, nargs, base, 3, "buffer.copy")?
    } else {
        0.0
    };
    let cnt = if nargs >= 5 && !vm.co_get(co, base + 4).is_nil() {
        require_num_arg(vm, co, nargs, base, 4, "buffer.copy")? as usize
    } else {
        let src_size = vm.buffer(src).map_or(0, |x| x.bytes.len());
        src_size.wrapping_sub(s_off_d.max(0.0) as usize)
    };
    let d_off = check_buf_bounds(vm, co, dst, d_off_d, cnt, "buffer.copy")?;
    let s_off = check_buf_bounds(vm, co, src, s_off_d, cnt, "buffer.copy")?;
    if cnt > 0 {
        if dst == src {
            if let Some(bytes) = vm.buffer_mut(dst) {
                bytes.bytes.copy_within(s_off..s_off + cnt, d_off);
            }
        } else {
            let chunk = vm
                .buffer(src)
                .map(|x| x.bytes[s_off..s_off + cnt].to_vec())
                .unwrap_or_default();
            if let Some(bytes) = vm.buffer_mut(dst) {
                bytes.bytes[d_off..d_off + cnt].copy_from_slice(&chunk);
            }
        }
    }
    Ok(0)
}

fn buf_readbits(vm: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let b = require_buffer(vm, co, nargs, base, 0, "buffer.readbits")?;
    let bit_offset = require_num_arg(vm, co, nargs, base, 1, "buffer.readbits")? as i64;
    let bit_count = require_num_arg(vm, co, nargs, base, 2, "buffer.readbits")? as i64;
    let size = vm.buffer(b).map_or(0, |x| x.bytes.len());
    if bit_offset < 0
        || !(0..=32).contains(&bit_count)
        || (bit_offset + bit_count) as u64 > size as u64 * 8
    {
        return VM::new(vm).raise(
            Some(co),
            "buffer access out of bounds in 'buffer.readbits'",
            1,
        );
    }
    if bit_count == 0 {
        return Ok(return_values(vm, co, &[Value::Number(0.0)]));
    }
    let out = {
        let empty: &[u8] = &[];
        let bytes = vm.buffer(b).map_or(empty, |x| x.bytes.as_slice());
        let mut out = 0u32;
        for i in 0..bit_count {
            let total = (bit_offset + i) as usize;
            let bit = ((bytes[total >> 3] >> (total & 7)) & 1) as u32;
            out |= bit << i;
        }
        out
    };
    Ok(return_values(vm, co, &[Value::Number(out as f64)]))
}

fn buf_writebits(vm: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let b = require_buffer(vm, co, nargs, base, 0, "buffer.writebits")?;
    let bit_offset = require_num_arg(vm, co, nargs, base, 1, "buffer.writebits")? as i64;
    let bit_count = require_num_arg(vm, co, nargs, base, 2, "buffer.writebits")? as i64;
    let val = to_uint32(require_num_arg(vm, co, nargs, base, 3, "buffer.writebits")?);
    let size = vm.buffer(b).map_or(0, |x| x.bytes.len());
    if bit_offset < 0
        || !(0..=32).contains(&bit_count)
        || (bit_offset + bit_count) as u64 > size as u64 * 8
    {
        return VM::new(vm).raise(
            Some(co),
            "buffer access out of bounds in 'buffer.writebits'",
            1,
        );
    }
    if let Some(bytes) = vm.buffer_mut(b) {
        for i in 0..bit_count {
            let total = (bit_offset + i) as usize;
            let mask = 1u8 << (total & 7);
            if (val >> i) & 1 != 0 {
                bytes.bytes[total >> 3] |= mask;
            } else {
                bytes.bytes[total >> 3] &= !mask;
            }
        }
    }
    Ok(0)
}

fn buf_readvectorf32x2(vm: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let b = require_buffer(vm, co, nargs, base, 0, "buffer.readvectorf32x2")?;
    let off_d = require_num_arg(vm, co, nargs, base, 1, "buffer.readvectorf32x2")?;
    let off = check_buf_bounds(vm, co, b, off_d, 8, "buffer.readvectorf32x2")?;
    let (x, y) = {
        let bytes = vm.buffer(b).map_or(&[][..], |x| x.bytes.as_slice());
        (
            f32::from_le_bytes([bytes[off], bytes[off + 1], bytes[off + 2], bytes[off + 3]]),
            f32::from_le_bytes([
                bytes[off + 4],
                bytes[off + 5],
                bytes[off + 6],
                bytes[off + 7],
            ]),
        )
    };
    Ok(return_values(
        vm,
        co,
        &[Value::Vector(clvm_core::Vec3::new(x, y, 0.0))],
    ))
}

fn buf_readvectorf32x3(vm: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let b = require_buffer(vm, co, nargs, base, 0, "buffer.readvectorf32x3")?;
    let off_d = require_num_arg(vm, co, nargs, base, 1, "buffer.readvectorf32x3")?;
    let off = check_buf_bounds(vm, co, b, off_d, 12, "buffer.readvectorf32x3")?;
    let (x, y, z) = {
        let bytes = vm.buffer(b).map_or(&[][..], |x| x.bytes.as_slice());
        (
            f32::from_le_bytes([bytes[off], bytes[off + 1], bytes[off + 2], bytes[off + 3]]),
            f32::from_le_bytes([
                bytes[off + 4],
                bytes[off + 5],
                bytes[off + 6],
                bytes[off + 7],
            ]),
            f32::from_le_bytes([
                bytes[off + 8],
                bytes[off + 9],
                bytes[off + 10],
                bytes[off + 11],
            ]),
        )
    };
    Ok(return_values(
        vm,
        co,
        &[Value::Vector(clvm_core::Vec3::new(x, y, z))],
    ))
}

fn buf_writevectorf32x2(vm: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let b = require_buffer(vm, co, nargs, base, 0, "buffer.writevectorf32x2")?;
    let off_d = require_num_arg(vm, co, nargs, base, 1, "buffer.writevectorf32x2")?;
    let off = check_buf_bounds(vm, co, b, off_d, 8, "buffer.writevectorf32x2")?;
    let arg = if nargs >= 3 {
        vm.co_get(co, base + 2)
    } else {
        Value::Nil
    };
    let Value::Vector(v) = arg else {
        return VM::new(vm).raise(
            Some(co),
            "bad argument #3 to 'buffer.writevectorf32x2' (vector expected)",
            1,
        );
    };
    let mut raw = [0u8; 8];
    raw[..4].copy_from_slice(&v.x.to_le_bytes());
    raw[4..].copy_from_slice(&v.y.to_le_bytes());
    if let Some(bytes) = vm.buffer_mut(b) {
        bytes.bytes[off..off + 8].copy_from_slice(&raw);
    }
    Ok(0)
}

fn buf_writevectorf32x3(vm: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let b = require_buffer(vm, co, nargs, base, 0, "buffer.writevectorf32x3")?;
    let off_d = require_num_arg(vm, co, nargs, base, 1, "buffer.writevectorf32x3")?;
    let off = check_buf_bounds(vm, co, b, off_d, 12, "buffer.writevectorf32x3")?;
    let arg = if nargs >= 3 {
        vm.co_get(co, base + 2)
    } else {
        Value::Nil
    };
    let Value::Vector(v) = arg else {
        return VM::new(vm).raise(
            Some(co),
            "bad argument #3 to 'buffer.writevectorf32x3' (vector expected)",
            1,
        );
    };
    let mut raw = [0u8; 12];
    raw[..4].copy_from_slice(&v.x.to_le_bytes());
    raw[4..8].copy_from_slice(&v.y.to_le_bytes());
    raw[8..].copy_from_slice(&v.z.to_le_bytes());
    if let Some(bytes) = vm.buffer_mut(b) {
        bytes.bytes[off..off + 12].copy_from_slice(&raw);
    }
    Ok(0)
}

// ============================================================================
// Vector library
// ============================================================================

fn require_vec(
    vm: &mut VMState,
    co: GcRef,
    nargs: i32,
    base: usize,
    idx: i32,
    fn_name: &str,
) -> Result<clvm_core::Vec3, VmSignal> {
    if idx < nargs {
        if let Value::Vector(v) = vm.co_get(co, base + idx as usize) {
            return Ok(v);
        }
    }
    VM::new(vm).raise(
        Some(co),
        format!(
            "bad argument #{} to '{}' (vector expected)",
            idx + 1,
            fn_name
        ),
        1,
    )
}

fn vec_create(vm: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let mut comps = [0.0f32; 3];
    for (i, comp) in comps.iter_mut().enumerate() {
        if nargs > i as i32 && !vm.co_get(co, base + i).is_nil() {
            *comp = require_num_arg(vm, co, nargs, base, i as i32, "vector.create")? as f32;
        }
    }
    Ok(return_values(
        vm,
        co,
        &[Value::Vector(clvm_core::Vec3::new(
            comps[0], comps[1], comps[2],
        ))],
    ))
}

fn vec_magnitude(vm: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let v = require_vec(vm, co, nargs, base, 0, "vector.magnitude")?;
    let m =
        ((v.x as f64) * (v.x as f64) + (v.y as f64) * (v.y as f64) + (v.z as f64) * (v.z as f64))
            .sqrt();
    Ok(return_values(vm, co, &[Value::Number(m)]))
}

fn vec_normalize(vm: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let v = require_vec(vm, co, nargs, base, 0, "vector.normalize")?;
    let len = (v.x * v.x + v.y * v.y + v.z * v.z).sqrt();
    let out = if len > 0.0 {
        clvm_core::Vec3::new(v.x / len, v.y / len, v.z / len)
    } else {
        clvm_core::Vec3::new(0.0, 0.0, 0.0)
    };
    Ok(return_values(vm, co, &[Value::Vector(out)]))
}

fn vec_dot(vm: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let a = require_vec(vm, co, nargs, base, 0, "vector.dot")?;
    let b = require_vec(vm, co, nargs, base, 1, "vector.dot")?;
    let d = (a.x as f64) * (b.x as f64) + (a.y as f64) * (b.y as f64) + (a.z as f64) * (b.z as f64);
    Ok(return_values(vm, co, &[Value::Number(d)]))
}

fn vec_cross(vm: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let a = require_vec(vm, co, nargs, base, 0, "vector.cross")?;
    let b = require_vec(vm, co, nargs, base, 1, "vector.cross")?;
    Ok(return_values(
        vm,
        co,
        &[Value::Vector(clvm_core::Vec3::new(
            a.y * b.z - a.z * b.y,
            a.z * b.x - a.x * b.z,
            a.x * b.y - a.y * b.x,
        ))],
    ))
}

fn vec_floor(vm: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let v = require_vec(vm, co, nargs, base, 0, "vector.floor")?;
    Ok(return_values(
        vm,
        co,
        &[Value::Vector(clvm_core::Vec3::new(
            v.x.floor(),
            v.y.floor(),
            v.z.floor(),
        ))],
    ))
}

fn vec_ceil(vm: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let v = require_vec(vm, co, nargs, base, 0, "vector.ceil")?;
    Ok(return_values(
        vm,
        co,
        &[Value::Vector(clvm_core::Vec3::new(
            v.x.ceil(),
            v.y.ceil(),
            v.z.ceil(),
        ))],
    ))
}

fn vec_abs(vm: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let v = require_vec(vm, co, nargs, base, 0, "vector.abs")?;
    Ok(return_values(
        vm,
        co,
        &[Value::Vector(clvm_core::Vec3::new(
            v.x.abs(),
            v.y.abs(),
            v.z.abs(),
        ))],
    ))
}

fn vec_sign(vm: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let v = require_vec(vm, co, nargs, base, 0, "vector.sign")?;
    let sg = |f: f32| -> f32 {
        if f > 0.0 {
            1.0
        } else if f < 0.0 {
            -1.0
        } else {
            0.0
        }
    };
    Ok(return_values(
        vm,
        co,
        &[Value::Vector(clvm_core::Vec3::new(
            sg(v.x),
            sg(v.y),
            sg(v.z),
        ))],
    ))
}

fn vec_min(vm: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let mut best = require_vec(vm, co, nargs, base, 0, "vector.min")?;
    for i in 1..nargs {
        let v = require_vec(vm, co, nargs, base, i, "vector.min")?;
        best.x = best.x.min(v.x);
        best.y = best.y.min(v.y);
        best.z = best.z.min(v.z);
    }
    Ok(return_values(vm, co, &[Value::Vector(best)]))
}

fn vec_max(vm: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let mut best = require_vec(vm, co, nargs, base, 0, "vector.max")?;
    for i in 1..nargs {
        let v = require_vec(vm, co, nargs, base, i, "vector.max")?;
        best.x = best.x.max(v.x);
        best.y = best.y.max(v.y);
        best.z = best.z.max(v.z);
    }
    Ok(return_values(vm, co, &[Value::Vector(best)]))
}

/// `std::clamp` without the Rust panic when the bounds are inverted.
fn clamp_f32(v: f32, lo: f32, hi: f32) -> f32 {
    if v < lo {
        lo
    } else if hi < v {
        hi
    } else {
        v
    }
}

fn vec_clamp(vm: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let v = require_vec(vm, co, nargs, base, 0, "vector.clamp")?;
    let lo = require_vec(vm, co, nargs, base, 1, "vector.clamp")?;
    let hi = require_vec(vm, co, nargs, base, 2, "vector.clamp")?;
    Ok(return_values(
        vm,
        co,
        &[Value::Vector(clvm_core::Vec3::new(
            clamp_f32(v.x, lo.x, hi.x),
            clamp_f32(v.y, lo.y, hi.y),
            clamp_f32(v.z, lo.z, hi.z),
        ))],
    ))
}

fn vec_lerp(vm: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let a = require_vec(vm, co, nargs, base, 0, "vector.lerp")?;
    let b = require_vec(vm, co, nargs, base, 1, "vector.lerp")?;
    let t = require_num_arg(vm, co, nargs, base, 2, "vector.lerp")? as f32;
    Ok(return_values(
        vm,
        co,
        &[Value::Vector(clvm_core::Vec3::new(
            a.x + (b.x - a.x) * t,
            a.y + (b.y - a.y) * t,
            a.z + (b.z - a.z) * t,
        ))],
    ))
}

fn vec_angle(vm: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let a = require_vec(vm, co, nargs, base, 0, "vector.angle")?;
    let b = require_vec(vm, co, nargs, base, 1, "vector.angle")?;
    let len_a =
        ((a.x as f64) * (a.x as f64) + (a.y as f64) * (a.y as f64) + (a.z as f64) * (a.z as f64))
            .sqrt();
    let len_b =
        ((b.x as f64) * (b.x as f64) + (b.y as f64) * (b.y as f64) + (b.z as f64) * (b.z as f64))
            .sqrt();
    if len_a == 0.0 || len_b == 0.0 {
        return Ok(return_values(vm, co, &[Value::Number(0.0)]));
    }
    let dot =
        (a.x as f64) * (b.x as f64) + (a.y as f64) * (b.y as f64) + (a.z as f64) * (b.z as f64);
    let cos_theta = (dot / (len_a * len_b)).clamp(-1.0, 1.0);
    let mut ang = cos_theta.acos();
    if nargs >= 3 && !vm.co_get(co, base + 2).is_nil() {
        let axis = require_vec(vm, co, nargs, base, 2, "vector.angle")?;
        let cr = clvm_core::Vec3::new(
            a.y * b.z - a.z * b.y,
            a.z * b.x - a.x * b.z,
            a.x * b.y - a.y * b.x,
        );
        let sign_dot = (cr.x as f64) * (axis.x as f64)
            + (cr.y as f64) * (axis.y as f64)
            + (cr.z as f64) * (axis.z as f64);
        if sign_dot < 0.0 {
            ang = -ang;
        }
    }
    Ok(return_values(vm, co, &[Value::Number(ang)]))
}

/// Register the `buffer` library.
fn open_buffer_lib(vm: &mut VMState) {
    let buf_lib = vm.new_table(0, 28);
    register_lib_func(vm, buf_lib, "create", buf_create);
    register_lib_func(vm, buf_lib, "fromstring", buf_fromstring);
    register_lib_func(vm, buf_lib, "tostring", buf_tostring);
    register_lib_func(vm, buf_lib, "len", buf_len);
    register_lib_func(vm, buf_lib, "readi8", buf_readi8);
    register_lib_func(vm, buf_lib, "readu8", buf_readu8);
    register_lib_func(vm, buf_lib, "readi16", buf_readi16);
    register_lib_func(vm, buf_lib, "readu16", buf_readu16);
    register_lib_func(vm, buf_lib, "readi32", buf_readi32);
    register_lib_func(vm, buf_lib, "readu32", buf_readu32);
    register_lib_func(vm, buf_lib, "readf32", buf_readf32);
    register_lib_func(vm, buf_lib, "readf64", buf_readf64);
    register_lib_func(vm, buf_lib, "writei8", buf_writei8);
    register_lib_func(vm, buf_lib, "writeu8", buf_writeu8);
    register_lib_func(vm, buf_lib, "writei16", buf_writei16);
    register_lib_func(vm, buf_lib, "writeu16", buf_writeu16);
    register_lib_func(vm, buf_lib, "writei32", buf_writei32);
    register_lib_func(vm, buf_lib, "writeu32", buf_writeu32);
    register_lib_func(vm, buf_lib, "writef32", buf_writef32);
    register_lib_func(vm, buf_lib, "writef64", buf_writef64);
    register_lib_func(vm, buf_lib, "readstring", buf_readstring);
    register_lib_func(vm, buf_lib, "writestring", buf_writestring);
    register_lib_func(vm, buf_lib, "fill", buf_fill);
    register_lib_func(vm, buf_lib, "copy", buf_copy);
    register_lib_func(vm, buf_lib, "readbits", buf_readbits);
    register_lib_func(vm, buf_lib, "writebits", buf_writebits);
    register_lib_func(vm, buf_lib, "readvectorf32x2", buf_readvectorf32x2);
    register_lib_func(vm, buf_lib, "readvectorf32x3", buf_readvectorf32x3);
    register_lib_func(vm, buf_lib, "writevectorf32x2", buf_writevectorf32x2);
    register_lib_func(vm, buf_lib, "writevectorf32x3", buf_writevectorf32x3);
    table_set_global(vm, vm.globals(), "buffer", Value::Table(buf_lib));
}

/// Register the `vector` library and its `Vector3` alias.
fn open_vector_lib(vm: &mut VMState) {
    let vec_lib = vm.new_table(0, 20);
    let zero_key = vm.intern_str("zero");
    vm.table_set(
        vec_lib,
        Value::String(zero_key),
        Value::Vector(clvm_core::Vec3::new(0.0, 0.0, 0.0)),
    );
    let one_key = vm.intern_str("one");
    vm.table_set(
        vec_lib,
        Value::String(one_key),
        Value::Vector(clvm_core::Vec3::new(1.0, 1.0, 1.0)),
    );
    register_lib_func(vm, vec_lib, "create", vec_create);
    register_lib_func(vm, vec_lib, "new", vec_create);
    register_lib_func(vm, vec_lib, "magnitude", vec_magnitude);
    register_lib_func(vm, vec_lib, "normalize", vec_normalize);
    register_lib_func(vm, vec_lib, "dot", vec_dot);
    register_lib_func(vm, vec_lib, "cross", vec_cross);
    register_lib_func(vm, vec_lib, "floor", vec_floor);
    register_lib_func(vm, vec_lib, "ceil", vec_ceil);
    register_lib_func(vm, vec_lib, "abs", vec_abs);
    register_lib_func(vm, vec_lib, "sign", vec_sign);
    register_lib_func(vm, vec_lib, "min", vec_min);
    register_lib_func(vm, vec_lib, "max", vec_max);
    register_lib_func(vm, vec_lib, "clamp", vec_clamp);
    register_lib_func(vm, vec_lib, "lerp", vec_lerp);
    register_lib_func(vm, vec_lib, "angle", vec_angle);

    let globals = vm.globals();
    table_set_global(vm, globals, "vector", Value::Table(vec_lib));
    table_set_global(vm, globals, "Vector3", Value::Table(vec_lib));
}

// ============================================================================
// Debug library
// ============================================================================

/// Tag of the ProtoProxy userdata.
const PROTO_PROXY_TAG: i32 = 0x5052_4F54;

/// Raw table write plus the key and value barriers.
fn raw_set_named(vm: &mut VMState, tab: GcRef, name: &str, value: Value) {
    let key = vm.intern_str(name);
    vm.table_set(tab, Value::String(key), value);
    vm.write_barrier(tab, key);
    vm.write_barrier_val(tab, value);
}

/// The prototype behind a ProtoProxy userdata, if `v` is one.
fn value_proto(vm: &VMState, v: Value) -> Option<GcRef> {
    let Value::Userdata(r) = v else { return None };
    let u = vm.userdata(r)?;
    if u.tag != PROTO_PROXY_TAG {
        return None;
    }
    match &u.payload {
        UserdataPayload::Gc(p) => Some(*p),
        _ => u.gc_link1,
    }
}

/// Resolve a debug-library subject to a closure or native, mirroring
/// `resolveDebugFunc`. The boolean reports whether the subject resolved.
fn resolve_debug_func(vm: &VMState, co: GcRef, v: Value) -> (Option<GcRef>, Option<GcRef>, bool) {
    match v {
        Value::Closure(cl) => {
            let has_proto = vm.closure(cl).and_then(|c| c.proto).is_some();
            (Some(cl), None, has_proto)
        }
        Value::Native(nat) => (None, Some(nat), true),
        Value::Number(n) => {
            let level = to_i32_cast(n) as i64;
            let frame_count = vm.coroutine(co).map_or(0, |c| c.frames.len()) as i64;
            let idx = frame_count - 1 - level;
            if idx < 0 || idx >= frame_count {
                return (None, None, false);
            }
            let cf = &vm.coroutine(co).expect("live coroutine").frames[idx as usize];
            (
                cf.closure,
                cf.native,
                cf.closure.is_some() || cf.native.is_some(),
            )
        }
        _ => (None, None, false),
    }
}

/// Upvalue count of a resolved function, mirroring `getUpvalCount`.
fn get_upval_count(vm: &VMState, cl: Option<GcRef>, nat: Option<GcRef>) -> usize {
    if let Some(cl) = cl {
        if let Some(c) = vm.closure(cl) {
            return c.upvals.len();
        }
    }
    if let Some(nat) = nat {
        if let Some(n) = vm.native(nat) {
            return n.upvals.len();
        }
    }
    0
}

/// Read upvalue `idx`, mirroring `getUpvalValue` (`None` = out of range).
fn get_upval_value(
    vm: &VMState,
    cl: Option<GcRef>,
    nat: Option<GcRef>,
    idx: usize,
) -> Option<Value> {
    if let Some(cl) = cl {
        let c = vm.closure(cl)?;
        let uv = *c.upvals.get(idx)?;
        return Some(match uv {
            Some(r) => vm.upval_get(r),
            None => Value::Nil,
        });
    }
    if let Some(nat) = nat {
        let n = vm.native(nat)?;
        return n.upvals.get(idx).copied();
    }
    None
}

/// Name of upvalue `idx`, mirroring `getUpvalName`.
fn get_upval_name(vm: &VMState, cl: Option<GcRef>, _nat: Option<GcRef>, idx: usize) -> String {
    if let Some(cl) = cl {
        if let Some(c) = vm.closure(cl) {
            if let Some(p_ref) = c.proto {
                if let Some(p) = vm.proto(p_ref) {
                    if let Some(desc) = p.upvals.get(idx) {
                        return desc.name.clone();
                    }
                }
            }
        }
    }
    String::new()
}

/// Write upvalue `idx`, mirroring `setUpvalValue`.
fn set_upval_value(
    vm: &mut VMState,
    cl: Option<GcRef>,
    nat: Option<GcRef>,
    idx: usize,
    val: Value,
) -> bool {
    if let Some(cl) = cl {
        let Some(c) = vm.closure(cl) else {
            return false;
        };
        if idx >= c.upvals.len() {
            return false;
        }
        let existing = c.upvals[idx];
        let uv = match existing {
            Some(r) => r,
            None => {
                let created = vm.new_upval();
                if let Some(c) = vm.closure_mut(cl) {
                    c.upvals[idx] = Some(created);
                }
                vm.write_barrier(cl, created);
                created
            }
        };
        vm.upval_set(uv, val);
        vm.write_barrier_val(uv, val);
        if vm.closure(cl).and_then(|c| c.env).is_some() {
            vm.write_barrier_val(cl, val);
        }
        return true;
    }
    if let Some(nat) = nat {
        let Some(n) = vm.native_mut(nat) else {
            return false;
        };
        if idx >= n.upvals.len() {
            return false;
        }
        n.upvals[idx] = val;
        vm.write_barrier_val(nat, val);
        return true;
    }
    false
}

/// Build a ProtoProxy userdata around a child prototype.
fn make_proto_proxy(
    vm: &mut VMState,
    child: GcRef,
    env: Option<GcRef>,
    proto_proxy_mt: GcRef,
) -> GcRef {
    let globals = vm.globals();
    let target_env = env.unwrap_or(globals);
    let proxy = vm.new_userdata(UserdataPayload::Gc(child), 0, PROTO_PROXY_TAG);
    if let Some(u) = vm.userdata_mut(proxy) {
        u.gc_link1 = Some(child);
        u.gc_link2 = Some(target_env);
        u.metatable = Some(proto_proxy_mt);
    }
    vm.write_barrier(proxy, proto_proxy_mt);
    proxy
}

/// `debug.info` emission, mirroring `emitInfoValues`.
fn emit_info_values(
    vm: &mut VMState,
    co: GcRef,
    target_co: GcRef,
    subject: Value,
    opts: &[u8],
    out: &mut Vec<Value>,
) {
    let proxy_proto = value_proto(vm, subject);
    let mut closure: Option<GcRef> = None;
    let mut native: Option<GcRef> = None;
    let mut cur_line: i32 = -1;
    let mut resolved = false;

    if let Some(proxy) = proxy_proto {
        for &c in opts {
            match c {
                b's' | b'S' => {
                    let src = vm
                        .proto(proxy)
                        .map(|p| p.source_name.clone())
                        .unwrap_or_default();
                    let key = vm.intern_str(&src);
                    out.push(Value::String(key));
                }
                b'l' => {
                    let line = vm.proto(proxy).map_or(0, |p| p.line_defined);
                    out.push(Value::Number(line as f64));
                }
                b'n' => {
                    let name = vm
                        .proto(proxy)
                        .map(|p| p.debug_name.clone())
                        .unwrap_or_default();
                    let key = vm.intern_str(&name);
                    out.push(Value::String(key));
                }
                b'f' => out.push(subject),
                b'a' => {
                    let (np, va) = vm
                        .proto(proxy)
                        .map_or((0, false), |p| (p.num_params, p.is_vararg));
                    out.push(Value::Number(np as f64));
                    out.push(Value::Boolean(va));
                }
                b'u' => {
                    let n = vm.proto(proxy).map_or(0, |p| p.upvals.len());
                    out.push(Value::Number(n as f64));
                }
                _ => {}
            }
        }
        return;
    }

    match subject {
        Value::Closure(cl) => {
            closure = Some(cl);
            resolved = true;
        }
        Value::Native(n) => {
            native = Some(n);
            resolved = true;
        }
        Value::Number(n) => {
            let lvl = to_i32_cast(n) as i64;
            let frame_count = vm.coroutine(target_co).map_or(0, |c| c.frames.len()) as i64;
            let idx = if target_co == co {
                frame_count - 1 - lvl
            } else {
                frame_count - lvl
            };
            if idx >= 0 && idx < frame_count {
                let cf = &vm.coroutine(target_co).expect("live coroutine").frames[idx as usize];
                closure = cf.closure;
                native = cf.native;
                resolved = closure.is_some() || native.is_some();
                let pc = cf.pc;
                if let Some(cl) = closure {
                    if let Some(p_ref) = vm.closure(cl).and_then(|c| c.proto) {
                        if let Some(p) = vm.proto(p_ref) {
                            if !p.code.is_empty() {
                                let pc_idx = (pc - 1).clamp(0, p.code.len() as i32 - 1);
                                cur_line = p.code[pc_idx as usize].line;
                            }
                        }
                    }
                }
            }
        }
        _ => {}
    }

    if !resolved {
        return;
    }

    for &c in opts {
        match c {
            b's' | b'S' => {
                let text = closure
                    .and_then(|cl| vm.closure(cl))
                    .and_then(|c| c.proto)
                    .and_then(|p| vm.proto(p))
                    .map(|p| p.source_name.clone())
                    .unwrap_or_else(|| "[C]".to_string());
                let key = vm.intern_str(&text);
                out.push(Value::String(key));
            }
            b'l' => {
                let line = closure
                    .and_then(|cl| vm.closure(cl))
                    .and_then(|c| c.proto)
                    .and_then(|p| vm.proto(p))
                    .map(|p| {
                        if cur_line > 0 {
                            cur_line
                        } else {
                            p.line_defined
                        }
                    })
                    .unwrap_or(-1);
                out.push(Value::Number(line as f64));
            }
            b'n' => {
                let name = if let Some(cl) = closure {
                    vm.closure(cl)
                        .and_then(|c| c.proto)
                        .and_then(|p| vm.proto(p))
                        .map(|p| p.debug_name.clone())
                } else {
                    None
                };
                let name = match name {
                    Some(n) => n,
                    None => match native.and_then(|nat| vm.native(nat)) {
                        Some(n) => n.name.clone(),
                        None => String::new(),
                    },
                };
                let key = vm.intern_str(&name);
                out.push(Value::String(key));
            }
            b'f' => {
                if let Some(cl) = closure {
                    out.push(Value::Closure(cl));
                } else if let Some(nat) = native {
                    out.push(Value::Native(nat));
                } else {
                    out.push(Value::Nil);
                }
            }
            b'a' => {
                let (np, va) = closure
                    .and_then(|cl| vm.closure(cl))
                    .and_then(|c| c.proto)
                    .and_then(|p| vm.proto(p))
                    .map_or((0, true), |p| (p.num_params, p.is_vararg));
                out.push(Value::Number(np as f64));
                out.push(Value::Boolean(va));
            }
            b'u' => {
                let n = if let Some(cl) = closure {
                    vm.closure(cl).map_or(0, |c| c.upvals.len())
                } else if let Some(nat) = native {
                    vm.native(nat).map_or(0, |n| n.upvals.len())
                } else {
                    0
                };
                out.push(Value::Number(n as f64));
            }
            _ => {}
        }
    }
}

/// Validate a `debug.info` option string, mirroring `validateInfoOptions`.
fn validate_info_options(
    vm: &mut VMState,
    co: GcRef,
    opts: &[u8],
    fn_name: &str,
) -> Result<(), VmSignal> {
    let mut seen = [false; 256];
    for &c in opts {
        if !matches!(c, b's' | b'l' | b'n' | b'f' | b'a' | b'u') {
            return VM::new(vm).raise(
                Some(co),
                format!("invalid argument #2 to '{}' (invalid option)", fn_name),
                1,
            );
        }
        if seen[c as usize] {
            return VM::new(vm).raise(
                Some(co),
                format!("invalid argument #2 to '{}' (duplicate option)", fn_name),
                1,
            );
        }
        seen[c as usize] = true;
    }
    Ok(())
}

fn dbg_info(vm: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let mut target_co = co;
    let mut arg_start = 0i32;
    if nargs >= 1 {
        if let Value::Coroutine(r) = vm.co_get(co, base) {
            target_co = r;
            arg_start = 1;
        }
    }
    if nargs - arg_start < 1 {
        return VM::new(vm).raise(Some(co), "missing argument #1 to 'info'", 1);
    }
    let subject = vm.co_get(co, base + arg_start as usize);
    if let Value::Number(n) = subject {
        if n < 0.0 {
            return VM::new(vm).raise(Some(co), "level can't be negative", 1);
        }
    }
    let mut opts = b"slnfa".to_vec();
    if nargs - arg_start >= 2 {
        opts = require_string(vm, co, nargs, base, arg_start + 1, "debug.info")?;
        validate_info_options(vm, co, &opts, "info")?;
    }
    let mut out = Vec::new();
    emit_info_values(vm, co, target_co, subject, &opts, &mut out);
    if out.is_empty() {
        return Ok(0);
    }
    Ok(return_values(vm, co, &out))
}

fn dbg_getinfo(vm: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let mut target_co = co;
    let mut arg_start = 0i32;
    if nargs >= 1 {
        if let Value::Coroutine(r) = vm.co_get(co, base) {
            target_co = r;
            arg_start = 1;
        }
    }
    if nargs - arg_start < 1 {
        return VM::new(vm).raise(Some(co), "missing argument #1 to 'getinfo'", 1);
    }
    if nargs - arg_start >= 2 && vm.co_get(co, base + arg_start as usize + 1).is_str() {
        let opts = require_string(vm, co, nargs, base, arg_start + 1, "debug.getinfo")?;
        validate_info_options(vm, co, &opts, "getinfo")?;
        let mut out = Vec::new();
        let subject = vm.co_get(co, base + arg_start as usize);
        emit_info_values(vm, co, target_co, subject, &opts, &mut out);
        if out.is_empty() {
            return Ok(0);
        }
        return Ok(return_values(vm, co, &out));
    }

    let subject = vm.co_get(co, base + arg_start as usize);
    let mut proto: Option<GcRef> = None;
    let mut closure: Option<GcRef> = None;
    let mut native: Option<GcRef> = None;
    if let Some(pp) = value_proto(vm, subject) {
        proto = Some(pp);
    } else if let Value::Closure(cl) = subject {
        closure = Some(cl);
        proto = vm.closure(cl).and_then(|c| c.proto);
    } else if let Value::Native(n) = subject {
        native = Some(n);
    } else if let Value::Number(n) = subject {
        let lvl = to_i32_cast(n) as i64;
        if lvl < 0 {
            return VM::new(vm).raise(Some(co), "level can't be negative", 1);
        }
        let frame_count = vm.coroutine(target_co).map_or(0, |c| c.frames.len()) as i64;
        let idx = if target_co == co {
            frame_count - 1 - lvl
        } else {
            frame_count - lvl
        };
        if idx >= 0 && idx < frame_count {
            let cf = &vm.coroutine(target_co).expect("live coroutine").frames[idx as usize];
            closure = cf.closure;
            native = cf.native;
            if let Some(cl) = closure {
                proto = vm.closure(cl).and_then(|c| c.proto);
            }
        }
    }

    let info = vm.new_table(0, 12);
    vm.push_temp_root(info);
    let outcome = dbg_getinfo_table(vm, co, info, subject, proto, closure, native);
    vm.pop_temp_root(1);
    outcome
}

fn dbg_getinfo_table(
    vm: &mut VMState,
    co: GcRef,
    info: GcRef,
    subject: Value,
    proto: Option<GcRef>,
    closure: Option<GcRef>,
    native: Option<GcRef>,
) -> NativeResult {
    let func_val = if let Some(cl) = closure {
        Value::Closure(cl)
    } else if let Some(nat) = native {
        Value::Native(nat)
    } else {
        subject
    };
    raw_set_named(vm, info, "func", func_val);
    if let Some(proto) = proto {
        let (source, line, name, nups, numparams, isvararg) = match vm.proto(proto) {
            Some(p) => (
                p.source_name.clone(),
                p.line_defined,
                p.debug_name.clone(),
                p.upvals.len(),
                p.num_params,
                p.is_vararg,
            ),
            None => (String::new(), 1, String::new(), 0, 0, false),
        };
        let v = vm.intern_str(&source);
        raw_set_named(vm, info, "source", Value::String(v));
        let v = vm.intern_str(&source);
        raw_set_named(vm, info, "short_src", Value::String(v));
        raw_set_named(vm, info, "currentline", Value::Number(line as f64));
        raw_set_named(vm, info, "linedefined", Value::Number(line as f64));
        let v = vm.intern_str(&name);
        raw_set_named(vm, info, "name", Value::String(v));
        raw_set_named(vm, info, "nups", Value::Number(nups as f64));
        raw_set_named(vm, info, "numparams", Value::Number(numparams as f64));
        raw_set_named(vm, info, "is_vararg", Value::Boolean(isvararg));
        let v = vm.intern_str("Lua");
        raw_set_named(vm, info, "what", Value::String(v));
    } else {
        let v = vm.intern_str("=[C]");
        raw_set_named(vm, info, "source", Value::String(v));
        let v = vm.intern_str("[C]");
        raw_set_named(vm, info, "short_src", Value::String(v));
        raw_set_named(vm, info, "currentline", Value::Number(-1.0));
        raw_set_named(vm, info, "linedefined", Value::Number(-1.0));
        let name = native.and_then(|n| vm.native(n)).map(|n| n.name.clone());
        let v = vm.intern_str(name.as_deref().unwrap_or(""));
        raw_set_named(vm, info, "name", Value::String(v));
        let nups = native
            .and_then(|n| vm.native(n))
            .map_or(0.0, |n| n.upvals.len() as f64);
        raw_set_named(vm, info, "nups", Value::Number(nups));
        raw_set_named(vm, info, "numparams", Value::Number(0.0));
        raw_set_named(vm, info, "is_vararg", Value::Boolean(true));
        let v = vm.intern_str("C");
        raw_set_named(vm, info, "what", Value::String(v));
    }
    Ok(return_values(vm, co, &[Value::Table(info)]))
}

fn dbg_traceback(vm: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let mut target_co = co;
    let mut arg_idx = 0i32;
    if nargs >= 1 {
        if let Value::Coroutine(r) = vm.co_get(co, base) {
            target_co = r;
            arg_idx = 1;
        }
    }
    let mut msg: Vec<u8> = Vec::new();
    if arg_idx < nargs {
        let arg = vm.co_get(co, base + arg_idx as usize);
        if !arg.is_nil() {
            if !arg.is_str() && !arg.is_num() {
                return Ok(return_values(vm, co, &[arg]));
            }
            msg = require_string(vm, co, nargs, base, arg_idx, "debug.traceback")?;
        }
    }
    let level_arg = if arg_idx + 1 < nargs {
        vm.co_get(co, base + (arg_idx + 1) as usize)
    } else {
        Value::Nil
    };
    let mut level = if let Value::Number(n) = level_arg {
        to_i32_cast(n)
    } else if target_co == co {
        1
    } else {
        0
    };
    if level < 0 {
        level = 0;
    }
    // The running native debug.traceback frame is not a Lua stack level in
    // Luau; skip it in addition to the caller-requested level.
    let top_is_native = vm
        .coroutine(target_co)
        .and_then(|c| c.frames.last())
        .is_some_and(|f| f.native.is_some());
    if target_co == co && top_is_native {
        level += 1;
    }
    let header = String::from_utf8_lossy(&msg).into_owned();
    let tb = VM::new(vm).build_traceback(Some(target_co), &header, level);
    let key = vm.intern_str(&tb);
    Ok(return_values(vm, co, &[Value::String(key)]))
}

/// Resolve a debug subject, raising `invalid argument #1 to '<fn>'` on
/// failure. Returns the closure and native halves.
fn resolve_or_raise(
    vm: &mut VMState,
    co: GcRef,
    subject: Value,
    fn_name: &str,
) -> Result<(Option<GcRef>, Option<GcRef>), VmSignal> {
    let (cl, nat, ok) = resolve_debug_func(vm, co, subject);
    if !ok {
        return VM::new(vm).raise(Some(co), format!("invalid argument #1 to '{}'", fn_name), 1);
    }
    Ok((cl, nat))
}

fn dbg_getconstants(vm: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    if nargs < 1 {
        return VM::new(vm).raise(Some(co), "missing argument #1 to 'debug.getconstants'", 1);
    }
    let subject = vm.co_get(co, base);
    let pp = value_proto(vm, subject);
    let (cl, _nat) = if pp.is_none() {
        resolve_or_raise(vm, co, subject, "debug.getconstants")?
    } else {
        (None, None)
    };
    let proto = pp.or_else(|| cl.and_then(|c| vm.closure(c)).and_then(|c| c.proto));
    let Some(proto) = proto else {
        return VM::new(vm).raise(Some(co), "cannot get constants of a C function", 1);
    };
    let k = vm.proto(proto).map(|p| p.k.clone()).unwrap_or_default();
    let t = vm.new_table(k.len(), 0);
    vm.push_temp_root(t);
    for (i, val) in k.iter().enumerate() {
        vm.table_set(t, Value::Number((i + 1) as f64), *val);
        vm.write_barrier_val(t, *val);
    }
    vm.pop_temp_root(1);
    Ok(return_values(vm, co, &[Value::Table(t)]))
}

fn dbg_getconstant(vm: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    if nargs < 2 {
        return VM::new(vm).raise(Some(co), "missing arguments to 'debug.getconstant'", 1);
    }
    let subject = vm.co_get(co, base);
    let pp = value_proto(vm, subject);
    let (cl, _nat) = if pp.is_none() {
        resolve_or_raise(vm, co, subject, "debug.getconstant")?
    } else {
        (None, None)
    };
    let proto = pp.or_else(|| cl.and_then(|c| vm.closure(c)).and_then(|c| c.proto));
    let Some(proto) = proto else {
        return VM::new(vm).raise(Some(co), "cannot get constants of a C function", 1);
    };
    let idx = require_num_arg(vm, co, nargs, base, 1, "debug.getconstant")? as i64;
    let count = vm.proto(proto).map_or(0, |p| p.k.len());
    if idx < 1 || idx as u64 > count as u64 {
        return VM::new(vm).raise(Some(co), "constant index out of range", 1);
    }
    let val = vm
        .proto(proto)
        .and_then(|p| p.k.get((idx - 1) as usize))
        .copied()
        .unwrap_or(Value::Nil);
    Ok(return_values(vm, co, &[val]))
}

fn dbg_setconstant(vm: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    if nargs < 3 {
        return VM::new(vm).raise(Some(co), "missing arguments to 'debug.setconstant'", 1);
    }
    let subject = vm.co_get(co, base);
    let pp = value_proto(vm, subject);
    let (cl, _nat) = if pp.is_none() {
        resolve_or_raise(vm, co, subject, "debug.setconstant")?
    } else {
        (None, None)
    };
    let proto = pp.or_else(|| cl.and_then(|c| vm.closure(c)).and_then(|c| c.proto));
    let Some(proto) = proto else {
        return VM::new(vm).raise(Some(co), "cannot set constants of a C function", 1);
    };
    let idx = require_num_arg(vm, co, nargs, base, 1, "debug.setconstant")? as i64;
    let count = vm.proto(proto).map_or(0, |p| p.k.len());
    if idx < 1 || idx as u64 > count as u64 {
        return VM::new(vm).raise(Some(co), "constant index out of range", 1);
    }
    let new_val = vm.co_get(co, base + 2);
    let old_type = vm
        .proto(proto)
        .and_then(|p| p.k.get((idx - 1) as usize))
        .map(|v| v.val_type());
    if old_type != Some(new_val.val_type()) {
        return VM::new(vm).raise(Some(co), "constant type mismatch", 1);
    }
    if let Some(p) = vm.proto_mut(proto) {
        p.k[(idx - 1) as usize] = new_val;
    }
    vm.write_barrier_val(proto, new_val);
    Ok(0)
}

fn dbg_getupvalues(vm: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    if nargs < 1 {
        return VM::new(vm).raise(Some(co), "missing argument #1 to 'debug.getupvalues'", 1);
    }
    let subject = vm.co_get(co, base);
    let (cl, nat) = resolve_or_raise(vm, co, subject, "debug.getupvalues")?;
    let has_proto = cl
        .and_then(|c| vm.closure(c))
        .is_some_and(|c| c.proto.is_some());
    if !has_proto {
        return VM::new(vm).raise(Some(co), "cannot get upvalues of a C function", 1);
    }
    let count = get_upval_count(vm, cl, nat);
    let t = vm.new_table(count, 0);
    vm.push_temp_root(t);
    for i in 0..count {
        let val = get_upval_value(vm, cl, nat, i).unwrap_or(Value::Nil);
        vm.table_set(t, Value::Number((i + 1) as f64), val);
        vm.write_barrier_val(t, val);
    }
    vm.pop_temp_root(1);
    Ok(return_values(vm, co, &[Value::Table(t)]))
}

fn dbg_getupvalue(vm: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    if nargs < 2 {
        return VM::new(vm).raise(Some(co), "missing arguments to 'debug.getupvalue'", 1);
    }
    let subject = vm.co_get(co, base);
    let (cl, nat) = resolve_or_raise(vm, co, subject, "debug.getupvalue")?;
    let has_proto = cl
        .and_then(|c| vm.closure(c))
        .is_some_and(|c| c.proto.is_some());
    if !has_proto {
        return VM::new(vm).raise(Some(co), "cannot get upvalue of a C function", 1);
    }
    let idx = require_num_arg(vm, co, nargs, base, 1, "debug.getupvalue")? as i64;
    if idx < 1 {
        return VM::new(vm).raise(Some(co), "upvalue index out of range", 1);
    }
    match get_upval_value(vm, cl, nat, (idx - 1) as usize) {
        Some(val) => Ok(return_values(vm, co, &[val])),
        None => VM::new(vm).raise(Some(co), "upvalue index out of range", 1),
    }
}

fn dbg_setupvalue(vm: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    if nargs < 3 {
        return VM::new(vm).raise(Some(co), "missing arguments to 'debug.setupvalue'", 1);
    }
    let subject = vm.co_get(co, base);
    let (cl, nat) = resolve_or_raise(vm, co, subject, "debug.setupvalue")?;
    let has_proto = cl
        .and_then(|c| vm.closure(c))
        .is_some_and(|c| c.proto.is_some());
    if !has_proto {
        return VM::new(vm).raise(Some(co), "cannot set upvalue of a C function", 1);
    }
    let idx = require_num_arg(vm, co, nargs, base, 1, "debug.setupvalue")? as i64;
    let val = vm.co_get(co, base + 2);
    if idx < 1 || !set_upval_value(vm, cl, nat, (idx - 1) as usize, val) {
        return VM::new(vm).raise(Some(co), "upvalue index out of range", 1);
    }
    Ok(0)
}

fn upvalues_iter(vm: &mut VMState, co: GcRef, state: GcRef) -> NativeResult {
    let fn_key = vm.intern_str("fn");
    let fn_val = vm.table_get(state, Value::String(fn_key));
    let fcl = if let Value::Closure(r) = fn_val {
        Some(r)
    } else {
        None
    };
    let fnat = if let Value::Native(r) = fn_val {
        Some(r)
    } else {
        None
    };
    if fcl.is_none() && fnat.is_none() {
        return Ok(0);
    }
    let idx_key = vm.intern_str("idx");
    let idx_val = vm.table_get(state, Value::String(idx_key));
    let cur = match idx_val {
        Value::Number(n) if n >= 0.0 => n,
        _ => 0.0,
    };
    let next = cur as usize + 1;
    let idx_key = vm.intern_str("idx");
    vm.table_set(state, Value::String(idx_key), Value::Number(next as f64));
    if next > get_upval_count(vm, fcl, fnat) {
        return Ok(0);
    }
    let val = get_upval_value(vm, fcl, fnat, next - 1).unwrap_or(Value::Nil);
    let name = get_upval_name(vm, fcl, fnat, next - 1);
    let name_key = vm.intern_str(&name);
    Ok(return_values(
        vm,
        co,
        &[Value::Number(next as f64), Value::String(name_key), val],
    ))
}

fn dbg_upvalues(vm: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    if nargs < 1 {
        return VM::new(vm).raise(Some(co), "missing argument #1 to 'debug.upvalues'", 1);
    }
    let subject = vm.co_get(co, base);
    let (cl, nat) = resolve_or_raise(vm, co, subject, "debug.upvalues")?;
    let target = match (cl, nat) {
        (Some(c), _) => Value::Closure(c),
        (None, Some(n)) => Value::Native(n),
        _ => Value::Nil,
    };
    let state = vm.new_table(0, 4);
    vm.push_temp_root(state);
    raw_set_named(vm, state, "fn", target);
    raw_set_named(vm, state, "idx", Value::Number(0.0));
    let iter = vm.new_native(
        "debug.upvalues_iter",
        NativeFunc::Dynamic(Rc::new(
            move |s2: &mut VMState, co2: GcRef, _n: i32, _b: usize| upvalues_iter(s2, co2, state),
        )),
    );
    if let Some(n) = vm.native_mut(iter) {
        n.captures.push(Value::Table(state));
    }
    vm.write_barrier(iter, state);
    vm.pop_temp_root(1);
    Ok(return_values(vm, co, &[Value::Native(iter)]))
}

fn dbg_getprotos(vm: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    if nargs < 1 {
        return VM::new(vm).raise(Some(co), "missing argument #1 to 'debug.getprotos'", 1);
    }
    let subject = vm.co_get(co, base);
    if value_proto(vm, subject).is_some() {
        let t = vm.new_table(0, 0);
        return Ok(return_values(vm, co, &[Value::Table(t)]));
    }
    let (cl, _nat) = resolve_or_raise(vm, co, subject, "debug.getprotos")?;
    let Some(cl) = cl else {
        return VM::new(vm).raise(Some(co), "cannot get protos of a C function", 1);
    };
    let Some(proto_ref) = vm.closure(cl).and_then(|c| c.proto) else {
        return VM::new(vm).raise(Some(co), "cannot get protos of a C function", 1);
    };
    let Some(proxy_mt) = proto_proxy_metatable(vm) else {
        return VM::new(vm).raise(Some(co), "cannot get protos of a C function", 1);
    };
    let env = vm.closure(cl).and_then(|c| c.env);
    let protos = vm
        .proto(proto_ref)
        .map(|p| p.protos.clone())
        .unwrap_or_default();
    let t = vm.new_table(protos.len(), 0);
    vm.push_temp_root(t);
    for (i, child) in protos.iter().enumerate() {
        let proxy = make_proto_proxy(vm, *child, env, proxy_mt);
        vm.table_set(t, Value::Number((i + 1) as f64), Value::Userdata(proxy));
        vm.write_barrier(t, proxy);
    }
    vm.pop_temp_root(1);
    Ok(return_values(vm, co, &[Value::Table(t)]))
}

/// The ProtoProxy metatable stored in the registry.
fn proto_proxy_metatable(vm: &mut VMState) -> Option<GcRef> {
    let registry = vm.registry();
    let key = vm.intern_str("__clvm_proto_proxy_mt");
    match vm.table_get(registry, Value::String(key)) {
        Value::Table(t) => Some(t),
        _ => None,
    }
}

fn dbg_getproto(vm: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    if nargs < 2 {
        return VM::new(vm).raise(Some(co), "missing arguments to 'debug.getproto'", 1);
    }
    let subject = vm.co_get(co, base);
    if value_proto(vm, subject).is_some() {
        return VM::new(vm).raise(Some(co), "cannot get proto of a ProtoProxy", 1);
    }
    let (cl, _nat) = resolve_or_raise(vm, co, subject, "debug.getproto")?;
    let Some(cl) = cl else {
        return VM::new(vm).raise(Some(co), "cannot get protos of a C function", 1);
    };
    let Some(proto_ref) = vm.closure(cl).and_then(|c| c.proto) else {
        return VM::new(vm).raise(Some(co), "cannot get protos of a C function", 1);
    };
    let idx = require_num_arg(vm, co, nargs, base, 1, "debug.getproto")? as i64;
    let protos = vm
        .proto(proto_ref)
        .map(|p| p.protos.clone())
        .unwrap_or_default();
    if idx < 1 || idx as u64 > protos.len() as u64 {
        return VM::new(vm).raise(Some(co), "proto index out of range", 1);
    }
    let child = protos[(idx - 1) as usize];
    let active = nargs >= 3 && vm.co_get(co, base + 2).truthy();
    if active {
        let t = vm.new_table(0, 0);
        vm.push_temp_root(t);
        let mut n = 1usize;
        let mut cur = vm.all_objects;
        while let Some(obj) = cur {
            let next = vm.header(obj).and_then(|h| h.next);
            if vm.kind_of(obj) == Some(GcKind::Closure) {
                let is_child = vm.closure(obj).is_some_and(|c| c.proto == Some(child));
                if is_child {
                    vm.table_set(t, Value::Number(n as f64), Value::Closure(obj));
                    vm.write_barrier(t, obj);
                    n += 1;
                }
            }
            cur = next;
        }
        if n == 1 {
            let globals = vm.globals();
            let env = vm.closure(cl).and_then(|c| c.env).unwrap_or(globals);
            let synthetic = vm.new_closure(Some(child), Some(env));
            vm.table_set(t, Value::Number(1.0), Value::Closure(synthetic));
            vm.write_barrier(t, synthetic);
        }
        vm.pop_temp_root(1);
        return Ok(return_values(vm, co, &[Value::Table(t)]));
    }
    let Some(proxy_mt) = proto_proxy_metatable(vm) else {
        return VM::new(vm).raise(Some(co), "cannot get protos of a C function", 1);
    };
    let env = vm.closure(cl).and_then(|c| c.env);
    let proxy = make_proto_proxy(vm, child, env, proxy_mt);
    Ok(return_values(vm, co, &[Value::Userdata(proxy)]))
}

fn dbg_getstack(vm: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let mut target_co = co;
    let mut arg = 0i32;
    if nargs >= 1 {
        if let Value::Coroutine(r) = vm.co_get(co, base) {
            target_co = r;
            arg = 1;
        }
    }
    let lvl_d = require_num_arg(vm, co, nargs, base, arg, "debug.getstack")?;
    let level = to_i32_cast(lvl_d) as i64;
    if level < 0 {
        return VM::new(vm).raise(Some(co), "level can't be negative", 1);
    }
    let frame_count = vm.coroutine(target_co).map_or(0, |c| c.frames.len()) as i64;
    let frame_idx = if target_co == co {
        frame_count - 1 - level
    } else {
        frame_count - level
    };
    if frame_idx < 0 || frame_idx >= frame_count {
        return VM::new(vm).raise(Some(co), "invalid level in 'debug.getstack'", 1);
    }
    let (cf_base, slots) = {
        let cf = &vm.coroutine(target_co).expect("live coroutine").frames[frame_idx as usize];
        let Some(closure) = cf.closure else {
            return VM::new(vm).raise(Some(co), "level points to a C function", 1);
        };
        let Some(proto_ref) = vm.closure(closure).and_then(|c| c.proto) else {
            return VM::new(vm).raise(Some(co), "level points to a C function", 1);
        };
        let max_stack = vm.proto(proto_ref).map_or(0, |p| p.max_stack_size);
        (cf.base, max_stack.max(0) as usize)
    };
    let idx_arg = if arg + 1 < nargs {
        vm.co_get(co, base + (arg + 1) as usize)
    } else {
        Value::Nil
    };
    if !idx_arg.is_nil() {
        let idx = require_num_arg(vm, co, nargs, base, arg + 1, "debug.getstack")? as i64;
        if idx < 1 || idx as u64 > slots as u64 {
            return VM::new(vm).raise(Some(co), "stack index out of range", 1);
        }
        let abs_idx = cf_base + (idx - 1) as usize;
        let stack_size = vm.co_stack(target_co).map_or(0, |s| s.len());
        if abs_idx >= stack_size {
            return VM::new(vm).raise(Some(co), "stack index out of range", 1);
        }
        let val = vm.co_get(target_co, abs_idx);
        return Ok(return_values(vm, co, &[val]));
    }
    let t = vm.new_table(slots, 0);
    vm.push_temp_root(t);
    for i in 0..slots {
        let abs_idx = cf_base + i;
        let val = vm
            .co_stack(target_co)
            .and_then(|s| s.get(abs_idx).copied())
            .unwrap_or(Value::Nil);
        vm.table_set(t, Value::Number((i + 1) as f64), val);
        vm.write_barrier_val(t, val);
    }
    vm.pop_temp_root(1);
    Ok(return_values(vm, co, &[Value::Table(t)]))
}

fn dbg_setstack(vm: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let mut target_co = co;
    let mut arg = 0i32;
    if nargs >= 1 {
        if let Value::Coroutine(r) = vm.co_get(co, base) {
            target_co = r;
            arg = 1;
        }
    }
    let level = to_i32_cast(require_num_arg(vm, co, nargs, base, arg, "debug.setstack")?);
    let idx = require_num_arg(vm, co, nargs, base, arg + 1, "debug.setstack")? as i64;
    if arg + 2 >= nargs {
        return VM::new(vm).raise(Some(co), "missing value argument to 'debug.setstack'", 1);
    }
    let frame_count = vm.coroutine(target_co).map_or(0, |c| c.frames.len()) as i64;
    let frame_idx = if target_co == co {
        frame_count - 1 - level as i64
    } else {
        frame_count - level as i64
    };
    if frame_idx < 0 || frame_idx >= frame_count {
        return VM::new(vm).raise(Some(co), "invalid level in 'debug.setstack'", 1);
    }
    let cf_base = {
        let cf = &vm.coroutine(target_co).expect("live coroutine").frames[frame_idx as usize];
        let Some(closure) = cf.closure else {
            return VM::new(vm).raise(Some(co), "no Lua stack frame at given level", 1);
        };
        let Some(proto_ref) = vm.closure(closure).and_then(|c| c.proto) else {
            return VM::new(vm).raise(Some(co), "no Lua stack frame at given level", 1);
        };
        let max_stack = vm.proto(proto_ref).map_or(0, |p| p.max_stack_size).max(0);
        if idx < 1 || idx as u64 > max_stack as u64 {
            return VM::new(vm).raise(Some(co), "stack index out of range", 1);
        }
        cf.base
    };
    let abs_idx = cf_base + (idx - 1) as usize;
    let stack_size = vm.co_stack(target_co).map_or(0, |s| s.len());
    if abs_idx >= stack_size {
        return VM::new(vm).raise(Some(co), "stack index out of range", 1);
    }
    let val = vm.co_get(co, base + (arg + 2) as usize);
    if let Some(slot) = vm.co_stack_mut(target_co).and_then(|s| s.get_mut(abs_idx)) {
        *slot = val;
    }
    vm.write_barrier_val(target_co, val);
    Ok(0)
}

fn dbg_getmetatable(vm: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    if nargs < 1 {
        return VM::new(vm).raise(Some(co), "missing argument #1 to 'debug.getmetatable'", 1);
    }
    let v = vm.co_get(co, base);
    match vm.get_metatable(v) {
        Some(mt) => Ok(return_values(vm, co, &[Value::Table(mt)])),
        None => Ok(return_values(vm, co, &[Value::Nil])),
    }
}

fn dbg_setmetatable(vm: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    if nargs < 2 {
        return VM::new(vm).raise(Some(co), "missing arguments to 'debug.setmetatable'", 1);
    }
    let first = vm.co_get(co, base);
    let second = vm.co_get(co, base + 1);
    if !second.is_nil() && !second.is_tab() {
        return VM::new(vm).raise(
            Some(co),
            "bad argument #2 to 'debug.setmetatable' (nil or table expected)",
            1,
        );
    }
    let mt = if let Value::Table(t) = second {
        Some(t)
    } else {
        None
    };
    match first {
        Value::Table(t) => {
            if let Some(tab) = vm.table_mut(t) {
                tab.metatable = mt;
            }
            if let Some(mt) = mt {
                vm.write_barrier(t, mt);
            }
        }
        Value::Userdata(u) => {
            if let Some(ud) = vm.userdata_mut(u) {
                ud.metatable = mt;
            }
            if let Some(mt) = mt {
                vm.write_barrier(u, mt);
            }
        }
        Value::String(_) => vm.string_metatable = mt,
        Value::Number(_) => vm.number_metatable = mt,
        Value::Boolean(_) => vm.boolean_metatable = mt,
        Value::Vector(_) => vm.vector_metatable = mt,
        Value::Buffer(_) => vm.buffer_metatable = mt,
        Value::Coroutine(_) => vm.coroutine_metatable = mt,
        Value::Closure(_) | Value::Native(_) => vm.function_metatable = mt,
        _ => {}
    }
    Ok(return_values(vm, co, &[first]))
}

fn dbg_sethook(vm: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let mut arg = 0i32;
    if nargs >= 1 {
        if let Value::Coroutine(_) = vm.co_get(co, base) {
            arg = 1;
        }
    }
    if arg >= nargs || vm.co_get(co, base + arg as usize).is_nil() {
        vm.debug_hook_fn = Value::Nil;
        vm.debug_hook_mask.clear();
        vm.debug_hook_count = 0;
        vm.debug_hook_counter = 0;
        return Ok(0);
    }
    let hook = vm.co_get(co, base + arg as usize);
    if !hook.is_callable() {
        return VM::new(vm).raise(
            Some(co),
            "bad argument to 'debug.sethook' (function expected)",
            1,
        );
    }
    let mask = if arg + 1 < nargs && !vm.co_get(co, base + (arg + 1) as usize).is_nil() {
        require_string(vm, co, nargs, base, arg + 1, "debug.sethook")?
    } else {
        Vec::new()
    };
    let mut count = 0i32;
    if arg + 2 < nargs && !vm.co_get(co, base + (arg + 2) as usize).is_nil() {
        count = to_i32_cast(require_num_arg(
            vm,
            co,
            nargs,
            base,
            arg + 2,
            "debug.sethook",
        )?);
        if count < 0 {
            count = 0;
        }
    }
    vm.debug_hook_fn = hook;
    vm.debug_hook_mask = String::from_utf8_lossy(&mask).into_owned();
    vm.debug_hook_count = count;
    vm.debug_hook_counter = 0;
    Ok(0)
}

fn dbg_gethook(vm: &mut VMState, co: GcRef, _nargs: i32, _base: usize) -> NativeResult {
    if vm.debug_hook_fn.is_nil() {
        let empty = vm.intern_str("");
        return Ok(return_values(
            vm,
            co,
            &[Value::Nil, Value::String(empty), Value::Number(0.0)],
        ));
    }
    let hook = vm.debug_hook_fn;
    let mask = vm.debug_hook_mask.clone();
    let count = vm.debug_hook_count;
    let key = vm.intern_str(&mask);
    Ok(return_values(
        vm,
        co,
        &[hook, Value::String(key), Value::Number(count as f64)],
    ))
}

fn dbg_getregistry(vm: &mut VMState, co: GcRef, _nargs: i32, _base: usize) -> NativeResult {
    let registry = vm.registry();
    Ok(return_values(vm, co, &[Value::Table(registry)]))
}

/// Register the `debug` library, its ProtoProxy metatable and the global
/// aliases the Roblox executor environments expose.
fn open_debug_lib(vm: &mut VMState) {
    let proto_proxy_mt = vm.new_table(0, 8);
    let type_key = vm.intern_str("ProtoProxy");
    raw_set_named(vm, proto_proxy_mt, "__type", Value::String(type_key));
    let index_fn = vm.new_native_fn("ProtoProxy.__index", proto_proxy_index);
    raw_set_named(vm, proto_proxy_mt, "__index", Value::Native(index_fn));
    let call_fn = vm.new_native_fn("ProtoProxy.__call", proto_proxy_call);
    raw_set_named(vm, proto_proxy_mt, "__call", Value::Native(call_fn));
    let tostring_fn = vm.new_native_fn("ProtoProxy.__tostring", proto_proxy_tostring);
    raw_set_named(vm, proto_proxy_mt, "__tostring", Value::Native(tostring_fn));
    let registry = vm.registry();
    raw_set_named(
        vm,
        registry,
        "__clvm_proto_proxy_mt",
        Value::Table(proto_proxy_mt),
    );
    vm.write_barrier_val(registry, Value::Table(proto_proxy_mt));

    let dbg_lib = vm.new_table(0, 32);
    register_lib_func(vm, dbg_lib, "info", dbg_info);
    register_lib_func(vm, dbg_lib, "getinfo", dbg_getinfo);
    register_lib_func(vm, dbg_lib, "traceback", dbg_traceback);
    register_lib_func(vm, dbg_lib, "getconstants", dbg_getconstants);
    register_lib_func(vm, dbg_lib, "getconstant", dbg_getconstant);
    register_lib_func(vm, dbg_lib, "setconstant", dbg_setconstant);
    register_lib_func(vm, dbg_lib, "getupvalues", dbg_getupvalues);
    register_lib_func(vm, dbg_lib, "getupvalue", dbg_getupvalue);
    register_lib_func(vm, dbg_lib, "setupvalue", dbg_setupvalue);
    register_lib_func(vm, dbg_lib, "upvalues", dbg_upvalues);
    register_lib_func(vm, dbg_lib, "getprotos", dbg_getprotos);
    register_lib_func(vm, dbg_lib, "getproto", dbg_getproto);
    register_lib_func(vm, dbg_lib, "getstack", dbg_getstack);
    register_lib_func(vm, dbg_lib, "setstack", dbg_setstack);
    register_lib_func(vm, dbg_lib, "getmetatable", dbg_getmetatable);
    register_lib_func(vm, dbg_lib, "setmetatable", dbg_setmetatable);
    register_lib_func(vm, dbg_lib, "sethook", dbg_sethook);
    register_lib_func(vm, dbg_lib, "gethook", dbg_gethook);
    register_lib_func(vm, dbg_lib, "getregistry", dbg_getregistry);
    table_set_global(vm, vm.globals(), "debug", Value::Table(dbg_lib));

    // Roblox executor environments expose the debug extension functions as
    // global aliases as well as under the debug table.
    const DEBUG_ALIASES: [&str; 11] = [
        "getinfo",
        "getconstant",
        "getconstants",
        "setconstant",
        "getupvalue",
        "getupvalues",
        "setupvalue",
        "getproto",
        "getprotos",
        "getstack",
        "setstack",
    ];
    for alias in DEBUG_ALIASES {
        let key = vm.intern_str(alias);
        let f = vm.table_get(dbg_lib, Value::String(key));
        if !f.is_nil() {
            let globals = vm.globals();
            vm.table_set(globals, Value::String(key), f);
            vm.write_barrier(globals, key);
            vm.write_barrier_val(globals, f);
        }
    }
}

/// `ProtoProxy.__index`: exposes `CodeHash`.
fn proto_proxy_index(vm: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    if nargs < 2 {
        return Ok(0);
    }
    let arg1 = vm.co_get(co, base + 1);
    let Value::String(name) = arg1 else {
        return Ok(0);
    };
    let Some(p) = value_proto(vm, vm.co_get(co, base)) else {
        return Ok(0);
    };
    let name = vm
        .string_bytes(name)
        .map(|b| b.to_vec())
        .unwrap_or_default();
    if name == b"CodeHash" {
        let mut h: u32 = 2_166_136_261;
        let mix = |h: &mut u32, x: u32| {
            *h ^= x;
            *h = h.wrapping_mul(16_777_619);
        };
        mix(&mut h, p.raw() as u32);
        mix(&mut h, (p.raw() >> 32) as u32);
        let (code_len, insns) = match vm.proto(p) {
            Some(pr) => (
                pr.code.len(),
                pr.code
                    .iter()
                    .map(|ins| (ins.op as u32, ins.a, ins.b, ins.c))
                    .collect::<Vec<_>>(),
            ),
            None => (0, Vec::new()),
        };
        mix(&mut h, code_len as u32);
        for (op, a, b, c) in insns {
            mix(&mut h, op);
            mix(&mut h, (a as u32) ^ ((b as u32) << 8) ^ ((c as u32) << 16));
        }
        return Ok(return_values(vm, co, &[Value::Number((h as i32) as f64)]));
    }
    Ok(0)
}

/// `ProtoProxy.__call`: callable but always returns zero values.
fn proto_proxy_call(vm: &mut VMState, co: GcRef, _nargs: i32, _base: usize) -> NativeResult {
    Ok(return_values(vm, co, &[]))
}

/// `ProtoProxy.__tostring`.
fn proto_proxy_tostring(vm: &mut VMState, co: GcRef, _nargs: i32, _base: usize) -> NativeResult {
    let key = vm.intern_str("ProtoProxy");
    Ok(return_values(vm, co, &[Value::String(key)]))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Compare formatted bytes without relying on array-to-slice coercions.
    fn eq_bytes(got: Vec<u8>, want: &[u8]) {
        assert_eq!(got.as_slice(), want);
    }

    #[test]
    fn match_class_follows_c_locale() {
        assert!(match_class(b'a', b'a'));
        assert!(!match_class(b'1', b'a'));
        assert!(match_class(b'A', b'a'));
        assert!(!match_class(b'A', b'A'));
        assert!(match_class(b'1', b'd'));
        // The vertical tab is C whitespace even though Rust omits it.
        assert!(match_class(b'\x0b', b's'));
        assert!(!match_class(b' ', b'x'));
        assert!(match_class(0, b'z'));
        assert!(!match_class(1, b'z'));
        assert!(match_class(b'!', b'p'));
        assert!(!match_class(b'a', b'p'));
        // A class char that is not a letter matches itself literally.
        assert!(match_class(b'?', b'?'));
        assert!(!match_class(b'a', b'?'));
    }

    #[test]
    fn relative_positions_clamp() {
        assert_eq!(relative_string_pos(1, 5), 1);
        assert_eq!(relative_string_pos(-1, 5), 5);
        assert_eq!(relative_string_pos(-5, 5), 1);
        assert_eq!(relative_string_pos(-6, 5), 0);
        assert_eq!(relative_string_pos(0, 5), 0);
    }

    #[test]
    fn uint32_reduction_matches_c() {
        assert_eq!(to_uint32(-1.0), u32::MAX);
        assert_eq!(to_uint32(4_294_967_296.0), 0);
        assert_eq!(to_uint32(4_294_967_297.0), 1);
        assert_eq!(to_uint32(-4_294_967_297.0), u32::MAX);
        assert_eq!(to_uint32(1.9), 1);
    }

    #[test]
    fn printf_integer_specs() {
        let f = PrintFlags::default();
        eq_bytes(printf_integer(f, 0, None, b'd', 42, 511), b"42");
        eq_bytes(printf_integer(f, 5, None, b'd', 42, 511), b"   42");
        eq_bytes(
            printf_integer(f, 5, None, b'd', (-42i64) as u64, 511),
            b"  -42",
        );
        let z = PrintFlags {
            zero: true,
            ..PrintFlags::default()
        };
        eq_bytes(
            printf_integer(z, 5, None, b'd', (-42i64) as u64, 511),
            b"-0042",
        );
        let h = PrintFlags {
            hash: true,
            ..PrintFlags::default()
        };
        eq_bytes(printf_integer(h, 0, None, b'x', 255, 511), b"0xff");
        eq_bytes(printf_integer(h, 0, None, b'o', 8, 511), b"010");
        // Precision zero with a zero value prints no digits at all.
        eq_bytes(printf_integer(f, 0, Some(0), b'd', 0, 511), b"");
        // The 512-byte C buffer caps the output.
        assert_eq!(printf_integer(f, 1000, None, b'd', 1, 511).len(), 511);
    }

    #[test]
    fn printf_float_specs() {
        let f = PrintFlags::default();
        eq_bytes(printf_float(f, 0, None, b'f', 1.5, 511), b"1.500000");
        eq_bytes(printf_float(f, 0, Some(2), b'f', 1.25, 511), b"1.25");
        eq_bytes(printf_float(f, 0, None, b'e', 1234.5, 511), b"1.234500e+03");
        eq_bytes(printf_float(f, 0, None, b'g', 1_000_000.0, 511), b"1e+06");
        eq_bytes(printf_float(f, 0, None, b'g', 100_000.0, 511), b"100000");
        eq_bytes(printf_float(f, 0, None, b'G', 1e20, 511), b"1E+20");
        eq_bytes(printf_float(f, 0, Some(0), b'f', 2.0, 511), b"2");
        let h = PrintFlags {
            hash: true,
            ..PrintFlags::default()
        };
        eq_bytes(printf_float(h, 0, Some(0), b'f', 2.0, 511), b"2.");
        eq_bytes(printf_float(f, 0, None, b'f', f64::INFINITY, 511), b"inf");
        eq_bytes(printf_float(f, 0, None, b'f', f64::NAN, 511), b"nan");
        eq_bytes(
            printf_float(f, 0, None, b'f', f64::NEG_INFINITY, 511),
            b"-inf",
        );
    }

    #[test]
    fn printf_string_specs() {
        let f = PrintFlags::default();
        eq_bytes(printf_string(f, 0, None, b"hi", 511), b"hi");
        eq_bytes(printf_string(f, 4, None, b"hi", 511), b"  hi");
        eq_bytes(printf_string(f, 0, Some(1), b"hi", 511), b"h");
        let z = PrintFlags {
            zero: true,
            ..PrintFlags::default()
        };
        // MSVC zero-pads `%s`; the port keeps that.
        eq_bytes(printf_string(z, 5, None, b"ab", 511), b"000ab");
    }

    #[test]
    fn civil_time_round_trips() {
        for days in [
            -100_000i64,
            -719_468,
            -1,
            0,
            1,
            59,
            60,
            11_016,
            20_000,
            100_000,
        ] {
            let (y, m, d) = civil_from_days(days);
            assert_eq!(days_from_civil(y, m as i64, d as i64), days);
        }
        let tm = gmtime(0);
        assert_eq!((tm.year, tm.mon, tm.mday), (70, 0, 1));
        assert_eq!(tm.wday, 4);
        // 2000-02-29, a leap day.
        let tm = gmtime(951_782_400);
        assert_eq!((tm.year + 1900, tm.mon + 1, tm.mday), (2000, 2, 29));
        assert_eq!(timegm(&tm), 951_782_400);
    }

    #[test]
    fn strftime_known_values() {
        let tm = gmtime(0);
        eq_bytes(
            strftime(b"%Y-%m-%d %H:%M:%S", &tm, "UTC"),
            b"1970-01-01 00:00:00",
        );
        eq_bytes(
            strftime(b"%a %A %b %B", &tm, "UTC"),
            b"Thu Thursday Jan January",
        );
        eq_bytes(strftime(b"%j %p %y %C", &tm, "UTC"), b"001 AM 70 19");
        eq_bytes(strftime(b"%c", &tm, "UTC"), b"Thu Jan  1 00:00:00 1970");
        eq_bytes(strftime(b"%Q", &tm, "UTC"), b"%Q");
        eq_bytes(strftime(b"%%", &tm, "UTC"), b"%");
        eq_bytes(strftime(b"%Z", &tm, "UTC"), b"UTC");
        // 1970-01-04 is a Sunday.
        let tm = gmtime(86_400 * 3);
        eq_bytes(strftime(b"%U %W %w %u", &tm, "UTC"), b"01 00 0 7");
        // ISO week numbers at year boundaries.
        let tm = gmtime(0);
        eq_bytes(strftime(b"%U %W %V %G", &tm, "UTC"), b"00 00 01 1970");
        let tm = gmtime(31_536_000); // 1971-01-01, a Friday
        eq_bytes(strftime(b"%U %W %V %G", &tm, "UTC"), b"00 00 53 1970");
        let tm = gmtime(951_782_400); // 2000-02-29
        eq_bytes(strftime(b"%V %G %g", &tm, "UTC"), b"09 2000 00");
    }

    #[test]
    fn local_time_conversions() {
        // UTC conversions are exact roundtrips.
        for t in [0i64, 1_700_000_000, -86_400, 951_782_400] {
            assert_eq!(timegm(&gmtime(t)), t);
        }
        // Local conversions agree with the platform zone (allowing the one
        // hour a DST fold can shift mktime's choice).
        let now = now_unix();
        let back = mktime(&localtime(now));
        assert!(
            (back - now).abs() <= 3600,
            "local roundtrip {now} -> {back}"
        );
        // The offset of localtime is applied to the civil fields.
        let tm = localtime(now);
        assert!((0..=6).contains(&tm.wday));
        assert!((1..=31).contains(&tm.mday));
    }

    #[test]
    fn utf8_decoder_validates() {
        assert_eq!(decode_utf8_one(b"a", 0), Some((0x61, 1)));
        assert_eq!(decode_utf8_one(b"\xC3\xA9", 0), Some((0xE9, 2)));
        assert_eq!(decode_utf8_one(b"\xE2\x82\xAC", 0), Some((0x20AC, 3)));
        assert_eq!(decode_utf8_one(b"\xF0\x9F\x98\x80", 0), Some((0x1F600, 4)));
        assert_eq!(decode_utf8_one(b"\x80", 0), None);
        assert_eq!(decode_utf8_one(b"\xC0\x80", 0), None);
        assert_eq!(decode_utf8_one(b"\xED\xA0\x80", 0), None);
        assert_eq!(decode_utf8_one(b"\xF4\x90\x80\x80", 0), None);
        assert_eq!(decode_utf8_one(b"\xE2\x82", 0), None);
        assert_eq!(decode_utf8_one(b"", 0), None);
    }

    #[test]
    fn substring_search() {
        assert_eq!(find_subslice(b"hello", b"ll", 0), Some(2));
        assert_eq!(find_subslice(b"hello", b"ll", 3), None);
        assert_eq!(find_subslice(b"hello", b"", 2), Some(2));
        assert_eq!(find_subslice(b"hello", b"", 9), None);
        assert_eq!(find_subslice(b"", b"", 0), Some(0));
        assert_eq!(find_subslice(b"aaa", b"aa", 1), Some(1));
    }
}
