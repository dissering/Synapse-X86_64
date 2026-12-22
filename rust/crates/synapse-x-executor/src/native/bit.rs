// The legacy `bit` library used to be a pure-Lua reimplementation inside the
// extensions wrapper. Every operation is 32-bit unsigned integer math, so it
// lives here; the wrapper only builds the public table out of these callbacks.

use std::arch::asm;
use std::ffi::c_char;

use guest::layout::{LS_BASE, LS_TOP, TAG_NUMBER, TAG_STRING, TSTRING_DATA, TSTRING_LEN,
    TVALUE_STRIDE};
use guest::memory::{plausible_ptr, read_ptr, read_raw, read_u32, write_ptr, write_raw};

const PUSH_CCLOSURE_RVA: usize = 0x236_554f;
const SET_FIELD_RVA: usize = 0x236_4694;
const LUA_GLOBALSINDEX: i32 = -10002;
const MOD: f64 = 4_294_967_296.0;
const MOD_BITS: u64 = 1 << 32;
const MAX_TEXT_BYTES: usize = 1024 * 1024;

struct FsRestore(usize);
impl FsRestore {
    fn new() -> Self {
        let mut base = 0;
        unsafe { asm!("rdfsbase {}", out(reg) base, options(nostack, preserves_flags)); }
        if base == 0 { base = elixir_win::guard::expected_guest_fs(); }
        Self(base)
    }
}
impl Drop for FsRestore {
    fn drop(&mut self) {
        unsafe { asm!("wrfsbase {}", in(reg) self.0, options(nostack, preserves_flags)); }
    }
}

fn argument_count(lua_state: usize) -> usize {
    let Some(base) = read_ptr(lua_state + LS_BASE) else { return 0; };
    let Some(top) = read_ptr(lua_state + LS_TOP) else { return 0; };
    top.saturating_sub(base) / TVALUE_STRIDE
}

fn argument_cell(lua_state: usize, index: usize) -> Option<usize> {
    let base = read_ptr(lua_state + LS_BASE).filter(|&p| plausible_ptr(p))?;
    let top = read_ptr(lua_state + LS_TOP)?;
    let cell = base.checked_add(index.checked_sub(1)?.checked_mul(TVALUE_STRIDE)?)?;
    (top >= cell + TVALUE_STRIDE).then_some(cell)
}

fn is_space(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\n' | 0x0b | 0x0c | b'\r')
}

// Luau's tonumber is strtod plus a hex form. Numbers reach this library as
// either numbers or numeric strings, so mirror both without the VM.
fn parse_number(bytes: &[u8]) -> Option<f64> {
    let text = std::str::from_utf8(bytes).ok()?;
    let trimmed = text.trim_matches(|character: char| matches!(character,
        ' ' | '\t' | '\n' | '\u{b}' | '\u{c}' | '\r'));
    if trimmed.is_empty() { return None; }
    let (sign, unsigned) = match trimmed.as_bytes()[0] {
        b'-' => (-1.0, &trimmed[1..]),
        b'+' => (1.0, &trimmed[1..]),
        _ => (1.0, trimmed),
    };
    let lower = unsigned.to_ascii_lowercase();
    if let Some(hex) = lower.strip_prefix("0x") {
        if hex.is_empty() || !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) { return None; }
        return Some(sign * u64::from_str_radix(hex, 16).ok()? as f64);
    }
    trimmed.parse::<f64>().ok()
}

fn number_argument(lua_state: usize, index: usize) -> Option<f64> {
    let cell = argument_cell(lua_state, index)?;
    match read_u32(cell + 12)? {
        TAG_NUMBER => Some(f64::from_bits(read_ptr(cell)? as u64)),
        TAG_STRING => {
            let string = read_ptr(cell).filter(|&p| plausible_ptr(p))?;
            let length = read_u32(string + TSTRING_LEN)? as usize;
            if length > MAX_TEXT_BYTES { return None; }
            let mut bytes = vec![0u8; length];
            if length > 0 && !read_raw(string + TSTRING_DATA, &mut bytes) { return None; }
            parse_number(&bytes)
        },
        _ => None,
    }
}

fn tobit(value: f64) -> u32 {
    if value.is_nan() || value.is_infinite() { return 0; }
    let integer = if value >= 0.0 { value.floor() } else { value.ceil() };
    integer.rem_euclid(MOD) as u32
}

fn shift_count(value: f64) -> u32 {
    if value.is_nan() || value.is_infinite() { return 0; }
    let integer = if value >= 0.0 { value.floor() } else { value.ceil() };
    (integer.rem_euclid(32.0)) as u32
}

fn multiply(a: u32, b: u32) -> u32 {
    let a = u64::from(a);
    let b = u64::from(b);
    let a_low = a % 65536;
    let a_high = (a - a_low) / 65536;
    let b_low = b % 65536;
    let b_high = (b - b_low) / 65536;
    let low = a_low * b_low;
    let middle = a_low * b_high + a_high * b_low;
    ((low + (middle % 65536) * 65536) % MOD_BITS) as u32
}

fn push_number(lua_state: usize, value: f64) -> i32 {
    let Some(top) = read_ptr(lua_state + LS_TOP).filter(|&p| plausible_ptr(p)) else { return 0; };
    let mut cell = [0u8; TVALUE_STRIDE];
    cell[..8].copy_from_slice(&value.to_bits().to_le_bytes());
    cell[12..16].copy_from_slice(&TAG_NUMBER.to_le_bytes());
    if write_raw(top, &cell) && write_ptr(lua_state + LS_TOP, top + TVALUE_STRIDE) { 1 } else { 0 }
}

fn first_value(lua_state: usize) -> Option<f64> {
    let value = number_argument(lua_state, 1)?;
    Some(value)
}

fn variadic(lua_state: usize, operation: fn(u32, u32) -> u32) -> i32 {
    let count = argument_count(lua_state);
    if count == 0 { return push_number(lua_state, 0.0); }
    let mut result: Option<u32> = None;
    for index in 1..=count {
        if let Some(number) = number_argument(lua_state, index) {
            let current = tobit(number);
            result = Some(match result {
                None => current,
                Some(previous) => operation(previous, current),
            });
        }
    }
    push_number(lua_state, f64::from(result.unwrap_or(0)))
}

fn push_error(lua_state: usize, message: &str) -> i32 {
    let Some(top) = read_ptr(lua_state + LS_TOP).filter(|&p| plausible_ptr(p)) else { return 0; };
    if !write_raw(top, &[0u8; TVALUE_STRIDE]) || !write_ptr(lua_state + LS_TOP, top + TVALUE_STRIDE) {
        return 0;
    }
    if crate::native::fs::push_bytes(lua_state, message.as_bytes()) == 1 { 2 } else { 1 }
}

fn unary(lua_state: usize, operation: fn(f64) -> f64) -> i32 {
    match first_value(lua_state) {
        Some(value) => push_number(lua_state, operation(value)),
        None => push_error(lua_state, "number expected"),
    }
}

unsafe extern "sysv64" fn badd(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    variadic(lua_state, |a, b| a.wrapping_add(b))
}

unsafe extern "sysv64" fn bsub(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    variadic(lua_state, |a, b| a.wrapping_sub(b))
}

unsafe extern "sysv64" fn bmul(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    variadic(lua_state, multiply)
}

unsafe extern "sysv64" fn bdiv(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    variadic(lua_state, |a, b| if b == 0 { 0 } else { a / b })
}

unsafe extern "sysv64" fn band(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    variadic(lua_state, |a, b| a & b)
}

unsafe extern "sysv64" fn bor(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    variadic(lua_state, |a, b| a | b)
}

unsafe extern "sysv64" fn bxor(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    variadic(lua_state, |a, b| a ^ b)
}

unsafe extern "sysv64" fn bnot(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    unary(lua_state, |value| f64::from(!tobit(value)))
}

unsafe extern "sysv64" fn bswap(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    unary(lua_state, |value| f64::from(tobit(value).swap_bytes()))
}

unsafe extern "sysv64" fn ror(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let (Some(value), Some(count)) = (number_argument(lua_state, 1), number_argument(lua_state, 2))
        else { return push_error(lua_state, "number expected"); };
    push_number(lua_state, f64::from(tobit(value).rotate_right(shift_count(count))))
}

unsafe extern "sysv64" fn rol(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let (Some(value), Some(count)) = (number_argument(lua_state, 1), number_argument(lua_state, 2))
        else { return push_error(lua_state, "number expected"); };
    push_number(lua_state, f64::from(tobit(value).rotate_left(shift_count(count))))
}

unsafe extern "sysv64" fn lshift(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let (Some(value), Some(count)) = (number_argument(lua_state, 1), number_argument(lua_state, 2))
        else { return push_error(lua_state, "number expected"); };
    push_number(lua_state, f64::from(tobit(value).wrapping_shl(shift_count(count))))
}

unsafe extern "sysv64" fn rshift(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let (Some(value), Some(count)) = (number_argument(lua_state, 1), number_argument(lua_state, 2))
        else { return push_error(lua_state, "number expected"); };
    push_number(lua_state, f64::from(tobit(value).wrapping_shr(shift_count(count))))
}

unsafe extern "sysv64" fn arshift(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let (Some(value), Some(count)) = (number_argument(lua_state, 1), number_argument(lua_state, 2))
        else { return push_error(lua_state, "number expected"); };
    let current = tobit(value);
    let count = shift_count(count);
    if count == 0 { return push_number(lua_state, f64::from(current)); }
    push_number(lua_state, f64::from(((current as i32) >> count) as u32))
}

unsafe extern "sysv64" fn tohex(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    match first_value(lua_state) {
        Some(value) => crate::native::fs::push_bytes(lua_state, format!("{:08x}", tobit(value)).as_bytes()),
        None => push_error(lua_state, "number expected"),
    }
}

unsafe extern "sysv64" fn tobit_callback(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    match first_value(lua_state) {
        Some(value) => push_number(lua_state, f64::from(tobit(value))),
        None => push_error(lua_state, "number expected"),
    }
}

pub fn register() -> Result<(), String> {
    let snapshot = guest::exec::ready_snapshot()?;
    guest::exec::with_guest_fs(|| unsafe {
        let push: unsafe extern "sysv64" fn(usize, unsafe extern "sysv64" fn(usize) -> i32,
            *const c_char, i32, usize) = std::mem::transmute(snapshot.image_base + PUSH_CCLOSURE_RVA);
        let set: unsafe extern "sysv64" fn(usize, i32, *const c_char) =
            std::mem::transmute(snapshot.image_base + SET_FIELD_RVA);
        for (name, callback) in [
            (c"__synx_bit_badd", badd as unsafe extern "sysv64" fn(usize) -> i32),
            (c"__synx_bit_bsub", bsub),
            (c"__synx_bit_bmul", bmul),
            (c"__synx_bit_bdiv", bdiv),
            (c"__synx_bit_band", band),
            (c"__synx_bit_bor", bor),
            (c"__synx_bit_bxor", bxor),
            (c"__synx_bit_bnot", bnot),
            (c"__synx_bit_bswap", bswap),
            (c"__synx_bit_ror", ror),
            (c"__synx_bit_rol", rol),
            (c"__synx_bit_lshift", lshift),
            (c"__synx_bit_rshift", rshift),
            (c"__synx_bit_arshift", arshift),
            (c"__synx_bit_tohex", tohex),
            (c"__synx_bit_tobit", tobit_callback),
        ] {
            push(snapshot.lua_state, callback, name.as_ptr(), 0, 0);
            set(snapshot.lua_state, LUA_GLOBALSINDEX, name.as_ptr());
        }
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reference_variadic(values: &[f64], operation: fn(u32, u32) -> u32) -> u32 {
        let mut result: Option<u32> = None;
        for value in values {
            let current = tobit(*value);
            result = Some(match result { None => current, Some(previous) => operation(previous, current) });
        }
        result.unwrap_or(0)
    }

    #[test]
    fn tobit_truncates_wraps_and_rejects_non_finite() {
        assert_eq!(tobit(0.0), 0);
        assert_eq!(tobit(1.9), 1);
        assert_eq!(tobit(-1.9), u32::MAX);
        assert_eq!(tobit(-0.5), 0);
        assert_eq!(tobit(4294967296.0), 0);
        assert_eq!(tobit(4294967297.0), 1);
        assert_eq!(tobit(-4294967296.0), 0);
        assert_eq!(tobit(f64::NAN), 0);
        assert_eq!(tobit(f64::INFINITY), 0);
        assert_eq!(tobit(f64::NEG_INFINITY), 0);
    }

    #[test]
    fn arithmetic_matches_wrapping_semantics() {
        assert_eq!(reference_variadic(&[1.0, 2.0, 3.0], |a, b| a.wrapping_add(b)), 6);
        assert_eq!(reference_variadic(&[1.0], |a, b| a.wrapping_add(b)), 1);
        assert_eq!(reference_variadic(&[], |a, b| a.wrapping_add(b)), 0);
        assert_eq!(reference_variadic(&[0.0, 1.0], |a, b| a.wrapping_sub(b)), u32::MAX);
        assert_eq!(reference_variadic(&[-1.0, 1.0], |a, b| a.wrapping_sub(b)), u32::MAX - 1);
        assert_eq!(multiply(0xffff_ffff, 0xffff_ffff), 1);
        assert_eq!(multiply(0x1234_5678, 0x9abc_def0), 0x1234_5678u64.wrapping_mul(0x9abc_def0) as u32);
        assert_eq!(multiply(65536, 65536), 0);
        assert_eq!(reference_variadic(&[100.0, 7.0], |a, b| if b == 0 { 0 } else { a / b }), 14);
        assert_eq!(reference_variadic(&[100.0, 0.0], |a, b| if b == 0 { 0 } else { a / b }), 0);
    }

    #[test]
    fn bitwise_operations_match_bit32() {
        assert_eq!(reference_variadic(&[f64::from(0xf0f0u32), f64::from(0x0ff0u32)], |a, b| a & b), 0x00f0);
        assert_eq!(reference_variadic(&[f64::from(0xf0f0u32), f64::from(0x0ff0u32)], |a, b| a | b), 0xfff0);
        assert_eq!(reference_variadic(&[f64::from(0xf0f0u32), f64::from(0x0ff0u32)], |a, b| a ^ b), 0xff00);
        assert_eq!(!tobit(0.0), u32::MAX);
        assert_eq!(!tobit(0x0f0f_0f0f as f64), 0xf0f0_f0f0);
        assert_eq!(tobit(0x1234_5678 as f64).swap_bytes(), 0x7856_3412);
        for value in [0u32, 1, 0x1234_5678, 0xffff_ffff, 0x8000_0000] {
            assert_eq!(tobit(f64::from(value)).swap_bytes(), value.swap_bytes());
        }
    }

    #[test]
    fn shifts_and_rotates_match_lua_math() {
        let value = 0x1234_5678u32;
        assert_eq!(tobit(f64::from(value)).rotate_left(8), value.rotate_left(8));
        assert_eq!(tobit(f64::from(value)).rotate_right(8), value.rotate_right(8));
        assert_eq!(tobit(f64::from(value)).wrapping_shl(4), value.wrapping_shl(4));
        assert_eq!(tobit(f64::from(value)).wrapping_shr(4), value.wrapping_shr(4));
        assert_eq!(((0x8000_0001u32 as i32) >> 1) as u32, 0xc000_0000);
        assert_eq!(shift_count(32.0), 0);
        assert_eq!(shift_count(33.0), 1);
        assert_eq!(shift_count(-1.0), 31);
        assert_eq!(shift_count(f64::NAN), 0);
    }

    #[test]
    fn tohex_is_eight_lowercase_digits() {
        for value in [0u32, 1, 0xdead_beef, 0xffff_ffff, 0x00ff_00ff] {
            assert_eq!(format!("{:08x}", tobit(f64::from(value))), format!("{value:08x}"));
        }
    }

    #[test]
    fn parse_number_matches_luau_tonumber_shapes() {
        assert_eq!(parse_number(b"42"), Some(42.0));
        assert_eq!(parse_number(b" 42 "), Some(42.0));
        assert_eq!(parse_number(b"-1.5"), Some(-1.5));
        assert_eq!(parse_number(b"1e3"), Some(1000.0));
        assert_eq!(parse_number(b".5"), Some(0.5));
        assert_eq!(parse_number(b"0x10"), Some(16.0));
        assert_eq!(parse_number(b"-0Xf"), Some(-15.0));
        assert_eq!(parse_number(b"0x"), None);
        assert_eq!(parse_number(b"abc"), None);
        assert_eq!(parse_number(b""), None);
        assert_eq!(parse_number(b"inf"), Some(f64::INFINITY));
        assert!(parse_number(b"nan").unwrap().is_nan());
    }
}
