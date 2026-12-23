// The `bit` table: sixteen independent field closures assembled natively.
//
// Each field owns its argument contract. The arithmetic and logic fields are
// variadic and coerce every argument the way Lua arithmetic does; the
// conversion, rotate and shift fields are strict and raise "number expected"
// for a missing or non-numeric required argument.

use std::arch::asm;

use guest::layout::{LS_BASE, LS_TOP, TAG_NUMBER, TAG_STRING, TSTRING_DATA, TSTRING_LEN,
    TVALUE_STRIDE};
use guest::memory::{plausible_ptr, read_ptr, read_raw, read_u32, write_ptr, write_raw};

use crate::native::support;

const MOD: f64 = 4_294_967_296.0;
const MOD_BITS: u64 = 1 << 32;
const MAX_TEXT_BYTES: usize = 1024 * 1024;
const NUMBER_EXPECTED: &str = "number expected";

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

// Luau's tonumber is strtod plus a hex form. Numbers reach this library as
// either numbers or numeric strings, so mirror both without the VM.
pub(crate) fn parse_number(bytes: &[u8]) -> Option<f64> {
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

/// One entry of the public `bit` table. The variant decides the argument
/// contract: variadic fields skip non-numbers, strict fields refuse them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Field {
    Badd, Bsub, Bmul, Bdiv, Band, Bor, Bxor,
    Bnot, Bswap, Ror, Rol, Lshift, Rshift, Arshift, Tohex, Tobit,
}

#[derive(Clone, PartialEq, Eq, Debug)]
enum FieldValue {
    Number(u32),
    Text(String),
}

impl Field {
    const ALL: [Self; 16] = [
        Self::Badd, Self::Bsub, Self::Bmul, Self::Bdiv,
        Self::Band, Self::Bor, Self::Bxor,
        Self::Bnot, Self::Bswap, Self::Ror, Self::Rol,
        Self::Lshift, Self::Rshift, Self::Arshift,
        Self::Tohex, Self::Tobit,
    ];

    fn name(self) -> &'static str {
        match self {
            Self::Badd => "badd", Self::Bsub => "bsub", Self::Bmul => "bmul",
            Self::Bdiv => "bdiv", Self::Band => "band", Self::Bor => "bor",
            Self::Bxor => "bxor", Self::Bnot => "bnot", Self::Bswap => "bswap",
            Self::Ror => "ror", Self::Rol => "rol", Self::Lshift => "lshift",
            Self::Rshift => "rshift", Self::Arshift => "arshift",
            Self::Tohex => "tohex", Self::Tobit => "tobit",
        }
    }

    fn callback(self) -> unsafe extern "sysv64" fn(usize) -> i32 {
        match self {
            Self::Badd => bit_badd, Self::Bsub => bit_bsub, Self::Bmul => bit_bmul,
            Self::Bdiv => bit_bdiv, Self::Band => bit_band, Self::Bor => bit_bor,
            Self::Bxor => bit_bxor, Self::Bnot => bit_bnot, Self::Bswap => bit_bswap,
            Self::Ror => bit_ror, Self::Rol => bit_rol, Self::Lshift => bit_lshift,
            Self::Rshift => bit_rshift, Self::Arshift => bit_arshift,
            Self::Tohex => bit_tohex, Self::Tobit => bit_tobit,
        }
    }

    #[cfg(test)]
    fn strict(self) -> bool {
        !matches!(self, Self::Badd | Self::Bsub | Self::Bmul | Self::Bdiv
            | Self::Band | Self::Bor | Self::Bxor)
    }

    /// Required argument count for strict fields; variadic fields have none.
    #[cfg(test)]
    fn required_arguments(self) -> Option<usize> {
        if !self.strict() { return None; }
        Some(match self {
            Self::Ror | Self::Rol | Self::Lshift | Self::Rshift | Self::Arshift => 2,
            _ => 1,
        })
    }
}

fn required(arguments: &[Option<f64>], index: usize) -> Result<f64, &'static str> {
    arguments.get(index).copied().flatten().ok_or(NUMBER_EXPECTED)
}

fn variadic(arguments: &[Option<f64>], operation: fn(u32, u32) -> u32) -> u32 {
    let mut result: Option<u32> = None;
    for argument in arguments.iter().flatten() {
        let current = tobit(*argument);
        result = Some(match result {
            None => current,
            Some(previous) => operation(previous, current),
        });
    }
    result.unwrap_or(0)
}

/// Pure core of every field, shared by the closures and the unit tests.
fn evaluate(field: Field, arguments: &[Option<f64>]) -> Result<FieldValue, &'static str> {
    match field {
        Field::Badd => Ok(FieldValue::Number(variadic(arguments, |a, b| a.wrapping_add(b)))),
        Field::Bsub => Ok(FieldValue::Number(variadic(arguments, |a, b| a.wrapping_sub(b)))),
        Field::Bmul => Ok(FieldValue::Number(variadic(arguments, multiply))),
        Field::Bdiv => Ok(FieldValue::Number(variadic(arguments,
            |a, b| a.checked_div(b).unwrap_or(0)))),
        Field::Band => Ok(FieldValue::Number(variadic(arguments, |a, b| a & b))),
        Field::Bor => Ok(FieldValue::Number(variadic(arguments, |a, b| a | b))),
        Field::Bxor => Ok(FieldValue::Number(variadic(arguments, |a, b| a ^ b))),
        Field::Bnot => Ok(FieldValue::Number(!tobit(required(arguments, 0)?))),
        Field::Bswap => Ok(FieldValue::Number(tobit(required(arguments, 0)?).swap_bytes())),
        Field::Ror => Ok(FieldValue::Number(
            tobit(required(arguments, 0)?).rotate_right(shift_count(required(arguments, 1)?)))),
        Field::Rol => Ok(FieldValue::Number(
            tobit(required(arguments, 0)?).rotate_left(shift_count(required(arguments, 1)?)))),
        Field::Lshift => Ok(FieldValue::Number(
            tobit(required(arguments, 0)?).wrapping_shl(shift_count(required(arguments, 1)?)))),
        Field::Rshift => Ok(FieldValue::Number(
            tobit(required(arguments, 0)?).wrapping_shr(shift_count(required(arguments, 1)?)))),
        Field::Arshift => {
            let value = tobit(required(arguments, 0)?);
            let count = shift_count(required(arguments, 1)?);
            Ok(FieldValue::Number(if count == 0 { value } else {
                ((value as i32) >> count) as u32
            }))
        },
        Field::Tohex => Ok(FieldValue::Text(format!("{:08x}", tobit(required(arguments, 0)?)))),
        Field::Tobit => Ok(FieldValue::Number(tobit(required(arguments, 0)?))),
    }
}

fn dispatch(lua_state: usize, field: Field) -> i32 {
    let count = argument_count(lua_state);
    let mut arguments = Vec::with_capacity(count);
    for index in 1..=count {
        arguments.push(number_argument(lua_state, index));
    }
    match evaluate(field, &arguments) {
        Ok(FieldValue::Number(value)) => push_number(lua_state, f64::from(value)),
        Ok(FieldValue::Text(text)) => crate::native::fs::push_bytes(lua_state, text.as_bytes()),
        Err(message) => support::fail(lua_state, message),
    }
}

macro_rules! field_callbacks {
    ($($callback:ident => $field:ident),+ $(,)?) => {
        $(
            unsafe extern "sysv64" fn $callback(lua_state: usize) -> i32 {
                let _fs = FsRestore::new();
                dispatch(lua_state, Field::$field)
            }
        )+
    };
}

field_callbacks!(
    bit_badd => Badd, bit_bsub => Bsub, bit_bmul => Bmul, bit_bdiv => Bdiv,
    bit_band => Band, bit_bor => Bor, bit_bxor => Bxor,
    bit_bnot => Bnot, bit_bswap => Bswap, bit_ror => Ror, bit_rol => Rol,
    bit_lshift => Lshift, bit_rshift => Rshift, bit_arshift => Arshift,
    bit_tohex => Tohex, bit_tobit => Tobit,
);

pub fn register() -> Result<(), String> {
    let snapshot = guest::exec::ready_snapshot()?;
    support::install(snapshot.image_base, snapshot.lua_state)?;
    let lua_state = snapshot.lua_state;
    let saved_top = read_ptr(lua_state + LS_TOP)
        .filter(|&top| plausible_ptr(top))
        .ok_or("bit library stack is unreadable")?;
    let mut callbacks = support::Callbacks::new()
        .ok_or("bit library thunk page is unavailable")?;
    let table = support::create_table(lua_state, 0, Field::ALL.len() as i32)
        .ok_or("bit library table could not be created")?;
    for field in Field::ALL {
        let name = field.name();
        let cname = std::ffi::CString::new(name).map_err(|error| error.to_string())?;
        let slot = read_ptr(lua_state + LS_TOP).ok_or("bit library stack is unreadable")?;
        let thunk = callbacks.thunk(field.callback()).ok_or("bit library thunk is unavailable")?;
        let closure = support::push_closure(lua_state, thunk, &cname, &[])
            .ok_or("bit library closure could not be created")?;
        if !write_ptr(lua_state + LS_TOP, slot) {
            return Err("bit library stack could not be restored".into());
        }
        if !support::set_field_value(lua_state, table, name, &support::function_cell(closure)) {
            return Err(format!("bit.{name} could not be installed"));
        }
    }
    if !support::publish_value(lua_state, "bit", &support::table_cell(table)) {
        return Err("bit library could not be published".into());
    }
    write_ptr(lua_state + LS_TOP, saved_top);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn valid_arguments(field: Field) -> Vec<Option<f64>> {
        match field {
            Field::Badd | Field::Bsub | Field::Bmul | Field::Bdiv
            | Field::Band | Field::Bor | Field::Bxor => vec![Some(12.0), Some(10.0)],
            Field::Ror | Field::Rol | Field::Lshift | Field::Rshift | Field::Arshift =>
                vec![Some(0x1234_5678 as f64), Some(8.0)],
            _ => vec![Some(0x1234_5678 as f64)],
        }
    }

    fn number(field: Field, arguments: &[Option<f64>]) -> u32 {
        match evaluate(field, arguments) {
            Ok(FieldValue::Number(value)) => value,
            other => panic!("{}: {other:?}", field.name()),
        }
    }

    #[test]
    fn field_names_are_exact_unique_and_in_install_order() {
        let expected = ["badd", "bsub", "bmul", "bdiv", "band", "bor", "bxor", "bnot",
            "bswap", "ror", "rol", "lshift", "rshift", "arshift", "tohex", "tobit"];
        assert_eq!(Field::ALL.map(Field::name), expected);
        let names: HashSet<&str> = expected.into_iter().collect();
        assert_eq!(names.len(), expected.len());
    }

    #[test]
    fn every_field_succeeds_on_its_valid_arguments() {
        for field in Field::ALL {
            let value = evaluate(field, &valid_arguments(field))
                .unwrap_or_else(|message| panic!("{}: {message}", field.name()));
            assert_eq!(matches!(value, FieldValue::Text(_)), field == Field::Tohex,
                "{} result kind", field.name());
        }
    }

    #[test]
    fn every_strict_field_raises_number_expected_per_required_argument() {
        assert_eq!(NUMBER_EXPECTED, "number expected");
        for field in Field::ALL.into_iter().filter(|field| field.strict()) {
            let required = field.required_arguments().unwrap();
            for index in 0..required {
                let mut arguments = valid_arguments(field);
                arguments[index] = None;
                assert_eq!(evaluate(field, &arguments), Err(NUMBER_EXPECTED),
                    "{} argument {}", field.name(), index + 1);
            }
            let short = &valid_arguments(field)[..required - 1];
            assert_eq!(evaluate(field, short), Err(NUMBER_EXPECTED),
                "{} short argument list", field.name());
        }
        for field in Field::ALL.into_iter().filter(|field| !field.strict()) {
            assert_eq!(field.required_arguments(), None);
        }
        // Strict fields only look at their required prefix.
        assert_eq!(evaluate(Field::Ror, &[Some(1.0), Some(1.0), None]),
            evaluate(Field::Ror, &[Some(1.0), Some(1.0)]));
    }

    #[test]
    fn variadic_fields_skip_non_numbers_and_empty_is_zero() {
        for field in Field::ALL.into_iter().filter(|field| !field.strict()) {
            assert_eq!(number(field, &[]), 0, "{}", field.name());
            assert_eq!(number(field, &[None, Some(5.0), None]), number(field, &[Some(5.0)]),
                "{}", field.name());
        }
        assert_eq!(number(Field::Badd, &[Some(1.0), Some(2.0), Some(3.0)]), 6);
        assert_eq!(number(Field::Bsub, &[Some(0.0), Some(1.0)]), u32::MAX);
        assert_eq!(number(Field::Band, &[Some(0xf0f0u32 as f64), Some(0x0ff0u32 as f64)]), 0x00f0);
        assert_eq!(number(Field::Bor, &[Some(0xf0f0u32 as f64), Some(0x0ff0u32 as f64)]), 0xfff0);
        assert_eq!(number(Field::Bxor, &[Some(0xf0f0u32 as f64), Some(0x0ff0u32 as f64)]), 0xff00);
        assert_eq!(number(Field::Bdiv, &[Some(100.0), Some(0.0)]), 0);
        assert_eq!(multiply(0xffff_ffff, 0xffff_ffff), 1);
    }

    #[test]
    fn each_field_matches_its_operation() {
        let value = 0x1234_5678u32;
        assert_eq!(number(Field::Bnot, &[Some(0.0)]), u32::MAX);
        assert_eq!(number(Field::Bswap, &[Some(value as f64)]), value.swap_bytes());
        assert_eq!(number(Field::Ror, &[Some(value as f64), Some(8.0)]), value.rotate_right(8));
        assert_eq!(number(Field::Rol, &[Some(value as f64), Some(8.0)]), value.rotate_left(8));
        assert_eq!(number(Field::Lshift, &[Some(value as f64), Some(4.0)]), value.wrapping_shl(4));
        assert_eq!(number(Field::Rshift, &[Some(value as f64), Some(4.0)]), value.wrapping_shr(4));
        assert_eq!(number(Field::Arshift, &[Some(0x8000_0001u32 as f64), Some(1.0)]), 0xc000_0000);
        assert_eq!(number(Field::Arshift, &[Some(0x8000_0001u32 as f64), Some(0.0)]), 0x8000_0001);
        assert_eq!(evaluate(Field::Tohex, &[Some(0xdead_beefu32 as f64)]),
            Ok(FieldValue::Text("deadbeef".into())));
        assert_eq!(number(Field::Tobit, &[Some(-1.0)]), u32::MAX);
    }

    #[test]
    fn shifts_and_rotates_wrap_their_count() {
        let value = 0x1234_5678u32;
        assert_eq!(number(Field::Ror, &[Some(value as f64), Some(32.0)]), value);
        assert_eq!(number(Field::Ror, &[Some(value as f64), Some(-1.0)]), value.rotate_right(31));
        assert_eq!(number(Field::Lshift, &[Some(value as f64), Some(33.0)]), value.wrapping_shl(1));
        assert_eq!(number(Field::Rshift, &[Some(value as f64), Some(32.0)]), value);
        assert_eq!(shift_count(f64::NAN), 0);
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
