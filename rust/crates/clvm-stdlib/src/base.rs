//! Base, coroutine, task, table and math libraries, mirroring
//! `CLVM/VM/src/stdlib_base.cpp`.

use clvm_core::{GcRef, NativeFunc, UserdataPayload, VMState, Value, VmSignal};
use clvm_vm::vm::VM;

use crate::helpers::{
    pin_object, register_global_func, register_global_func_dyn, register_lib_func,
    register_lib_func_dyn, require_number, require_table, return_values, table_set_global,
};

type NativeResult = Result<i32, VmSignal>;

// ============================================================================
// PCG32 random number generator & Perlin 3D noise
// ============================================================================

const PCG_MULT: u64 = 6_364_136_223_846_793_005;

fn pcg32_next(vm: &mut VMState) -> u32 {
    let old_state = vm.rng_state;
    vm.rng_state = old_state
        .wrapping_mul(PCG_MULT)
        .wrapping_add(vm.rng_inc | 1);
    let xorshifted = (((old_state >> 18) ^ old_state) >> 27) as u32;
    let rot = (old_state >> 59) as u32;
    (xorshifted >> rot) | (xorshifted << ((0u32.wrapping_sub(rot)) & 31))
}

fn pcg32_double(vm: &mut VMState) -> f64 {
    let hi = pcg32_next(vm) as u64;
    let lo = pcg32_next(vm) as u64;
    let bits = ((hi << 21) ^ lo) & ((1u64 << 53) - 1);
    bits as f64 * (1.0 / 9_007_199_254_740_992.0)
}

fn pcg32_seed(vm: &mut VMState, seed: u64) {
    vm.rng_state = 0;
    vm.rng_inc = (seed << 1) | 1;
    pcg32_next(vm);
    vm.rng_state = vm.rng_state.wrapping_add(seed);
    pcg32_next(vm);
}

const PERLIN_PERM: [u8; 512] = [
    151, 160, 137, 91, 90, 15, 131, 13, 201, 95, 96, 53, 194, 233, 7, 225, 140, 36, 103, 30, 69,
    142, 8, 99, 37, 240, 21, 10, 23, 190, 6, 148, 247, 120, 234, 75, 0, 26, 197, 62, 94, 252, 219,
    203, 117, 35, 11, 32, 57, 177, 33, 88, 237, 149, 56, 87, 174, 20, 125, 136, 171, 168, 68, 175,
    74, 165, 71, 134, 139, 48, 27, 166, 77, 146, 158, 231, 83, 111, 229, 122, 60, 211, 133, 230,
    220, 105, 92, 41, 55, 46, 245, 40, 244, 102, 143, 54, 65, 25, 63, 161, 1, 216, 80, 73, 209, 76,
    132, 187, 208, 89, 18, 169, 200, 196, 135, 130, 116, 188, 159, 86, 164, 100, 109, 198, 173,
    186, 3, 64, 52, 217, 226, 250, 124, 123, 5, 202, 38, 147, 118, 126, 255, 82, 85, 212, 207, 206,
    59, 227, 47, 16, 58, 17, 182, 189, 28, 42, 223, 183, 170, 213, 119, 248, 152, 2, 44, 154, 163,
    70, 221, 153, 101, 155, 167, 43, 172, 9, 129, 22, 39, 253, 19, 98, 108, 110, 79, 113, 224, 232,
    178, 185, 112, 104, 218, 246, 97, 228, 251, 34, 242, 193, 238, 210, 144, 12, 191, 179, 162,
    241, 81, 51, 145, 235, 249, 14, 239, 107, 49, 192, 214, 31, 181, 199, 106, 157, 184, 84, 204,
    176, 115, 121, 50, 45, 127, 4, 150, 254, 138, 236, 205, 93, 222, 114, 67, 29, 24, 72, 243, 141,
    128, 195, 78, 66, 215, 61, 156, 180, 151, 160, 137, 91, 90, 15, 131, 13, 201, 95, 96, 53, 194,
    233, 7, 225, 140, 36, 103, 30, 69, 142, 8, 99, 37, 240, 21, 10, 23, 190, 6, 148, 247, 120, 234,
    75, 0, 26, 197, 62, 94, 252, 219, 203, 117, 35, 11, 32, 57, 177, 33, 88, 237, 149, 56, 87, 174,
    20, 125, 136, 171, 168, 68, 175, 74, 165, 71, 134, 139, 48, 27, 166, 77, 146, 158, 231, 83,
    111, 229, 122, 60, 211, 133, 230, 220, 105, 92, 41, 55, 46, 245, 40, 244, 102, 143, 54, 65, 25,
    63, 161, 1, 216, 80, 73, 209, 76, 132, 187, 208, 89, 18, 169, 200, 196, 135, 130, 116, 188,
    159, 86, 164, 100, 109, 198, 173, 186, 3, 64, 52, 217, 226, 250, 124, 123, 5, 202, 38, 147,
    118, 126, 255, 82, 85, 212, 207, 206, 59, 227, 47, 16, 58, 17, 182, 189, 28, 42, 223, 183, 170,
    213, 119, 248, 152, 2, 44, 154, 163, 70, 221, 153, 101, 155, 167, 43, 172, 9, 129, 22, 39, 253,
    19, 98, 108, 110, 79, 113, 224, 232, 178, 185, 112, 104, 218, 246, 97, 228, 251, 34, 242, 193,
    238, 210, 144, 12, 191, 179, 162, 241, 81, 51, 145, 235, 249, 14, 239, 107, 49, 192, 214, 31,
    181, 199, 106, 157, 184, 84, 204, 176, 115, 121, 50, 45, 127, 4, 150, 254, 138, 236, 205, 93,
    222, 114, 67, 29, 24, 72, 243, 141, 128, 195, 78, 66, 215, 61, 156, 180,
];

fn perlin_fade(t: f64) -> f64 {
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

fn perlin_lerp(t: f64, a: f64, b: f64) -> f64 {
    a + t * (b - a)
}

fn perlin_grad(hash: i32, x: f64, y: f64, z: f64) -> f64 {
    let h = hash & 15;
    let u = if h < 8 { x } else { y };
    let v = if h < 4 {
        y
    } else if h == 12 || h == 14 {
        x
    } else {
        z
    };
    let a = if h & 1 == 0 { u } else { -u };
    let b = if h & 2 == 0 { v } else { -v };
    a + b
}

/// Perlin 3D noise, matching the C++ implementation bit for bit.
pub fn perlin_noise_3d(x: f64, y: f64, z: f64) -> f64 {
    let fx = x.floor();
    let fy = y.floor();
    let fz = z.floor();
    let big_x = (fx as i32) & 255;
    let big_y = (fy as i32) & 255;
    let big_z = (fz as i32) & 255;
    let x = x - fx;
    let y = y - fy;
    let z = z - fz;
    let u = perlin_fade(x);
    let v = perlin_fade(y);
    let w = perlin_fade(z);
    let perm = |i: usize| PERLIN_PERM[i] as i32;
    let a = perm(big_x as usize) + big_y;
    let aa = perm(a as usize) + big_z;
    let ab = perm((a + 1) as usize) + big_z;
    let b = perm((big_x + 1) as usize) + big_y;
    let ba = perm(b as usize) + big_z;
    let bb = perm((b + 1) as usize) + big_z;

    perlin_lerp(
        w,
        perlin_lerp(
            v,
            perlin_lerp(
                u,
                perlin_grad(perm(aa as usize), x, y, z),
                perlin_grad(perm(ba as usize), x - 1.0, y, z),
            ),
            perlin_lerp(
                u,
                perlin_grad(perm(ab as usize), x, y - 1.0, z),
                perlin_grad(perm(bb as usize), x - 1.0, y - 1.0, z),
            ),
        ),
        perlin_lerp(
            v,
            perlin_lerp(
                u,
                perlin_grad(perm((aa + 1) as usize), x, y, z - 1.0),
                perlin_grad(perm((ba + 1) as usize), x - 1.0, y, z - 1.0),
            ),
            perlin_lerp(
                u,
                perlin_grad(perm((ab + 1) as usize), x, y - 1.0, z - 1.0),
                perlin_grad(perm((bb + 1) as usize), x - 1.0, y - 1.0, z - 1.0),
            ),
        ),
    )
}

// ============================================================================
// Cooperative task scheduler helpers
// ============================================================================

fn has_queued_task(s: &VMState, thread: Option<GcRef>) -> bool {
    let Some(thread) = thread else { return true };
    s.tasks.queue.iter().any(|e| e.thread == Some(thread))
}

fn resume_task_coroutine(s: &mut VMState, thread: Option<GcRef>, args: Vec<Value>) {
    let Some(thread) = thread else { return };
    if s.coroutine(thread)
        .is_some_and(|c| c.status == clvm_core::CoStatus::Dead)
    {
        return;
    }
    let main = s.main_thread();
    let res = VM::new(s).resume_coroutine(Some(main), Some(thread), &args);
    let suspended = s
        .coroutine(thread)
        .is_some_and(|c| c.status == clvm_core::CoStatus::Suspended);
    if res.ok && res.yielded && suspended && !has_queued_task(s, Some(thread)) {
        // A plain coroutine.yield inside a task-owned thread resumes on the
        // next scheduler pass.
        let now = s.tasks.now;
        let seq = s.tasks.next_sequence;
        s.tasks.next_sequence += 1;
        s.tasks.queue.push(clvm_core::TaskEntry {
            thread: Some(thread),
            args: Vec::new(),
            due: now,
            wait_start: now,
            sequence: seq,
            waiting: true,
        });
    }
}

fn run_task_scheduler_until(s: &mut VMState, target: f64) -> f64 {
    const MAX_SCHEDULER_STEPS: u32 = 200_000;
    let mut steps = 0u32;
    while steps < MAX_SCHEDULER_STEPS {
        steps += 1;
        let mut best: Option<usize> = None;
        for (i, e) in s.tasks.queue.iter().enumerate() {
            match best {
                None => best = Some(i),
                Some(b) => {
                    let cur = &s.tasks.queue[b];
                    if e.due < cur.due || (e.due == cur.due && e.sequence < cur.sequence) {
                        best = Some(i);
                    }
                }
            }
        }
        let Some(best) = best else { break };
        if s.tasks.queue[best].due > target {
            break;
        }
        let entry = s.tasks.queue.remove(best);
        let Some(thread) = entry.thread else { continue };
        if s.coroutine(thread)
            .is_some_and(|c| c.status == clvm_core::CoStatus::Dead)
        {
            continue;
        }
        if entry.due > s.tasks.now {
            s.tasks.now = entry.due;
        }
        let resume_args = if entry.waiting {
            vec![Value::Number((s.tasks.now - entry.wait_start).max(0.0))]
        } else {
            entry.args
        };
        resume_task_coroutine(s, Some(thread), resume_args);
    }
    if s.tasks.now < target {
        s.tasks.now = target;
    }
    s.tasks.now
}

fn make_task_coroutine(s: &mut VMState, func: Value) -> GcRef {
    let co = s.new_coroutine();
    if let Some(c) = s.coroutine_mut(co) {
        c.status = clvm_core::CoStatus::Suspended;
    }
    s.co_set(co, 0, func);
    s.co_set_top(co, 1);
    s.write_barrier_val(co, func);
    co
}

// ============================================================================
// Base globals
// ============================================================================

fn base_print(s: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let mut parts: Vec<Vec<u8>> = Vec::new();
    for i in 0..nargs {
        let v = s.co_get(co, base + i as usize);
        let text = VM::new(s).value_to_string(co, v)?;
        parts.push(text);
    }
    let mut line: Vec<u8> = Vec::new();
    for (i, part) in parts.iter().enumerate() {
        if i > 0 {
            line.push(b'\t');
        }
        line.extend_from_slice(part);
    }
    let text = String::from_utf8_lossy(&line).into_owned();
    if let Some(sink) = s.print_sink.as_mut() {
        sink(&text);
    } else {
        println!("{text}");
    }
    Ok(0)
}

fn base_type(s: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    if nargs < 1 {
        return VM::new(s).raise(Some(co), "missing argument #1 to 'type'", 1);
    }
    let v = s.co_get(co, base);
    let name = s.type_name(v);
    let key = s.intern_str(name);
    Ok(return_values(s, co, &[Value::String(key)]))
}

fn base_typeof(s: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    if nargs < 1 {
        return VM::new(s).raise(Some(co), "missing argument #1 to 'typeof'", 1);
    }
    let v = s.co_get(co, base);
    if let Some(mt) = s.get_metatable(v) {
        let type_key = s.intern_str("__type");
        let custom = s.table_get(mt, Value::String(type_key));
        if let Value::String(_) = custom {
            return Ok(return_values(s, co, &[custom]));
        }
    }
    let name = s.type_name(v);
    let key = s.intern_str(name);
    Ok(return_values(s, co, &[Value::String(key)]))
}

fn base_tostring(s: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    if nargs < 1 {
        return VM::new(s).raise(Some(co), "missing argument #1 to 'tostring'", 1);
    }
    let v = s.co_get(co, base);
    let bytes = VM::new(s).value_to_string(co, v)?;
    let key = s.intern_string(&bytes);
    Ok(return_values(s, co, &[Value::String(key)]))
}

/// Strip a `0x`/`0X` (radix 16) or `0b`/`0B` (radix 2) prefix, mirroring the
/// duplicated C++ condition.
fn strip_base_prefix(first: &mut usize, last: usize, raw: &[u8], radix: i32) {
    if *first + 2 <= last && raw[*first] == b'0' {
        let marker = raw[*first + 1];
        let matches = (radix == 16 && (marker == b'x' || marker == b'X'))
            || (radix == 2 && (marker == b'b' || marker == b'B'));
        if matches {
            *first += 2;
        }
    }
}

fn base_tonumber(s: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    if nargs < 1 {
        return VM::new(s).raise(Some(co), "missing argument #1 to 'tonumber'", 1);
    }
    let first = s.co_get(co, base);
    let second = if nargs >= 2 {
        s.co_get(co, base + 1)
    } else {
        Value::Nil
    };
    if nargs == 1 || second.is_nil() {
        return match VM::new(s).try_coerce_number(first) {
            Some(n) => Ok(return_values(s, co, &[Value::Number(n)])),
            None => Ok(return_values(s, co, &[Value::Nil])),
        };
    }

    // Base-radix conversion (2..36).
    let radix_d = require_number(s, co, nargs, base, 1, "tonumber")?;
    let radix = radix_d as i32;
    if !(2..=36).contains(&radix) {
        return VM::new(s).raise(
            Some(co),
            "invalid argument #2 to 'tonumber' (base out of range)",
            1,
        );
    }
    let Value::String(raw_ref) = first else {
        return Ok(return_values(s, co, &[Value::Nil]));
    };
    let raw = s
        .string_bytes(raw_ref)
        .map(|b| b.to_vec())
        .unwrap_or_default();
    let is_space = |b: u8| b.is_ascii_whitespace();
    let Some(mut first_idx) = raw.iter().position(|&b| !is_space(b)) else {
        return Ok(return_values(s, co, &[Value::Nil]));
    };
    let last = raw.iter().rposition(|&b| !is_space(b)).map_or(0, |p| p + 1);
    if first_idx >= last {
        return Ok(return_values(s, co, &[Value::Nil]));
    }

    strip_base_prefix(&mut first_idx, last, &raw, radix);
    if first_idx >= last {
        return Ok(return_values(s, co, &[Value::Nil]));
    }
    let mut neg = false;
    if raw[first_idx] == b'-' || raw[first_idx] == b'+' {
        neg = raw[first_idx] == b'-';
        first_idx += 1;
    }
    if first_idx >= last {
        return Ok(return_values(s, co, &[Value::Nil]));
    }
    strip_base_prefix(&mut first_idx, last, &raw, radix);
    if first_idx >= last {
        return Ok(return_values(s, co, &[Value::Nil]));
    }

    let mut acc = 0.0f64;
    for &c in &raw[first_idx..last] {
        let d = if c.is_ascii_digit() {
            (c - b'0') as i32
        } else if c.is_ascii_lowercase() {
            10 + (c - b'a') as i32
        } else if c.is_ascii_uppercase() {
            10 + (c - b'A') as i32
        } else {
            -1
        };
        if d < 0 || d >= radix {
            return Ok(return_values(s, co, &[Value::Nil]));
        }
        acc = acc * radix as f64 + d as f64;
    }
    Ok(return_values(
        s,
        co,
        &[Value::Number(if neg { -acc } else { acc })],
    ))
}

fn base_next(s: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let t = require_table(s, co, nargs, base, 0, "next")?;
    let cur_key = if nargs >= 2 {
        s.co_get(co, base + 1)
    } else {
        Value::Nil
    };
    let next = s.table(t).and_then(|t| t.next_key(cur_key));
    match next {
        Some((k, v)) => Ok(return_values(s, co, &[k, v])),
        None => Ok(return_values(s, co, &[Value::Nil])),
    }
}

fn ipairs_iterator(s: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let t = require_table(s, co, nargs, base, 0, "ipairs")?;
    let idx = require_number(s, co, nargs, base, 1, "ipairs")? + 1.0;
    let v = s.table_get(t, Value::Number(idx));
    if v.is_nil() {
        return Ok(return_values(s, co, &[Value::Nil]));
    }
    Ok(return_values(s, co, &[Value::Number(idx), v]))
}

fn base_select(s: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    if nargs < 1 {
        return VM::new(s).raise(Some(co), "missing argument #1 to 'select'", 1);
    }
    let first = s.co_get(co, base);
    if let Value::String(r) = first {
        if s.string_bytes(r) == Some(b"#") {
            return Ok(return_values(s, co, &[Value::Number((nargs - 1) as f64)]));
        }
    }
    let total = nargs - 1;
    let mut idx = require_number(s, co, nargs, base, 0, "select")? as i32;
    if idx < 0 {
        idx = total + idx + 1;
    }
    if idx < 1 {
        return VM::new(s).raise(
            Some(co),
            "bad argument #1 to 'select' (index out of range)",
            1,
        );
    }
    let mut out = Vec::new();
    for i in idx..=total {
        out.push(s.co_get(co, base + i as usize));
    }
    Ok(return_values(s, co, &out))
}

fn base_pcall(s: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    if nargs < 1 {
        return VM::new(s).raise(Some(co), "missing argument #1 to 'pcall'", 1);
    }
    let callee = s.co_get(co, base);
    let args: Vec<Value> = (1..nargs)
        .map(|i| s.co_get(co, base + i as usize))
        .collect();
    let top = s.co_top(co);
    if let Some(f) = s.coroutine_mut(co).and_then(|c| c.frames.last_mut()) {
        f.is_pcall_boundary = true;
        f.base = top;
    }
    let res = VM::new(s).protected_call(Some(co), callee, &args, None)?;
    if let Some(f) = s.coroutine_mut(co).and_then(|c| c.frames.last_mut()) {
        f.is_pcall_boundary = false;
    }
    let mut out = Vec::with_capacity(1 + res.values.len());
    out.push(Value::Boolean(res.ok));
    if res.ok {
        out.extend(res.values);
    } else if res.error_value.is_nil() {
        out.push(Value::String(s.intern_str(&res.error_message)));
    } else {
        out.push(res.error_value);
    }
    Ok(return_values(s, co, &out))
}

fn base_xpcall(s: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    if nargs < 2 {
        return VM::new(s).raise(
            Some(co),
            "missing argument #2 to 'xpcall' (error handler expected)",
            1,
        );
    }
    let callee = s.co_get(co, base);
    let handler = s.co_get(co, base + 1);
    let has_call_mm = s
        .tm_call
        .map(|tm| !s.get_metamethod(handler, tm).is_nil())
        .unwrap_or(false);
    if !handler.is_callable() && !has_call_mm {
        return VM::new(s).raise(
            Some(co),
            "bad argument #2 to 'xpcall' (function expected)",
            1,
        );
    }
    let args: Vec<Value> = (2..nargs)
        .map(|i| s.co_get(co, base + i as usize))
        .collect();
    let top = s.co_top(co);
    if let Some(f) = s.coroutine_mut(co).and_then(|c| c.frames.last_mut()) {
        f.is_pcall_boundary = true;
        f.base = top;
        f.xpcall_handler = handler;
    }
    let res = VM::new(s).protected_call(Some(co), callee, &args, Some(handler))?;
    if let Some(f) = s.coroutine_mut(co).and_then(|c| c.frames.last_mut()) {
        f.is_pcall_boundary = false;
        f.xpcall_handler = Value::Nil;
    }
    let mut out = Vec::with_capacity(1 + res.values.len());
    out.push(Value::Boolean(res.ok));
    if res.ok {
        out.extend(res.values);
    } else {
        out.push(res.error_value);
    }
    Ok(return_values(s, co, &out))
}

fn base_error(s: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let err_obj = if nargs >= 1 {
        s.co_get(co, base)
    } else {
        Value::Nil
    };
    let level = if nargs >= 2 {
        match s.co_get(co, base + 1) {
            Value::Number(n) => n as i32,
            _ => 1,
        }
    } else {
        1
    };
    VM::new(s).raise_value(Some(co), err_obj, level)
}

fn base_assert(s: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    if nargs < 1 {
        return VM::new(s).raise(Some(co), "missing argument #1 to 'assert'", 1);
    }
    let cond = s.co_get(co, base);
    if !cond.truthy() {
        if nargs >= 2 {
            let msg = s.co_get(co, base + 1);
            if !msg.is_nil() {
                return VM::new(s).raise_value(Some(co), msg, 1);
            }
        }
        return VM::new(s).raise(Some(co), "assertion failed!", 1);
    }
    let out: Vec<Value> = (0..nargs)
        .map(|i| s.co_get(co, base + i as usize))
        .collect();
    Ok(return_values(s, co, &out))
}

fn base_getmetatable(s: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    if nargs < 1 {
        return VM::new(s).raise(Some(co), "missing argument #1 to 'getmetatable'", 1);
    }
    let v = s.co_get(co, base);
    let Some(mt) = s.get_metatable(v) else {
        return Ok(return_values(s, co, &[Value::Nil]));
    };
    let protected_key = s.tm_metatable.map(Value::String).unwrap_or(Value::Nil);
    let protected = if protected_key.is_nil() {
        Value::Nil
    } else {
        s.table_get(mt, protected_key)
    };
    if !protected.is_nil() {
        return Ok(return_values(s, co, &[protected]));
    }
    Ok(return_values(s, co, &[Value::Table(mt)]))
}

fn base_setmetatable(s: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let t = require_table(s, co, nargs, base, 0, "setmetatable")?;
    let second = if nargs >= 2 {
        s.co_get(co, base + 1)
    } else {
        Value::Nil
    };
    if nargs < 2 || (!second.is_nil() && !second.is_tab()) {
        return VM::new(s).raise(
            Some(co),
            "bad argument #2 to 'setmetatable' (nil or table expected)",
            1,
        );
    }
    let (frozen, readonly) = s
        .table(t)
        .map_or((false, false), |t| (t.frozen, t.readonly));
    if frozen || readonly {
        return VM::new(s).raise(Some(co), "attempt to modify a readonly table", 1);
    }
    if let Some(mt) = s.table(t).and_then(|t| t.metatable) {
        let protected = s
            .tm_metatable
            .map(|tm| s.table_get(mt, Value::String(tm)))
            .unwrap_or(Value::Nil);
        if !protected.is_nil() {
            return VM::new(s).raise(Some(co), "cannot change a protected metatable", 1);
        }
    }
    let new_mt = match second {
        Value::Nil => None,
        Value::Table(r) => Some(r),
        _ => None,
    };
    if let Some(tab) = s.table_mut(t) {
        tab.metatable = new_mt;
    }
    if let Some(mt) = new_mt {
        s.write_barrier(t, mt);
    }
    Ok(return_values(s, co, &[Value::Table(t)]))
}

fn base_rawget(s: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let t = require_table(s, co, nargs, base, 0, "rawget")?;
    let k = if nargs >= 2 {
        s.co_get(co, base + 1)
    } else {
        Value::Nil
    };
    let v = s.table_get(t, k);
    Ok(return_values(s, co, &[v]))
}

fn base_rawset(s: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let t = require_table(s, co, nargs, base, 0, "rawset")?;
    if nargs < 3 {
        return VM::new(s).raise(Some(co), "missing argument #3 to 'rawset'", 1);
    }
    let (frozen, readonly) = s
        .table(t)
        .map_or((false, false), |t| (t.frozen, t.readonly));
    if frozen || readonly {
        return VM::new(s).raise(Some(co), "attempt to modify a readonly table", 1);
    }
    let k = s.co_get(co, base + 1);
    let v = s.co_get(co, base + 2);
    if k.is_nil() {
        return VM::new(s).raise(Some(co), "table index is nil", 1);
    }
    if matches!(k, Value::Number(n) if n.is_nan()) {
        return VM::new(s).raise(Some(co), "table index is NaN", 1);
    }
    s.table_set(t, k, v);
    s.write_barrier_val(t, k);
    s.write_barrier_val(t, v);
    Ok(return_values(s, co, &[Value::Table(t)]))
}

fn base_rawequal(s: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    if nargs < 2 {
        return VM::new(s).raise(Some(co), "missing argument to 'rawequal'", 1);
    }
    let a = s.co_get(co, base);
    let b = s.co_get(co, base + 1);
    Ok(return_values(s, co, &[Value::Boolean(a.raw_equal(b))]))
}

fn base_rawlen(s: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    if nargs < 1 {
        return VM::new(s).raise(Some(co), "missing argument #1 to 'rawlen'", 1);
    }
    match s.co_get(co, base) {
        Value::String(r) => {
            let len = s.string_bytes(r).map_or(0, |b| b.len());
            Ok(return_values(s, co, &[Value::Number(len as f64)]))
        }
        Value::Table(t) => {
            let len = s.table(t).map_or(0, |t| t.length());
            Ok(return_values(s, co, &[Value::Number(len as f64)]))
        }
        _ => VM::new(s).raise(
            Some(co),
            "bad argument #1 to 'rawlen' (table or string expected)",
            1,
        ),
    }
}

fn base_loadstring(s: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let src_ref = if nargs >= 1 {
        s.co_get(co, base)
    } else {
        Value::Nil
    };
    let Value::String(src_ref) = src_ref else {
        return VM::new(s).raise(
            Some(co),
            "bad argument #1 to 'loadstring' (string expected)",
            1,
        );
    };
    let src_bytes = s
        .string_bytes(src_ref)
        .map(|b| b.to_vec())
        .unwrap_or_default();
    let Ok(src) = String::from_utf8(src_bytes) else {
        let msg = s.intern_str("invalid UTF-8 source");
        return Ok(return_values(s, co, &[Value::Nil, Value::String(msg)]));
    };
    let chunk_name = if nargs >= 2 {
        match s.co_get(co, base + 1) {
            Value::String(r) => {
                String::from_utf8_lossy(s.string_bytes(r).unwrap_or(&[])).into_owned()
            }
            _ => "=[loadstring]".into(),
        }
    } else {
        "=[loadstring]".into()
    };
    let compiled = {
        let mut comp = clvm_compiler::BytecodeCompiler::new(s, &chunk_name);
        comp.compile_source(&src)
    };
    match compiled {
        Ok(p) => {
            let globals = s.globals();
            let cl = s.new_closure(Some(p), Some(globals));
            Ok(return_values(s, co, &[Value::Closure(cl)]))
        }
        Err(ce) => {
            let msg = ce.to_string();
            let m = s.intern_str(&msg);
            Ok(return_values(s, co, &[Value::Nil, Value::String(m)]))
        }
    }
}

fn base_getfenv(s: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    if nargs >= 1 {
        match s.co_get(co, base) {
            Value::Closure(cl) => {
                let env = s
                    .closure(cl)
                    .and_then(|c| c.env)
                    .unwrap_or_else(|| s.globals());
                return Ok(return_values(s, co, &[Value::Table(env)]));
            }
            Value::Native(_) => {
                let env = thread_env(s, co);
                return Ok(return_values(s, co, &[Value::Table(env)]));
            }
            _ => {}
        }
    }
    let level = if nargs >= 1 && !s.co_get(co, base).is_nil() {
        require_number(s, co, nargs, base, 0, "getfenv")? as i32
    } else {
        1
    };
    if level == 0 {
        let env = thread_env(s, co);
        return Ok(return_values(s, co, &[Value::Table(env)]));
    }
    if level < 0 {
        return VM::new(s).raise(
            Some(co),
            "bad argument #1 to 'getfenv' (level must be non-negative)",
            1,
        );
    }
    let frame_count = s.coroutine(co).map_or(0, |c| c.frames.len()) as i32;
    let frame_idx = frame_count - 1 - level;
    if frame_idx < 0 {
        return VM::new(s).raise(Some(co), "invalid level", 1);
    }
    let env = s
        .coroutine(co)
        .and_then(|c| c.frames.get(frame_idx as usize))
        .and_then(|f| f.closure)
        .and_then(|cl| s.closure(cl))
        .and_then(|c| c.env)
        .unwrap_or_else(|| s.globals());
    Ok(return_values(s, co, &[Value::Table(env)]))
}

fn thread_env(s: &VMState, co: GcRef) -> GcRef {
    if let Some(c) = s.coroutine(co) {
        for f in c.frames.iter().rev() {
            if let Some(cl) = f.closure {
                if let Some(c) = s.closure(cl) {
                    if let Some(env) = c.env {
                        return env;
                    }
                }
            }
        }
    }
    s.globals()
}

fn base_setfenv(s: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let env = require_table(s, co, nargs, base, 1, "setfenv")?;
    if nargs >= 1 {
        if let Value::Closure(cl) = s.co_get(co, base) {
            if let Some(c) = s.closure_mut(cl) {
                c.env = Some(env);
            }
            s.write_barrier(cl, env);
            return Ok(return_values(s, co, &[Value::Closure(cl)]));
        }
    }
    let level = if nargs >= 1 && !s.co_get(co, base).is_nil() {
        require_number(s, co, nargs, base, 0, "setfenv")? as i32
    } else {
        1
    };
    if level == 0 {
        s.globals = Some(env);
        return Ok(0);
    }
    if level < 0 {
        return VM::new(s).raise(
            Some(co),
            "invalid argument #1 to 'setfenv' (level must be non-negative)",
            1,
        );
    }
    let frame_count = s.coroutine(co).map_or(0, |c| c.frames.len()) as i32;
    let frame_idx = frame_count - 1 - level;
    let closure = if frame_idx < 0 {
        None
    } else {
        s.coroutine(co)
            .and_then(|c| c.frames.get(frame_idx as usize))
            .and_then(|f| f.closure)
    };
    let Some(cl) = closure else {
        return VM::new(s).raise(
            Some(co),
            "'setfenv' cannot change environment of given object",
            1,
        );
    };
    if let Some(c) = s.closure_mut(cl) {
        c.env = Some(env);
    }
    s.write_barrier(cl, env);
    Ok(return_values(s, co, &[Value::Closure(cl)]))
}

fn base_newproxy(s: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let ud = s.new_userdata(UserdataPayload::Empty, 0, 0);
    if nargs >= 1 {
        let arg = s.co_get(co, base);
        if arg.truthy() {
            match arg {
                Value::Boolean(true) => {
                    let mt = s.new_table(0, 4);
                    if let Some(u) = s.userdata_mut(ud) {
                        u.metatable = Some(mt);
                    }
                    s.write_barrier(ud, mt);
                }
                Value::Userdata(src) => {
                    let mt = s.userdata(src).and_then(|u| u.metatable);
                    if let Some(mt) = mt {
                        if let Some(u) = s.userdata_mut(ud) {
                            u.metatable = Some(mt);
                        }
                        s.write_barrier(ud, mt);
                    } else {
                        return VM::new(s).raise(
                            Some(co),
                            "bad argument #1 to 'newproxy' (boolean or proxy with metatable expected)",
                            1,
                        );
                    }
                }
                _ => {
                    return VM::new(s).raise(
                        Some(co),
                        "bad argument #1 to 'newproxy' (boolean or proxy with metatable expected)",
                        1,
                    )
                }
            }
        }
    }
    Ok(return_values(s, co, &[Value::Userdata(ud)]))
}

fn base_gcinfo(s: &mut VMState, co: GcRef, _nargs: i32, _base: usize) -> NativeResult {
    let kb = s.bytes_allocated as f64 / 1024.0;
    Ok(return_values(s, co, &[Value::Number(kb.floor())]))
}

fn base_collectgarbage(s: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let opt = if nargs >= 1 {
        match s.co_get(co, base) {
            Value::String(r) => s.string_bytes(r).map(|b| b.to_vec()).unwrap_or_default(),
            _ => b"collect".to_vec(),
        }
    } else {
        b"collect".to_vec()
    };
    if opt == b"count" {
        return Ok(return_values(
            s,
            co,
            &[Value::Number(s.bytes_allocated as f64 / 1024.0)],
        ));
    }
    s.collect_garbage();
    Ok(return_values(s, co, &[Value::Number(0.0)]))
}

// ============================================================================
// Coroutine library
// ============================================================================

fn co_create(s: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let f = if nargs >= 1 {
        s.co_get(co, base)
    } else {
        Value::Nil
    };
    if !f.is_callable() {
        return VM::new(s).raise(
            Some(co),
            "bad argument #1 to 'coroutine.create' (function expected)",
            1,
        );
    }
    let new_co = s.new_coroutine();
    if let Some(c) = s.coroutine_mut(new_co) {
        c.status = clvm_core::CoStatus::Suspended;
    }
    s.co_set(new_co, 0, f);
    s.co_set_top(new_co, 1);
    s.write_barrier_val(new_co, f);
    Ok(return_values(s, co, &[Value::Coroutine(new_co)]))
}

fn co_resume(s: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    if nargs < 1 {
        return VM::new(s).raise(
            Some(co),
            "missing argument #1 to 'resume' (thread expected)",
            1,
        );
    }
    let target = match s.co_get(co, base) {
        Value::Coroutine(r) if s.coroutine(r).is_some() => r,
        _ => {
            return VM::new(s).raise(
                Some(co),
                "invalid argument #1 to 'resume' (thread expected)",
                1,
            )
        }
    };
    let args: Vec<Value> = (1..nargs)
        .map(|i| s.co_get(co, base + i as usize))
        .collect();
    let res = VM::new(s).resume_coroutine(Some(co), Some(target), &args);
    let mut out = Vec::with_capacity(1 + res.values.len());
    out.push(Value::Boolean(res.ok));
    if res.ok {
        out.extend(res.values);
    } else if res.error_value.is_nil() {
        out.push(Value::String(s.intern_str(&res.error_message)));
    } else {
        out.push(res.error_value);
    }
    Ok(return_values(s, co, &out))
}

fn co_yield(s: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let results: Vec<Value> = (0..nargs)
        .map(|i| s.co_get(co, base + i as usize))
        .collect();
    VM::new(s).yield_current_coroutine(Some(co), &results)?;
    Ok(0)
}

fn co_status(s: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let target = if nargs >= 1 {
        match s.co_get(co, base) {
            Value::Coroutine(r) if s.coroutine(r).is_some() => r,
            _ => {
                return VM::new(s).raise(
                    Some(co),
                    "bad argument #1 to 'coroutine.status' (thread expected)",
                    1,
                )
            }
        }
    } else {
        return VM::new(s).raise(
            Some(co),
            "bad argument #1 to 'coroutine.status' (thread expected)",
            1,
        );
    };
    let name = match s.coroutine(target).map(|c| c.status) {
        Some(clvm_core::CoStatus::Running) => "running",
        Some(clvm_core::CoStatus::Normal) => "normal",
        Some(clvm_core::CoStatus::Dead) => "dead",
        _ => "suspended",
    };
    let v = s.intern_str(name);
    Ok(return_values(s, co, &[Value::String(v)]))
}

fn co_running(s: &mut VMState, co: GcRef, _nargs: i32, _base: usize) -> NativeResult {
    let cur = if s.coroutine(co).is_some() {
        co
    } else {
        s.current_thread()
    };
    let is_main = Some(cur) == s.main_thread;
    Ok(return_values(
        s,
        co,
        &[Value::Coroutine(cur), Value::Boolean(is_main)],
    ))
}

fn co_isyieldable(s: &mut VMState, co: GcRef, _nargs: i32, _base: usize) -> NativeResult {
    let cur = if s.coroutine(co).is_some() {
        co
    } else {
        s.current_thread()
    };
    let yieldable =
        Some(cur) != s.main_thread && s.coroutine(cur).is_some_and(|c| c.caller.is_some());
    Ok(return_values(s, co, &[Value::Boolean(yieldable)]))
}

fn co_close(s: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let target = if nargs >= 1 {
        match s.co_get(co, base) {
            Value::Coroutine(r) if s.coroutine(r).is_some() => r,
            _ => {
                return VM::new(s).raise(
                    Some(co),
                    "bad argument #1 to 'coroutine.close' (thread expected)",
                    1,
                )
            }
        }
    } else {
        return VM::new(s).raise(
            Some(co),
            "bad argument #1 to 'coroutine.close' (thread expected)",
            1,
        );
    };
    let status = s.coroutine(target).map(|c| c.status);
    if matches!(
        status,
        Some(clvm_core::CoStatus::Running | clvm_core::CoStatus::Normal)
    ) {
        return VM::new(s).raise(Some(co), "cannot close a running or normal coroutine", 1);
    }
    s.close_upvals(target, 0);
    if let Some(c) = s.coroutine_mut(target) {
        c.frames.clear();
        c.status = clvm_core::CoStatus::Dead;
    }
    let cbs: Vec<Value> = s
        .coroutine_mut(target)
        .map(|c| std::mem::take(&mut c.finally_callbacks))
        .unwrap_or_default();
    if !cbs.is_empty() {
        let status_str = s.intern_str("cancelled");
        let cb_args = [Value::String(status_str)];
        for cb in cbs.iter().rev() {
            let _ = VM::new(s).protected_call(Some(co), *cb, &cb_args, None);
        }
    }
    let has_error = s.coroutine(target).is_some_and(|c| c.has_error);
    if has_error {
        let err = s
            .coroutine(target)
            .map(|c| c.error_object)
            .unwrap_or(Value::Nil);
        return Ok(return_values(s, co, &[Value::Boolean(false), err]));
    }
    Ok(return_values(s, co, &[Value::Boolean(true)]))
}

fn co_finally(s: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let target = if nargs >= 2 {
        match s.co_get(co, base) {
            Value::Coroutine(r) if s.coroutine(r).is_some() => r,
            _ => {
                return VM::new(s).raise(
                    Some(co),
                    "bad argument #1 to 'coroutine.finally' (thread expected)",
                    1,
                )
            }
        }
    } else {
        return VM::new(s).raise(
            Some(co),
            "bad argument #1 to 'coroutine.finally' (thread expected)",
            1,
        );
    };
    let cb = s.co_get(co, base + 1);
    if !cb.is_callable() {
        return VM::new(s).raise(
            Some(co),
            "bad argument #2 to 'coroutine.finally' (function expected)",
            1,
        );
    }
    if Some(target) == s.main_thread {
        return VM::new(s).raise(
            Some(co),
            "cannot register finally callback on the main thread",
            1,
        );
    }
    if s.coroutine(target)
        .is_some_and(|c| c.status == clvm_core::CoStatus::Dead)
    {
        return VM::new(s).raise(
            Some(co),
            "cannot register finally callback on a dead coroutine",
            1,
        );
    }
    if let Some(c) = s.coroutine_mut(target) {
        c.finally_callbacks.push(cb);
    }
    s.write_barrier_val(target, cb);
    Ok(0)
}

fn co_wrap_impl(
    s: &mut VMState,
    caller_co: GcRef,
    wnargs: i32,
    wbase: usize,
    new_co: GcRef,
) -> NativeResult {
    let wargs: Vec<Value> = (0..wnargs)
        .map(|i| s.co_get(caller_co, wbase + i as usize))
        .collect();
    let res = VM::new(s).resume_coroutine(Some(caller_co), Some(new_co), &wargs);
    if !res.ok {
        VM::new(s).raise_value(Some(caller_co), res.error_value, 1)?;
    }
    Ok(return_values(s, caller_co, &res.values))
}

// ============================================================================
// Task library
// ============================================================================

fn task_spawn(s: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let first = if nargs >= 1 {
        s.co_get(co, base)
    } else {
        Value::Nil
    };
    if !first.is_callable() && !first.is_thr() {
        return VM::new(s).raise(
            Some(co),
            "bad argument #1 to 'task.spawn' (function or thread expected)",
            1,
        );
    }
    let args: Vec<Value> = (1..nargs)
        .map(|i| s.co_get(co, base + i as usize))
        .collect();
    let target = match first {
        Value::Coroutine(r) if s.coroutine(r).is_some() => {
            if s.coroutine(r)
                .is_some_and(|c| c.status == clvm_core::CoStatus::Dead)
            {
                return Ok(return_values(s, co, &[Value::Coroutine(r)]));
            }
            r
        }
        _ => make_task_coroutine(s, first),
    };
    let res = VM::new(s).resume_coroutine(Some(co), Some(target), &args);
    let suspended = s
        .coroutine(target)
        .is_some_and(|c| c.status == clvm_core::CoStatus::Suspended);
    if res.ok && res.yielded && suspended && !has_queued_task(s, Some(target)) {
        let now = s.tasks.now;
        let seq = s.tasks.next_sequence;
        s.tasks.next_sequence += 1;
        s.tasks.queue.push(clvm_core::TaskEntry {
            thread: Some(target),
            args: Vec::new(),
            due: now,
            wait_start: now,
            sequence: seq,
            waiting: true,
        });
    }
    Ok(return_values(s, co, &[Value::Coroutine(target)]))
}

fn task_defer(s: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let first = if nargs >= 1 {
        s.co_get(co, base)
    } else {
        Value::Nil
    };
    if !first.is_callable() && !first.is_thr() {
        return VM::new(s).raise(
            Some(co),
            "bad argument #1 to 'task.defer' (function or thread expected)",
            1,
        );
    }
    let args: Vec<Value> = (1..nargs)
        .map(|i| s.co_get(co, base + i as usize))
        .collect();
    let target = match first {
        Value::Coroutine(r) if s.coroutine(r).is_some() => r,
        _ => make_task_coroutine(s, first),
    };
    if s.coroutine(target)
        .is_some_and(|c| c.status == clvm_core::CoStatus::Dead)
    {
        return Ok(return_values(s, co, &[Value::Coroutine(target)]));
    }
    let now = s.tasks.now;
    let seq = s.tasks.next_sequence;
    s.tasks.next_sequence += 1;
    s.tasks.queue.push(clvm_core::TaskEntry {
        thread: Some(target),
        args,
        due: now,
        wait_start: 0.0,
        sequence: seq,
        waiting: false,
    });
    Ok(return_values(s, co, &[Value::Coroutine(target)]))
}

fn task_delay(s: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let second = if nargs >= 2 {
        s.co_get(co, base + 1)
    } else {
        Value::Nil
    };
    if nargs < 2 || (!second.is_callable() && !second.is_thr()) {
        return VM::new(s).raise(
            Some(co),
            "bad argument #2 to 'task.delay' (function or thread expected)",
            1,
        );
    }
    let mut duration = require_number(s, co, nargs, base, 0, "task.delay")?;
    // C++ writes `!(duration > 0.0)`, which also maps NaN to zero.
    if duration.is_nan() || duration <= 0.0 {
        duration = 0.0;
    }
    let args: Vec<Value> = (2..nargs)
        .map(|i| s.co_get(co, base + i as usize))
        .collect();
    let target = match second {
        Value::Coroutine(r) if s.coroutine(r).is_some() => r,
        _ => make_task_coroutine(s, second),
    };
    if s.coroutine(target)
        .is_some_and(|c| c.status == clvm_core::CoStatus::Dead)
    {
        return Ok(return_values(s, co, &[Value::Coroutine(target)]));
    }
    let due = s.tasks.now + duration;
    let seq = s.tasks.next_sequence;
    s.tasks.next_sequence += 1;
    s.tasks.queue.push(clvm_core::TaskEntry {
        thread: Some(target),
        args,
        due,
        wait_start: 0.0,
        sequence: seq,
        waiting: false,
    });
    Ok(return_values(s, co, &[Value::Coroutine(target)]))
}

fn task_wait(s: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let mut duration = 1.0 / 60.0;
    if nargs >= 1 && !s.co_get(co, base).is_nil() {
        duration = require_number(s, co, nargs, base, 0, "task.wait")?;
    }
    // C++ writes `!(duration > 0.0)`, which also maps NaN to zero.
    if duration.is_nan() || duration <= 0.0 {
        duration = 0.0;
    }
    let main = s.main_thread();
    let is_main = Some(co) == Some(main);
    let no_caller = s.coroutine(co).is_none_or(|c| c.caller.is_none());
    if is_main || no_caller {
        let before = s.tasks.now;
        run_task_scheduler_until(s, before + duration);
        let elapsed = s.tasks.now - before;
        return Ok(return_values(s, co, &[Value::Number(elapsed)]));
    }
    let due = s.tasks.now + duration;
    let now = s.tasks.now;
    let seq = s.tasks.next_sequence;
    s.tasks.next_sequence += 1;
    s.tasks.queue.push(clvm_core::TaskEntry {
        thread: Some(co),
        args: Vec::new(),
        due,
        wait_start: now,
        sequence: seq,
        waiting: true,
    });
    VM::new(s).yield_current_coroutine(Some(co), &[])?;
    Ok(0)
}

fn task_cancel(s: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let target = if nargs >= 1 {
        match s.co_get(co, base) {
            Value::Coroutine(r) if s.coroutine(r).is_some() => r,
            _ => {
                return VM::new(s).raise(
                    Some(co),
                    "bad argument #1 to 'task.cancel' (thread expected)",
                    1,
                )
            }
        }
    } else {
        return VM::new(s).raise(
            Some(co),
            "bad argument #1 to 'task.cancel' (thread expected)",
            1,
        );
    };
    let status = s.coroutine(target).map(|c| c.status);
    if matches!(
        status,
        Some(clvm_core::CoStatus::Running | clvm_core::CoStatus::Normal)
    ) {
        return VM::new(s).raise(Some(co), "cannot cancel running or normal coroutine", 1);
    }
    s.tasks.queue.retain(|e| e.thread != Some(target));
    if status != Some(clvm_core::CoStatus::Dead) {
        s.close_upvals(target, 0);
        if let Some(c) = s.coroutine_mut(target) {
            c.frames.clear();
            c.status = clvm_core::CoStatus::Dead;
            c.yielded = false;
            c.preempted = false;
            c.yield_values.clear();
        }
    }
    Ok(0)
}

fn task_synchronize(_s: &mut VMState, _co: GcRef, _nargs: i32, _base: usize) -> NativeResult {
    // CLVM executes on a single cooperative scheduler actor; synchronize is a
    // safe no-op.
    Ok(0)
}

fn task_desynchronize(_s: &mut VMState, _co: GcRef, _nargs: i32, _base: usize) -> NativeResult {
    // No parallel actors exist in the standalone VM; desynchronize keeps the
    // thread in place.
    Ok(0)
}

// ============================================================================
// Table library
// ============================================================================

fn table_create(s: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let count_d = require_number(s, co, nargs, base, 0, "table.create")?;
    const MAX_TABLE_CREATE: f64 = 50_000_000.0;
    if !count_d.is_finite()
        || count_d < 0.0
        || count_d.floor() != count_d
        || count_d > MAX_TABLE_CREATE
    {
        return VM::new(s).raise(
            Some(co),
            "bad argument #1 to 'table.create' (size out of range)",
            1,
        );
    }
    let count = count_d as usize;
    let t = s.new_table(count, 0);
    if nargs >= 2 {
        let fill = s.co_get(co, base + 1);
        if !fill.is_nil() {
            let mut arr: Vec<Value> = Vec::new();
            if arr.try_reserve_exact(count).is_ok() {
                arr.resize(count, fill);
                if let Some(tab) = s.table_mut(t) {
                    tab.array = arr;
                }
                s.write_barrier_val(t, fill);
            }
        }
    }
    Ok(return_values(s, co, &[Value::Table(t)]))
}

fn table_insert(s: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let t = require_table(s, co, nargs, base, 0, "table.insert")?;
    if s.table(t).is_some_and(|t| t.frozen || t.readonly) {
        return VM::new(s).raise(Some(co), "attempt to modify a readonly table", 1);
    }
    let len = s.table(t).map_or(0, |t| t.length());
    if nargs == 2 {
        let v = s.co_get(co, base + 1);
        s.table_set(t, Value::Number((len + 1) as f64), v);
        s.write_barrier_val(t, v);
        return Ok(0);
    }
    if nargs >= 3 {
        let pos = require_number(s, co, nargs, base, 1, "table.insert")? as i64;
        let max_pos = len as i64 + 1;
        if pos < 1 || pos > max_pos {
            return VM::new(s).raise(
                Some(co),
                "bad argument #2 to 'table.insert' (position out of bounds)",
                1,
            );
        }
        for i in (pos + 1..=max_pos).rev() {
            let prev = s.table_get(t, Value::Number((i - 1) as f64));
            s.table_set(t, Value::Number(i as f64), prev);
        }
        let v = s.co_get(co, base + 2);
        s.table_set(t, Value::Number(pos as f64), v);
        s.write_barrier_val(t, v);
        return Ok(0);
    }
    VM::new(s).raise(Some(co), "wrong number of arguments to 'table.insert'", 1)
}

fn table_remove(s: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let t = require_table(s, co, nargs, base, 0, "table.remove")?;
    if s.table(t).is_some_and(|t| t.frozen || t.readonly) {
        return VM::new(s).raise(Some(co), "attempt to modify a readonly table", 1);
    }
    let len = s.table(t).map_or(0, |t| t.length()) as i64;
    let pos = if nargs >= 2 && !s.co_get(co, base + 1).is_nil() {
        require_number(s, co, nargs, base, 1, "table.remove")? as i64
    } else {
        len
    };
    if pos == 0 && len == 0 {
        return Ok(return_values(s, co, &[Value::Nil]));
    }
    if pos < 1 || pos > len + 1 {
        return VM::new(s).raise(
            Some(co),
            "bad argument #2 to 'table.remove' (position out of bounds)",
            1,
        );
    }
    let removed = s.table_get(t, Value::Number(pos as f64));
    let mut i = pos;
    while i < len {
        let nxt = s.table_get(t, Value::Number((i + 1) as f64));
        s.table_set(t, Value::Number(i as f64), nxt);
        i += 1;
    }
    s.table_set(t, Value::Number(len as f64), Value::Nil);
    Ok(return_values(s, co, &[removed]))
}

fn table_concat(s: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let t = require_table(s, co, nargs, base, 0, "table.concat")?;
    let mut sep: Vec<u8> = Vec::new();
    if nargs >= 2 {
        match s.co_get(co, base + 1) {
            Value::Nil => {}
            Value::String(r) => sep = s.string_bytes(r).map(|b| b.to_vec()).unwrap_or_default(),
            Value::Number(n) => sep = VM::format_number(n).into_bytes(),
            _ => {
                return VM::new(s).raise(
                    Some(co),
                    "bad argument #2 to 'table.concat' (string expected)",
                    1,
                )
            }
        }
    }
    let start = if nargs >= 3 && !s.co_get(co, base + 2).is_nil() {
        require_number(s, co, nargs, base, 2, "table.concat")? as i64
    } else {
        1
    };
    let end = if nargs >= 4 && !s.co_get(co, base + 3).is_nil() {
        require_number(s, co, nargs, base, 3, "table.concat")? as i64
    } else {
        s.table(t).map_or(0, |t| t.length()) as i64
    };
    let mut out: Vec<u8> = Vec::new();
    let mut i = start;
    while i <= end {
        if i > start {
            out.extend_from_slice(&sep);
        }
        let v = s.table_get(t, Value::Number(i as f64));
        match v {
            Value::String(r) => {
                if let Some(bytes) = s.string_bytes(r) {
                    out.extend_from_slice(bytes);
                }
            }
            Value::Number(n) => out.extend_from_slice(VM::format_number(n).as_bytes()),
            other => {
                let tn = s.type_name(other);
                return VM::new(s).raise(
                    Some(co),
                    format!("invalid value ({tn}) at index {i} in table for 'concat'"),
                    1,
                );
            }
        }
        i += 1;
    }
    let result = s.intern_string(&out);
    Ok(return_values(s, co, &[Value::String(result)]))
}

fn table_sort(s: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let t = require_table(s, co, nargs, base, 0, "table.sort")?;
    if s.table(t).is_some_and(|t| t.frozen || t.readonly) {
        return VM::new(s).raise(Some(co), "attempt to modify a readonly table", 1);
    }
    let comp = if nargs >= 2 {
        s.co_get(co, base + 1)
    } else {
        Value::Nil
    };
    if !comp.is_nil() && !comp.is_callable() {
        return VM::new(s).raise(
            Some(co),
            "bad argument #2 to 'table.sort' (function expected)",
            1,
        );
    }
    let n = s.table(t).map_or(0, |t| t.length());
    if n <= 1 {
        return Ok(0);
    }
    let mut elems: Vec<Value> = (0..n)
        .map(|i| s.table_get(t, Value::Number((i + 1) as f64)))
        .collect();

    let mut less = |s: &mut VMState, a: Value, b: Value| -> Result<bool, VmSignal> {
        if !comp.is_nil() {
            let res = VM::new(s).call_value(Some(co), comp, &[a, b], 1)?;
            Ok(res.first().is_some_and(|v| v.truthy()))
        } else {
            VM::new(s).less_than(co, a, b)
        }
    };
    bottom_up_merge_sort(s, &mut elems, &mut less)?;

    for (i, v) in elems.into_iter().enumerate() {
        s.table_set(t, Value::Number((i + 1) as f64), v);
    }
    Ok(0)
}

/// Stable bottom-up merge sort that calls `less` exactly once per comparison,
/// matching the call discipline of the C++ `std::sort` comparator.
fn bottom_up_merge_sort<F>(
    s: &mut VMState,
    elems: &mut [Value],
    less: &mut F,
) -> Result<(), VmSignal>
where
    F: FnMut(&mut VMState, Value, Value) -> Result<bool, VmSignal>,
{
    let len = elems.len();
    let mut width = 1;
    while width < len {
        let mut start = 0;
        while start < len {
            let mid = (start + width).min(len);
            let end = (start + 2 * width).min(len);
            if mid < end {
                merge_runs(s, elems, start, mid, end, less)?;
            }
            start += 2 * width;
        }
        width *= 2;
    }
    Ok(())
}

fn merge_runs<F>(
    s: &mut VMState,
    elems: &mut [Value],
    start: usize,
    mid: usize,
    end: usize,
    less: &mut F,
) -> Result<(), VmSignal>
where
    F: FnMut(&mut VMState, Value, Value) -> Result<bool, VmSignal>,
{
    let left: Vec<Value> = elems[start..mid].to_vec();
    let right: Vec<Value> = elems[mid..end].to_vec();
    let (mut i, mut j, mut k) = (0, 0, start);
    while i < left.len() && j < right.len() {
        // One comparator call per decision: take the right element only when
        // it is strictly less, which keeps the sort stable.
        if less(s, right[j], left[i])? {
            elems[k] = right[j];
            j += 1;
        } else {
            elems[k] = left[i];
            i += 1;
        }
        k += 1;
    }
    while i < left.len() {
        elems[k] = left[i];
        i += 1;
        k += 1;
    }
    while j < right.len() {
        elems[k] = right[j];
        j += 1;
        k += 1;
    }
    Ok(())
}

fn table_move(s: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let a1 = require_table(s, co, nargs, base, 0, "table.move")?;
    let f = require_number(s, co, nargs, base, 1, "table.move")? as i64;
    let e = require_number(s, co, nargs, base, 2, "table.move")? as i64;
    let t_idx = require_number(s, co, nargs, base, 3, "table.move")? as i64;
    let a2 = if nargs >= 5 && !s.co_get(co, base + 4).is_nil() {
        require_table(s, co, nargs, base, 4, "table.move")?
    } else {
        a1
    };
    if s.table(a2).is_some_and(|t| t.frozen || t.readonly) {
        return VM::new(s).raise(Some(co), "attempt to modify a readonly table", 1);
    }
    if e >= f {
        let count = e - f + 1;
        if a1 != a2 || t_idx <= f || t_idx > e {
            for i in 0..count {
                let v = s.table_get(a1, Value::Number((f + i) as f64));
                s.table_set(a2, Value::Number((t_idx + i) as f64), v);
                s.write_barrier_val(a2, v);
            }
        } else {
            let mut i = count - 1;
            while i >= 0 {
                let v = s.table_get(a1, Value::Number((f + i) as f64));
                s.table_set(a2, Value::Number((t_idx + i) as f64), v);
                s.write_barrier_val(a2, v);
                i -= 1;
            }
        }
    }
    Ok(return_values(s, co, &[Value::Table(a2)]))
}

fn table_find(s: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let t = require_table(s, co, nargs, base, 0, "table.find")?;
    if nargs < 2 {
        return VM::new(s).raise(Some(co), "missing argument #2 to 'table.find'", 1);
    }
    let needle = s.co_get(co, base + 1);
    let init = if nargs >= 3 && !s.co_get(co, base + 2).is_nil() {
        require_number(s, co, nargs, base, 2, "table.find")? as i64
    } else {
        1
    };
    if init < 1 {
        return VM::new(s).raise(
            Some(co),
            "bad argument #3 to 'table.find' (index out of range)",
            1,
        );
    }
    let len = s.table(t).map_or(0, |t| t.length());
    for i in init as usize..=len {
        let v = s.table_get(t, Value::Number(i as f64));
        if v.raw_equal(needle) {
            return Ok(return_values(s, co, &[Value::Number(i as f64)]));
        }
    }
    Ok(return_values(s, co, &[Value::Nil]))
}

fn table_clear(s: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let t = require_table(s, co, nargs, base, 0, "table.clear")?;
    if s.table(t).is_some_and(|t| t.frozen || t.readonly) {
        return VM::new(s).raise(Some(co), "attempt to modify a readonly table", 1);
    }
    if let Some(tab) = s.table_mut(t) {
        tab.clear();
    }
    Ok(0)
}

fn table_freeze(s: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let t = require_table(s, co, nargs, base, 0, "table.freeze")?;
    let protected = s
        .table(t)
        .and_then(|t| t.metatable)
        .map(|mt| {
            s.tm_metatable
                .map(|tm| !s.table_get(mt, Value::String(tm)).is_nil())
                .unwrap_or(false)
        })
        .unwrap_or(false);
    if protected {
        return VM::new(s).raise(
            Some(co),
            "cannot freeze a table with a protected metatable",
            1,
        );
    }
    if let Some(tab) = s.table_mut(t) {
        tab.frozen = true;
        tab.readonly = true;
    }
    Ok(return_values(s, co, &[Value::Table(t)]))
}

fn table_isfrozen(s: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let t = require_table(s, co, nargs, base, 0, "table.isfrozen")?;
    let frozen = s.table(t).is_some_and(|t| t.frozen || t.readonly);
    Ok(return_values(s, co, &[Value::Boolean(frozen)]))
}

fn table_clone(s: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let src = require_table(s, co, nargs, base, 0, "table.clone")?;
    let protected = s
        .table(src)
        .and_then(|t| t.metatable)
        .map(|mt| {
            s.tm_metatable
                .map(|tm| !s.table_get(mt, Value::String(tm)).is_nil())
                .unwrap_or(false)
        })
        .unwrap_or(false);
    if protected {
        return VM::new(s).raise(
            Some(co),
            "cannot clone a table with a protected metatable",
            1,
        );
    }
    let (arr_len, ent_len) = s
        .table(src)
        .map_or((0, 0), |t| (t.array.len(), t.entries.len()));
    let dst = s.new_table(arr_len, ent_len);
    if let Some(src_tab) = s.table(src) {
        let array = src_tab.array.clone();
        let entries = src_tab.entries.clone();
        let index = src_tab.index.clone();
        let metatable = src_tab.metatable;
        if let Some(dst_tab) = s.table_mut(dst) {
            dst_tab.array = array;
            dst_tab.entries = entries;
            dst_tab.index = index;
            dst_tab.metatable = metatable;
        }
        if let Some(mt) = metatable {
            s.write_barrier(dst, mt);
        }
    }
    Ok(return_values(s, co, &[Value::Table(dst)]))
}

fn table_pack(s: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let t = s.new_table(nargs.max(0) as usize, 1);
    for i in 0..nargs {
        let v = s.co_get(co, base + i as usize);
        s.table_set(t, Value::Number((i + 1) as f64), v);
        s.write_barrier_val(t, v);
    }
    let n_key = s.intern_str("n");
    s.table_set(t, Value::String(n_key), Value::Number(nargs as f64));
    Ok(return_values(s, co, &[Value::Table(t)]))
}

fn unpack_impl(s: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let t = require_table(s, co, nargs, base, 0, "unpack")?;
    let start = if nargs >= 2 && !s.co_get(co, base + 1).is_nil() {
        require_number(s, co, nargs, base, 1, "unpack")? as i64
    } else {
        1
    };
    let end = if nargs >= 3 && !s.co_get(co, base + 2).is_nil() {
        require_number(s, co, nargs, base, 2, "unpack")? as i64
    } else {
        s.table(t).map_or(0, |t| t.length()) as i64
    };
    if start > end {
        return Ok(0);
    }
    const MAX_UNPACK_RESULTS: i64 = 1_000_000;
    if start < 0 || end > start + MAX_UNPACK_RESULTS {
        return VM::new(s).raise(Some(co), "too many results to unpack", 1);
    }
    let count = (end - start + 1) as usize;
    let mut out: Vec<Value> = Vec::new();
    if out.try_reserve_exact(count).is_err() {
        return VM::new(s).raise(Some(co), "too many results to unpack", 1);
    }
    let mut i = start;
    while i <= end {
        out.push(s.table_get(t, Value::Number(i as f64)));
        i += 1;
    }
    Ok(return_values(s, co, &out))
}

fn table_getn(s: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let t = require_table(s, co, nargs, base, 0, "table.getn")?;
    let len = s.table(t).map_or(0, |t| t.length());
    Ok(return_values(s, co, &[Value::Number(len as f64)]))
}

fn table_maxn(s: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let t = require_table(s, co, nargs, base, 0, "table.maxn")?;
    let mut max_key = 0.0f64;
    if let Some(tab) = s.table(t) {
        for (i, v) in tab.array.iter().enumerate() {
            if !v.is_nil() {
                let k = (i + 1) as f64;
                if k > max_key {
                    max_key = k;
                }
            }
        }
        for he in &tab.entries {
            if he.alive && !he.val.is_nil() {
                if let Value::Number(n) = he.key {
                    if n > max_key {
                        max_key = n;
                    }
                }
            }
        }
    }
    Ok(return_values(s, co, &[Value::Number(max_key)]))
}

fn table_foreach(s: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let t = require_table(s, co, nargs, base, 0, "table.foreach")?;
    let f = if nargs >= 2 {
        s.co_get(co, base + 1)
    } else {
        Value::Nil
    };
    if !f.is_callable() {
        return VM::new(s).raise(
            Some(co),
            "bad argument #2 to 'table.foreach' (function expected)",
            1,
        );
    }
    let arr_len = s.table(t).map_or(0, |t| t.array.len());
    for i in 0..arr_len {
        let v = s.table(t).map_or(Value::Nil, |t| t.array[i]);
        if v.is_nil() {
            continue;
        }
        let res = VM::new(s).call_value(Some(co), f, &[Value::Number((i + 1) as f64), v], 1)?;
        if let Some(first) = res.first() {
            if !first.is_nil() {
                return Ok(return_values(s, co, &[*first]));
            }
        }
    }
    let ent_len = s.table(t).map_or(0, |t| t.entries.len());
    for i in 0..ent_len {
        let Some((k, v, alive)) = s.table(t).map(|t| {
            let he = &t.entries[i];
            (he.key, he.val, he.alive)
        }) else {
            continue;
        };
        if !alive || v.is_nil() {
            continue;
        }
        let res = VM::new(s).call_value(Some(co), f, &[k, v], 1)?;
        if let Some(first) = res.first() {
            if !first.is_nil() {
                return Ok(return_values(s, co, &[*first]));
            }
        }
    }
    Ok(0)
}

fn table_foreachi(s: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let t = require_table(s, co, nargs, base, 0, "table.foreachi")?;
    let f = if nargs >= 2 {
        s.co_get(co, base + 1)
    } else {
        Value::Nil
    };
    if !f.is_callable() {
        return VM::new(s).raise(
            Some(co),
            "bad argument #2 to 'table.foreachi' (function expected)",
            1,
        );
    }
    let len = s.table(t).map_or(0, |t| t.length());
    for i in 1..=len {
        let v = s.table_get(t, Value::Number(i as f64));
        let res = VM::new(s).call_value(Some(co), f, &[Value::Number(i as f64), v], 1)?;
        if let Some(first) = res.first() {
            if !first.is_nil() {
                return Ok(return_values(s, co, &[*first]));
            }
        }
    }
    Ok(0)
}

// ============================================================================
// Math library
// ============================================================================

fn math1(
    s: &mut VMState,
    co: GcRef,
    nargs: i32,
    base: usize,
    name: &str,
    f: fn(f64) -> f64,
) -> NativeResult {
    let x = require_number(s, co, nargs, base, 0, name)?;
    Ok(return_values(s, co, &[Value::Number(f(x))]))
}

fn math_atan(s: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let y = require_number(s, co, nargs, base, 0, "math.atan")?;
    if nargs >= 2 && !s.co_get(co, base + 1).is_nil() {
        let x = require_number(s, co, nargs, base, 1, "math.atan")?;
        return Ok(return_values(s, co, &[Value::Number(y.atan2(x))]));
    }
    Ok(return_values(s, co, &[Value::Number(y.atan())]))
}

fn math_atan2(s: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let y = require_number(s, co, nargs, base, 0, "math.atan2")?;
    let x = require_number(s, co, nargs, base, 1, "math.atan2")?;
    Ok(return_values(s, co, &[Value::Number(y.atan2(x))]))
}

fn math_deg(s: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let r = require_number(s, co, nargs, base, 0, "math.deg")?;
    Ok(return_values(s, co, &[Value::Number(r.to_degrees())]))
}

fn math_rad(s: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let d = require_number(s, co, nargs, base, 0, "math.rad")?;
    Ok(return_values(s, co, &[Value::Number(d.to_radians())]))
}

fn math_fmod(s: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let x = require_number(s, co, nargs, base, 0, "math.fmod")?;
    let y = require_number(s, co, nargs, base, 1, "math.fmod")?;
    Ok(return_values(s, co, &[Value::Number(x % y)]))
}

/// C `frexp`: split into a normalized fraction in [0.5, 1) and a base-2 exponent.
fn frexp(x: f64) -> (f64, i32) {
    if x == 0.0 || x.is_nan() || x.is_infinite() {
        return (x, 0);
    }
    let bits = x.to_bits();
    let exp = ((bits >> 52) & 0x7ff) as i32;
    if exp == 0 {
        // Subnormal: scale into the normal range first.
        let (m, e) = frexp(x * 2f64.powi(64));
        return (m, e - 64);
    }
    let e = exp - 1022;
    let m_bits = (bits & !(0x7ffu64 << 52)) | (1022u64 << 52);
    (f64::from_bits(m_bits), e)
}

fn math_frexp(s: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let x = require_number(s, co, nargs, base, 0, "math.frexp")?;
    let (m, e) = frexp(x);
    Ok(return_values(
        s,
        co,
        &[Value::Number(m), Value::Number(e as f64)],
    ))
}

fn math_ldexp(s: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let m = require_number(s, co, nargs, base, 0, "math.ldexp")?;
    let e = require_number(s, co, nargs, base, 1, "math.ldexp")? as i32;
    Ok(return_values(s, co, &[Value::Number(m * 2f64.powi(e))]))
}

fn math_log(s: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let x = require_number(s, co, nargs, base, 0, "math.log")?;
    if nargs >= 2 && !s.co_get(co, base + 1).is_nil() {
        let b = require_number(s, co, nargs, base, 1, "math.log")?;
        let r = if b == 2.0 {
            x.log2()
        } else if b == 10.0 {
            x.log10()
        } else {
            x.ln() / b.ln()
        };
        return Ok(return_values(s, co, &[Value::Number(r)]));
    }
    Ok(return_values(s, co, &[Value::Number(x.ln())]))
}

fn math_modf(s: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let x = require_number(s, co, nargs, base, 0, "math.modf")?;
    let int_part = x.trunc();
    let frac_part = x - int_part;
    Ok(return_values(
        s,
        co,
        &[Value::Number(int_part), Value::Number(frac_part)],
    ))
}

fn math_pow(s: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let x = require_number(s, co, nargs, base, 0, "math.pow")?;
    let y = require_number(s, co, nargs, base, 1, "math.pow")?;
    Ok(return_values(s, co, &[Value::Number(x.powf(y))]))
}

fn math_min(s: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let mut best = require_number(s, co, nargs, base, 0, "math.min")?;
    for i in 1..nargs {
        let v = require_number(s, co, nargs, base, i, "math.min")?;
        if v < best {
            best = v;
        }
    }
    Ok(return_values(s, co, &[Value::Number(best)]))
}

fn math_max(s: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let mut best = require_number(s, co, nargs, base, 0, "math.max")?;
    for i in 1..nargs {
        let v = require_number(s, co, nargs, base, i, "math.max")?;
        if v > best {
            best = v;
        }
    }
    Ok(return_values(s, co, &[Value::Number(best)]))
}

fn math_clamp(s: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let x = require_number(s, co, nargs, base, 0, "math.clamp")?;
    let lo = require_number(s, co, nargs, base, 1, "math.clamp")?;
    let hi = require_number(s, co, nargs, base, 2, "math.clamp")?;
    // NaN bounds are rejected: C++ writes `!(lo <= hi)`.
    if lo.is_nan() || hi.is_nan() || lo > hi {
        return VM::new(s).raise(
            Some(co),
            "bad argument #3 to 'math.clamp' (max must be >= min)",
            1,
        );
    }
    Ok(return_values(s, co, &[Value::Number(x.clamp(lo, hi))]))
}

fn math_sign(s: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let x = require_number(s, co, nargs, base, 0, "math.sign")?;
    let sg = if x > 0.0 {
        1.0
    } else if x < 0.0 {
        -1.0
    } else {
        0.0
    };
    Ok(return_values(s, co, &[Value::Number(sg)]))
}

fn math_round(s: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let x = require_number(s, co, nargs, base, 0, "math.round")?;
    Ok(return_values(s, co, &[Value::Number(x.round())]))
}

fn math_lerp(s: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let a = require_number(s, co, nargs, base, 0, "math.lerp")?;
    let b = require_number(s, co, nargs, base, 1, "math.lerp")?;
    let t = require_number(s, co, nargs, base, 2, "math.lerp")?;
    let r = if t == 1.0 { b } else { a + (b - a) * t };
    Ok(return_values(s, co, &[Value::Number(r)]))
}

fn math_map(s: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let x = require_number(s, co, nargs, base, 0, "math.map")?;
    let in_min = require_number(s, co, nargs, base, 1, "math.map")?;
    let in_max = require_number(s, co, nargs, base, 2, "math.map")?;
    let out_min = require_number(s, co, nargs, base, 3, "math.map")?;
    let out_max = require_number(s, co, nargs, base, 4, "math.map")?;
    let r = (x - in_min) * (out_max - out_min) / (in_max - in_min) + out_min;
    Ok(return_values(s, co, &[Value::Number(r)]))
}

fn math_isnan(s: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let x = require_number(s, co, nargs, base, 0, "math.isnan")?;
    Ok(return_values(s, co, &[Value::Boolean(x.is_nan())]))
}

fn math_isinf(s: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let x = require_number(s, co, nargs, base, 0, "math.isinf")?;
    Ok(return_values(s, co, &[Value::Boolean(x.is_infinite())]))
}

fn math_isfinite(s: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let x = require_number(s, co, nargs, base, 0, "math.isfinite")?;
    Ok(return_values(s, co, &[Value::Boolean(x.is_finite())]))
}

fn math_randomseed(s: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let sd = require_number(s, co, nargs, base, 0, "math.randomseed")?;
    pcg32_seed(s, sd.to_bits());
    Ok(0)
}

fn math_random(s: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let u = pcg32_double(s);
    if nargs == 0 {
        return Ok(return_values(s, co, &[Value::Number(u)]));
    }
    let random_bound = |s: &mut VMState, idx: i32| -> Result<i64, VmSignal> {
        let d = require_number(s, co, nargs, base, idx, "math.random")?;
        if !d.is_finite()
            || d.floor() != d
            || d < -9_007_199_254_740_992.0
            || d > 9_007_199_254_740_992.0
        {
            return VM::new(s).raise(
                Some(co),
                format!(
                    "bad argument #{} to 'math.random' (number has no integer representation)",
                    idx + 1
                ),
                1,
            );
        }
        Ok(d as i64)
    };
    if nargs == 1 {
        let hi = random_bound(s, 0)?;
        if hi < 1 {
            return VM::new(s).raise(
                Some(co),
                "bad argument #1 to 'math.random' (interval is empty)",
                1,
            );
        }
        let mut r = 1 + (u * hi as f64).floor() as i64;
        if r > hi {
            r = hi;
        }
        return Ok(return_values(s, co, &[Value::Number(r as f64)]));
    }
    if nargs > 2 {
        return VM::new(s).raise(Some(co), "wrong number of arguments to 'math.random'", 1);
    }
    let lo = random_bound(s, 0)?;
    let hi = random_bound(s, 1)?;
    if lo > hi {
        return VM::new(s).raise(
            Some(co),
            "bad argument #2 to 'math.random' (interval is empty)",
            1,
        );
    }
    let span = hi as f64 - lo as f64 + 1.0;
    let mut r = lo as f64 + (u * span).floor();
    if r > hi as f64 {
        r = hi as f64;
    }
    Ok(return_values(s, co, &[Value::Number(r)]))
}

fn math_noise(s: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let x = require_number(s, co, nargs, base, 0, "math.noise")?;
    let y = if nargs >= 2 && !s.co_get(co, base + 1).is_nil() {
        require_number(s, co, nargs, base, 1, "math.noise")?
    } else {
        0.0
    };
    let z = if nargs >= 3 && !s.co_get(co, base + 2).is_nil() {
        require_number(s, co, nargs, base, 2, "math.noise")?
    } else {
        0.0
    };
    Ok(return_values(
        s,
        co,
        &[Value::Number(perlin_noise_3d(x, y, z))],
    ))
}

// ============================================================================
// Registration
// ============================================================================

/// Open the base, coroutine, task, table and math libraries, mirroring the C++
/// `openBaseAndCoreLibs`.
pub fn open_base_and_core_libs(vm: &mut VMState) {
    open_base_globals(vm);
    open_coroutine_lib(vm);
    open_task_lib(vm);
    open_table_lib(vm);
    open_math_lib(vm);
}

fn open_base_globals(vm: &mut VMState) {
    let globals = vm.globals();
    table_set_global(vm, globals, "_G", Value::Table(globals));
    let luau = vm.intern_str("Luau");
    let version_key = vm.intern_str("_VERSION");
    vm.table_set(globals, Value::String(version_key), Value::String(luau));

    register_global_func(vm, "print", base_print);
    register_global_func(vm, "type", base_type);
    register_global_func(vm, "typeof", base_typeof);
    register_global_func(vm, "tostring", base_tostring);
    register_global_func(vm, "tonumber", base_tonumber);
    register_global_func(vm, "next", base_next);

    let next_key = vm.intern_str("next");
    let next_val = vm.table_get(globals, Value::String(next_key));
    let builtin_next = match next_val {
        Value::Native(r) => Some(r),
        _ => None,
    };
    register_global_func_dyn(vm, "pairs", vec![next_val], move |s, co, nargs, base| {
        if nargs < 1 {
            return VM::new(s).raise(Some(co), "missing argument #1 to 'pairs'", 1);
        }
        require_table(s, co, nargs, base, 0, "pairs")?;
        let arg0 = s.co_get(co, base);
        let next_fn = match builtin_next {
            Some(r) => Value::Native(r),
            None => {
                let k = s.intern_str("next");
                let g = s.globals();
                s.table_get(g, Value::String(k))
            }
        };
        Ok(return_values(s, co, &[next_fn, arg0, Value::Nil]))
    });

    let ipairs_iter = vm.new_native_fn("ipairs_iterator", ipairs_iterator);
    pin_object(vm, ipairs_iter);
    register_global_func_dyn(
        vm,
        "ipairs",
        vec![Value::Native(ipairs_iter)],
        move |s, co, nargs, base| {
            require_table(s, co, nargs, base, 0, "ipairs")?;
            let arg0 = s.co_get(co, base);
            Ok(return_values(
                s,
                co,
                &[Value::Native(ipairs_iter), arg0, Value::Number(0.0)],
            ))
        },
    );

    register_global_func(vm, "select", base_select);
    register_global_func(vm, "pcall", base_pcall);
    register_global_func(vm, "xpcall", base_xpcall);
    register_global_func(vm, "error", base_error);
    register_global_func(vm, "assert", base_assert);
    register_global_func(vm, "getmetatable", base_getmetatable);
    register_global_func(vm, "setmetatable", base_setmetatable);
    register_global_func(vm, "rawget", base_rawget);
    register_global_func(vm, "rawset", base_rawset);
    register_global_func(vm, "rawequal", base_rawequal);
    register_global_func(vm, "rawlen", base_rawlen);
    register_global_func(vm, "loadstring", base_loadstring);
    register_global_func(vm, "getfenv", base_getfenv);
    register_global_func(vm, "setfenv", base_setfenv);
    register_global_func(vm, "newproxy", base_newproxy);
    register_global_func(vm, "gcinfo", base_gcinfo);
    register_global_func(vm, "collectgarbage", base_collectgarbage);
}

fn co_wrap(s: &mut VMState, co: GcRef, nargs: i32, base: usize) -> NativeResult {
    let f = if nargs >= 1 {
        s.co_get(co, base)
    } else {
        Value::Nil
    };
    if !f.is_callable() {
        return VM::new(s).raise(
            Some(co),
            "bad argument #1 to 'coroutine.wrap' (function expected)",
            1,
        );
    }
    let new_co = s.new_coroutine();
    if let Some(c) = s.coroutine_mut(new_co) {
        c.status = clvm_core::CoStatus::Suspended;
    }
    s.co_set(new_co, 0, f);
    s.co_set_top(new_co, 1);
    s.write_barrier_val(new_co, f);

    let wrapper = s.new_native(
        "wrapped_coroutine",
        NativeFunc::Dynamic(std::rc::Rc::new(
            move |s: &mut VMState, caller_co: GcRef, wnargs: i32, wbase: usize| {
                co_wrap_impl(s, caller_co, wnargs, wbase, new_co)
            },
        )),
    );
    if let Some(n) = s.native_mut(wrapper) {
        n.upvals.push(Value::Coroutine(new_co));
    }
    Ok(return_values(s, co, &[Value::Native(wrapper)]))
}

fn open_coroutine_lib(vm: &mut VMState) {
    let co_lib = vm.new_table(0, 12);
    register_lib_func(vm, co_lib, "create", co_create);
    register_lib_func(vm, co_lib, "resume", co_resume);
    register_lib_func(vm, co_lib, "yield", co_yield);
    register_lib_func(vm, co_lib, "status", co_status);
    register_lib_func(vm, co_lib, "running", co_running);
    register_lib_func(vm, co_lib, "isyieldable", co_isyieldable);
    register_lib_func(vm, co_lib, "close", co_close);
    register_lib_func(vm, co_lib, "finally", co_finally);
    register_lib_func(vm, co_lib, "wrap", co_wrap);
    table_set_global(vm, vm.globals(), "coroutine", Value::Table(co_lib));
}

fn open_task_lib(vm: &mut VMState) {
    let task_lib = vm.new_table(0, 16);
    register_lib_func(vm, task_lib, "spawn", task_spawn);
    register_lib_func(vm, task_lib, "defer", task_defer);
    register_lib_func(vm, task_lib, "delay", task_delay);
    register_lib_func(vm, task_lib, "wait", task_wait);
    register_lib_func(vm, task_lib, "cancel", task_cancel);
    register_lib_func(vm, task_lib, "synchronize", task_synchronize);
    register_lib_func(vm, task_lib, "desynchronize", task_desynchronize);
    table_set_global(vm, vm.globals(), "task", Value::Table(task_lib));
}

fn open_table_lib(vm: &mut VMState) {
    let tab_lib = vm.new_table(0, 16);
    register_lib_func(vm, tab_lib, "create", table_create);
    register_lib_func(vm, tab_lib, "insert", table_insert);
    register_lib_func(vm, tab_lib, "remove", table_remove);
    register_lib_func(vm, tab_lib, "concat", table_concat);
    register_lib_func(vm, tab_lib, "sort", table_sort);
    register_lib_func(vm, tab_lib, "move", table_move);
    register_lib_func(vm, tab_lib, "find", table_find);
    register_lib_func(vm, tab_lib, "clear", table_clear);
    register_lib_func(vm, tab_lib, "freeze", table_freeze);
    register_lib_func(vm, tab_lib, "isfrozen", table_isfrozen);
    register_lib_func(vm, tab_lib, "clone", table_clone);
    register_lib_func(vm, tab_lib, "pack", table_pack);
    register_lib_func(vm, tab_lib, "unpack", unpack_impl);
    register_global_func(vm, "unpack", unpack_impl);
    register_lib_func(vm, tab_lib, "getn", table_getn);
    register_lib_func(vm, tab_lib, "maxn", table_maxn);
    register_lib_func(vm, tab_lib, "foreach", table_foreach);
    register_lib_func(vm, tab_lib, "foreachi", table_foreachi);
    register_global_func(vm, "foreach", table_foreach);
    register_global_func(vm, "foreachi", table_foreachi);
    table_set_global(vm, vm.globals(), "table", Value::Table(tab_lib));
}

/// One unary math function entry: library name and implementation.
type MathUnary = (&'static str, fn(f64) -> f64);

fn open_math_lib(vm: &mut VMState) {
    let math_lib = vm.new_table(0, 40);
    const PI: f64 = std::f64::consts::PI;
    let pi_key = vm.intern_str("pi");
    vm.table_set(math_lib, Value::String(pi_key), Value::Number(PI));
    let huge_key = vm.intern_str("huge");
    vm.table_set(
        math_lib,
        Value::String(huge_key),
        Value::Number(f64::INFINITY),
    );

    let unary: [MathUnary; 14] = [
        ("abs", f64::abs),
        ("acos", f64::acos),
        ("asin", f64::asin),
        ("ceil", f64::ceil),
        ("cos", f64::cos),
        ("cosh", f64::cosh),
        ("exp", f64::exp),
        ("floor", f64::floor),
        ("log10", f64::log10),
        ("sin", f64::sin),
        ("sinh", f64::sinh),
        ("sqrt", f64::sqrt),
        ("tan", f64::tan),
        ("tanh", f64::tanh),
    ];
    for (name, f) in unary {
        register_lib_func_dyn(vm, math_lib, name, Vec::new(), move |s, co, nargs, base| {
            math1(s, co, nargs, base, name, f)
        });
    }

    register_lib_func(vm, math_lib, "atan", math_atan);
    register_lib_func(vm, math_lib, "atan2", math_atan2);
    register_lib_func(vm, math_lib, "deg", math_deg);
    register_lib_func(vm, math_lib, "rad", math_rad);
    register_lib_func(vm, math_lib, "fmod", math_fmod);
    register_lib_func(vm, math_lib, "frexp", math_frexp);
    register_lib_func(vm, math_lib, "ldexp", math_ldexp);
    register_lib_func(vm, math_lib, "log", math_log);
    register_lib_func(vm, math_lib, "modf", math_modf);
    register_lib_func(vm, math_lib, "pow", math_pow);
    register_lib_func(vm, math_lib, "min", math_min);
    register_lib_func(vm, math_lib, "max", math_max);
    register_lib_func(vm, math_lib, "clamp", math_clamp);
    register_lib_func(vm, math_lib, "sign", math_sign);
    register_lib_func(vm, math_lib, "round", math_round);
    register_lib_func(vm, math_lib, "lerp", math_lerp);
    register_lib_func(vm, math_lib, "map", math_map);
    register_lib_func(vm, math_lib, "isnan", math_isnan);
    register_lib_func(vm, math_lib, "isinf", math_isinf);
    register_lib_func(vm, math_lib, "isfinite", math_isfinite);
    register_lib_func(vm, math_lib, "randomseed", math_randomseed);
    register_lib_func(vm, math_lib, "random", math_random);
    register_lib_func(vm, math_lib, "noise", math_noise);

    table_set_global(vm, vm.globals(), "math", Value::Table(math_lib));
}
