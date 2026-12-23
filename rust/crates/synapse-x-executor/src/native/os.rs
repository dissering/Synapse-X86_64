//! Native executor `os` library.
//!
//! Executor scripts get their own `os` table: the game's library stays
//! untouched, time functions read the host clock, and `getenv` is read-only
//! over a fixed allowlist. Process and filesystem entries never make the
//! copy, so `os.exit`, `os.remove` and `os.rename` stay exactly as sandboxed
//! as Roblox leaves them.

use std::arch::asm;
use std::ffi::c_char;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use guest::layout::{LS_BASE, LS_GLOBALS, LS_STACK_LAST, LS_TOP, TAG_BOOLEAN, TAG_FUNCTION,
    TAG_NIL, TAG_NUMBER, TAG_STRING, TAG_TABLE, TAG_THREAD, TSTRING_DATA, TSTRING_LEN,
    TVALUE_STRIDE};
use guest::memory::{plausible_ptr, read_ptr, read_raw, read_u32, read_u8, write_ptr, write_raw};

const CREATE_TABLE_RVA: usize = 0x236_5184;
const SET_TABLE_RVA: usize = 0x236_4756;
const PUSH_CCLOSURE_RVA: usize = 0x236_554f;
const ERROR_SENTINEL: i32 = -2;
const STOCK_OS_UNAVAILABLE: usize = usize::MAX;
const MAX_TEXT_BYTES: usize = 1024 * 1024;
const MAX_FIELD_KEY_LEN: usize = 64;
const MAX_NODE_SCAN: usize = 1 << 18;
const MAX_GLOBAL_CHAIN: usize = 8;
const TAG_MASK: u32 = 0x0f;
const TAG_LIGHTUSERDATA: u32 = 2;
const TAG_VECTOR: u32 = 4;
const TAG_USERDATA: u32 = 8;
const TABLE_LSIZENODE_OFFSET: usize = 4;
const TABLE_NODE_OFFSET: usize = 0x10;
const TABLE_METATABLE_OFFSET: usize = 0x28;
const TABLE_NODE_STRIDE: usize = 0x20;
const NODE_VALUE_TAG_OFFSET: usize = 0x0c;
const NODE_KEY_PTR_OFFSET: usize = 0x10;
const NODE_KEY_TAG_OFFSET: usize = 0x1c;

/// Environment names executor scripts may read. The Lua-facing filter keeps
/// denied names away from the provider native; the provider keeps its own
/// copy of the list because it is the authoritative gate.
const ENVIRONMENT_NAMES: &[&str] = &[
    "USERNAME", "USERPROFILE", "HOMEDRIVE", "HOMEPATH", "TEMP", "TMP",
    "SystemRoot", "windir", "COMPUTERNAME", "NUMBER_OF_PROCESSORS",
    "PROCESSOR_ARCHITECTURE", "OS", "LANG", "TZ",
];

const FORMAT_SPECIFIERS: &[u8] = b"aAbBcdHIjmMpSUwWxXyYzZ%";
const WEEKDAY_SHORT: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
const WEEKDAY_LONG: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
const MONTH_SHORT: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
const MONTH_LONG: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July",
    "August", "September", "October", "November", "December"];

static IMAGE_BASE: AtomicUsize = AtomicUsize::new(0);
static EXECUTOR_GLOBALS: AtomicUsize = AtomicUsize::new(0);
/// Zero until resolved, `STOCK_OS_UNAVAILABLE` when the game library cannot
/// be reached, otherwise the address of the game's own `os` table.
static STOCK_OS: AtomicUsize = AtomicUsize::new(0);
static LAST_CLOCK: Mutex<f64> = Mutex::new(0.0);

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

fn cell_tag(cell: &[u8; TVALUE_STRIDE]) -> u32 {
    u32::from_le_bytes(cell[12..16].try_into().unwrap()) & TAG_MASK
}

fn cell_address(cell: &[u8; TVALUE_STRIDE]) -> usize {
    usize::from_le_bytes(cell[..8].try_into().unwrap())
}

fn cell_from(value: usize, tag: u32) -> [u8; TVALUE_STRIDE] {
    let mut cell = [0u8; TVALUE_STRIDE];
    cell[..8].copy_from_slice(&value.to_le_bytes());
    cell[12..16].copy_from_slice(&tag.to_le_bytes());
    cell
}

fn cell_f64(value: f64) -> [u8; TVALUE_STRIDE] {
    let mut cell = [0u8; TVALUE_STRIDE];
    cell[..8].copy_from_slice(&value.to_bits().to_le_bytes());
    cell[12..16].copy_from_slice(&TAG_NUMBER.to_le_bytes());
    cell
}

fn cell_boolean(value: bool) -> [u8; TVALUE_STRIDE] {
    let mut cell = [0u8; TVALUE_STRIDE];
    cell[0] = value as u8;
    cell[12..16].copy_from_slice(&TAG_BOOLEAN.to_le_bytes());
    cell
}

fn nil_cell() -> [u8; TVALUE_STRIDE] { cell_from(0, TAG_NIL) }
fn function_cell(value: usize) -> [u8; TVALUE_STRIDE] { cell_from(value, TAG_FUNCTION) }
fn table_cell(value: usize) -> [u8; TVALUE_STRIDE] { cell_from(value, TAG_TABLE) }

fn read_cell(address: usize) -> Option<[u8; TVALUE_STRIDE]> {
    let mut cell = [0u8; TVALUE_STRIDE];
    read_raw(address, &mut cell).then_some(cell)
}

fn number_value(cell: &[u8; TVALUE_STRIDE]) -> Option<f64> {
    if cell_tag(cell) != TAG_NUMBER { return None; }
    Some(f64::from_bits(u64::from_le_bytes(cell[..8].try_into().ok()?)))
}

fn string_value(cell: &[u8; TVALUE_STRIDE]) -> Option<Vec<u8>> {
    if cell_tag(cell) != TAG_STRING { return None; }
    let string = cell_address(cell);
    if !plausible_ptr(string) { return None; }
    let length = read_u32(string + TSTRING_LEN)? as usize;
    if length > MAX_TEXT_BYTES { return None; }
    let mut bytes = vec![0u8; length];
    if length > 0 && !read_raw(string + TSTRING_DATA, &mut bytes) { return None; }
    Some(bytes)
}

fn type_name(tag: u32) -> &'static str {
    match tag {
        TAG_NIL => "nil",
        TAG_BOOLEAN => "boolean",
        TAG_LIGHTUSERDATA => "userdata",
        TAG_NUMBER => "number",
        TAG_VECTOR => "vector",
        TAG_STRING => "string",
        TAG_TABLE => "table",
        TAG_FUNCTION => "function",
        TAG_USERDATA => "userdata",
        TAG_THREAD => "thread",
        _ => "userdata",
    }
}

fn cell_type_name(cell: &[u8; TVALUE_STRIDE]) -> &'static str { type_name(cell_tag(cell)) }

fn is_table_object(pointer: usize) -> bool {
    plausible_ptr(pointer) && read_u8(pointer + 1) == Some(TAG_TABLE as u8)
}

fn lookup_string_field(table: usize, key: &str) -> Option<(usize, u32)> {
    if !is_table_object(table) { return None; }
    let lsizenode = read_u8(table + TABLE_LSIZENODE_OFFSET)?;
    if lsizenode > 20 { return None; }
    let count = 1usize << lsizenode;
    if count > MAX_NODE_SCAN { return None; }
    let nodes = read_ptr(table + TABLE_NODE_OFFSET).filter(|&p| plausible_ptr(p))?;
    let mut bytes = [0u8; MAX_FIELD_KEY_LEN];
    for index in 0..count {
        let entry = index.checked_mul(TABLE_NODE_STRIDE).and_then(|offset| nodes.checked_add(offset))?;
        if read_u32(entry + NODE_KEY_TAG_OFFSET)? & TAG_MASK != TAG_STRING { continue; }
        let string = read_ptr(entry + NODE_KEY_PTR_OFFSET).filter(|&p| plausible_ptr(p))?;
        if read_u8(string + 1) != Some(TAG_STRING as u8) { continue; }
        let length = read_u32(string + TSTRING_LEN)? as usize;
        if length == 0 || length > MAX_FIELD_KEY_LEN || length != key.len() { continue; }
        if !read_raw(string + TSTRING_DATA, &mut bytes[..length]) { continue; }
        if bytes[..length] != *key.as_bytes() { continue; }
        return Some((read_ptr(entry).unwrap_or(0), read_u32(entry + NODE_VALUE_TAG_OFFSET)?));
    }
    None
}

fn table_field(table: usize, name: &str) -> Option<[u8; TVALUE_STRIDE]> {
    lookup_string_field(table, name).map(|(value, tag)| cell_from(value, tag))
}

fn table_field_function(table: usize, name: &str) -> Option<usize> {
    lookup_string_field(table, name)
        .filter(|(_, tag)| tag & TAG_MASK == TAG_FUNCTION)
        .map(|(value, _)| value)
}

/// Resolves a global through the executor table and its `__index` chain, the
/// way the wrapper's bare global reads do at call time.
fn global_value(lua_state: usize, name: &str) -> Option<[u8; TVALUE_STRIDE]> {
    let globals = match EXECUTOR_GLOBALS.load(Ordering::Acquire) {
        0 => read_ptr(lua_state + LS_GLOBALS)?,
        saved => saved,
    };
    if !is_table_object(globals) { return None; }
    let mut table = globals;
    for _ in 0..MAX_GLOBAL_CHAIN {
        if let Some((value, tag)) = lookup_string_field(table, name) {
            if tag & TAG_MASK != TAG_NIL { return Some(cell_from(value, tag)); }
        }
        let metatable = read_ptr(table + TABLE_METATABLE_OFFSET).filter(|&p| is_table_object(p))?;
        match lookup_string_field(metatable, "__index") {
            Some((next, tag)) if tag & TAG_MASK == TAG_TABLE && is_table_object(next) => table = next,
            _ => return None,
        }
    }
    None
}

fn global_function(lua_state: usize, name: &str) -> Option<usize> {
    global_value(lua_state, name)
        .filter(|cell| cell_tag(cell) == TAG_FUNCTION)
        .map(|cell| cell_address(&cell))
}

/// `rawget(getgenv(), name)`: no metatable chain, like the wrapper.
fn executor_raw_field(lua_state: usize, name: &str) -> Option<[u8; TVALUE_STRIDE]> {
    let globals = match EXECUTOR_GLOBALS.load(Ordering::Acquire) {
        0 => read_ptr(lua_state + LS_GLOBALS)?,
        saved => saved,
    };
    table_field(globals, name)
}

fn executor_global_function(lua_state: usize, name: &str) -> Option<usize> {
    executor_raw_field(lua_state, name)
        .filter(|cell| cell_tag(cell) == TAG_FUNCTION)
        .map(|cell| cell_address(&cell))
}

fn argument_cell(lua_state: usize, index: usize) -> Option<[u8; TVALUE_STRIDE]> {
    let base = read_ptr(lua_state + LS_BASE).filter(|&p| plausible_ptr(p))?;
    let top = read_ptr(lua_state + LS_TOP)?;
    let slot = base.checked_add(index.checked_sub(1)?.checked_mul(TVALUE_STRIDE)?)?;
    if slot >= top { return None; }
    read_cell(slot)
}

fn result_cell(lua_state: usize, index: usize) -> Option<[u8; TVALUE_STRIDE]> {
    let base = read_ptr(lua_state + LS_BASE)?;
    read_cell(base + index * TVALUE_STRIDE)
}

fn append_cell(lua_state: usize, cell: &[u8; TVALUE_STRIDE]) -> bool {
    let Some(top) = read_ptr(lua_state + LS_TOP).filter(|&p| plausible_ptr(p)) else {
        return false;
    };
    let Some(last) = read_ptr(lua_state + LS_STACK_LAST).filter(|&p| p >= top) else {
        return false;
    };
    if last - top < TVALUE_STRIDE { return false; }
    write_raw(top, cell) && write_ptr(lua_state + LS_TOP, top + TVALUE_STRIDE)
}

fn push_number(lua_state: usize, value: f64) -> i32 {
    if append_cell(lua_state, &cell_f64(value)) { 1 } else { 0 }
}

fn push_nil(lua_state: usize) -> i32 {
    if append_cell(lua_state, &nil_cell()) { 1 } else { 0 }
}

fn push_text(lua_state: usize, text: &[u8]) -> Option<[u8; TVALUE_STRIDE]> {
    let top = read_ptr(lua_state + LS_TOP).filter(|&p| plausible_ptr(p))?;
    if crate::native::fs::push_bytes(lua_state, text) != 1 { return None; }
    read_cell(top)
}

/// Pushes an error message and returns the sentinel the callback thunk turns
/// into a guest `lua_error`.
fn fail(lua_state: usize, message: &str) -> i32 {
    let _ = crate::native::fs::push_bytes(lua_state, message.as_bytes());
    ERROR_SENTINEL
}

fn set_table_value(lua_state: usize, table: &[u8; TVALUE_STRIDE],
    key: &[u8; TVALUE_STRIDE], value: &[u8; TVALUE_STRIDE]) -> bool {
    let image = IMAGE_BASE.load(Ordering::Acquire);
    if image == 0 { return false; }
    type Set = unsafe extern "sysv64" fn(usize, *const u8, *const u8, *const u8);
    let set: Set = unsafe { std::mem::transmute(image + SET_TABLE_RVA) };
    guest::exec::with_guest_fs(|| unsafe {
        set(lua_state, table.as_ptr(), key.as_ptr(), value.as_ptr());
    });
    true
}

fn set_field_value(lua_state: usize, table: usize, name: &str,
    value: &[u8; TVALUE_STRIDE]) -> bool {
    let Some(top) = read_ptr(lua_state + LS_TOP) else { return false; };
    let Some(key) = push_text(lua_state, name.as_bytes()) else { return false; };
    let ok = set_table_value(lua_state, &table_cell(table), &key, value);
    let _ = write_ptr(lua_state + LS_TOP, top);
    ok
}

fn create_table(lua_state: usize, array: i32, hash: i32) -> Option<usize> {
    let image = IMAGE_BASE.load(Ordering::Acquire);
    if image == 0 { return None; }
    type Create = unsafe extern "sysv64" fn(usize, i32, i32);
    let create: Create = unsafe { std::mem::transmute(image + CREATE_TABLE_RVA) };
    guest::exec::with_guest_fs(|| unsafe { create(lua_state, array, hash); });
    read_ptr(lua_state + LS_TOP)
        .and_then(|top| top.checked_sub(TVALUE_STRIDE))
        .and_then(read_ptr)
        .filter(|&p| is_table_object(p))
}

/// Calls `closure` with `arguments`, leaving the results at the frame base.
fn call_lua(lua_state: usize, closure: usize,
    arguments: &[[u8; TVALUE_STRIDE]]) -> Result<usize, usize> {
    let Some(base) = read_ptr(lua_state + LS_BASE).filter(|&p| plausible_ptr(p)) else { return Err(0); };
    let Some(last) = read_ptr(lua_state + LS_STACK_LAST) else { return Err(0); };
    let Some(required) = arguments.len().checked_add(1)
        .and_then(|count| count.checked_mul(TVALUE_STRIDE))
        .and_then(|bytes| base.checked_add(bytes)) else { return Err(0); };
    if required > last { return Err(0); }
    for (index, cell) in arguments.iter().enumerate() {
        if !write_raw(base + index * TVALUE_STRIDE, cell) { return Err(0); }
    }
    if !write_ptr(lua_state + LS_TOP, base + arguments.len() * TVALUE_STRIDE) { return Err(0); }
    let count = crate::native::newcclosure::yieldable_call(lua_state, closure);
    if count == usize::MAX { return Err(usize::MAX); }
    if count == crate::native::newcclosure::runtime_error_address() { return Err(count); }
    Ok(count)
}

// ---------------------------------------------------------------------------
// Calendar math. Everything here mirrors the Lua wrapper exactly: Luau
// numbers are doubles, so the port keeps f64 arithmetic and Lua's floored
// modulo rather than switching to integers.
// ---------------------------------------------------------------------------

fn floor_div(numerator: f64, denominator: f64) -> f64 { (numerator / denominator).floor() }

/// Lua's numeric `%`: fmod with the divisor's sign.
fn lua_mod(numerator: f64, denominator: f64) -> f64 {
    let result = numerator % denominator;
    if result * denominator < 0.0 { result + denominator } else { result }
}

/// C casts time_t arguments by truncation toward zero; whole seconds keep the
/// calendar math identical to the VM's own os.date.
fn whole_seconds(value: f64) -> f64 {
    if value >= 0.0 { value.floor() } else { value.ceil() }
}

/// Howard Hinnant's civil-date algorithms: exact for negative years, where the
/// VM's Julian-day os.time table path gives up and returns nil.
fn days_from_civil(year: f64, month: f64, day: f64) -> f64 {
    let mut year = year;
    if month <= 2.0 { year -= 1.0 }
    let era = floor_div(year, 400.0);
    let year_of_era = year - era * 400.0;
    let shifted_month = lua_mod(month + 9.0, 12.0);
    let day_of_year = floor_div(153.0 * shifted_month + 2.0, 5.0) + day - 1.0;
    let day_of_era = year_of_era * 365.0 + floor_div(year_of_era, 4.0)
        - floor_div(year_of_era, 100.0) + day_of_year;
    era * 146097.0 + day_of_era - 719468.0
}

fn civil_from_days(days: f64) -> (f64, f64, f64) {
    let shifted = days + 719468.0;
    let era = floor_div(shifted, 146097.0);
    let day_of_era = shifted - era * 146097.0;
    let year_of_era = floor_div(day_of_era - floor_div(day_of_era, 1460.0)
        + floor_div(day_of_era, 36524.0) - floor_div(day_of_era, 146096.0), 365.0);
    let mut year = year_of_era + era * 400.0;
    let day_of_year = day_of_era - (365.0 * year_of_era + floor_div(year_of_era, 4.0)
        - floor_div(year_of_era, 100.0));
    let shifted_month = floor_div(5.0 * day_of_year + 2.0, 153.0);
    let day = day_of_year - floor_div(153.0 * shifted_month + 2.0, 5.0) + 1.0;
    let month = if shifted_month < 10.0 { shifted_month + 3.0 } else { shifted_month - 9.0 };
    if month <= 2.0 { year += 1.0 }
    (year, month, day)
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct DateParts {
    year: f64,
    month: f64,
    day: f64,
    hour: f64,
    min: f64,
    sec: f64,
    wday: f64,
    yday: f64,
    isdst: bool,
}

fn utc_parts(seconds: f64) -> DateParts {
    let whole = whole_seconds(seconds);
    let days = floor_div(whole, 86400.0);
    let remainder = whole - days * 86400.0;
    let (year, month, day) = civil_from_days(days);
    DateParts {
        year, month, day,
        hour: floor_div(remainder, 3600.0),
        min: floor_div(lua_mod(remainder, 3600.0), 60.0),
        sec: lua_mod(remainder, 60.0),
        wday: lua_mod(days + 4.0, 7.0) + 1.0,
        yday: days - days_from_civil(year, 1.0, 1.0) + 1.0,
        isdst: false,
    }
}

/// Normalizes out-of-range fields (month 13, day 32) the way mktime does.
fn parts_epoch(year: f64, month: f64, day: f64, hour: f64, min: f64, sec: f64) -> f64 {
    let total_months = year * 12.0 + month - 1.0;
    let normalized_year = floor_div(total_months, 12.0);
    let normalized_month = total_months - normalized_year * 12.0 + 1.0;
    let days = days_from_civil(normalized_year, normalized_month, 1.0) + day - 1.0;
    whole_seconds(days * 86400.0 + hour * 3600.0 + min * 60.0 + sec)
}

fn epoch_from_parts(parts: &DateParts) -> f64 {
    parts_epoch(parts.year, parts.month, parts.day, parts.hour, parts.min, parts.sec)
}

fn number_text(value: f64) -> Vec<u8> {
    if value.is_finite() && value == value.trunc() && value.abs() < 1e15 {
        format!("{}", value as i64).into_bytes()
    } else {
        format!("{value}").into_bytes()
    }
}

fn zero_pad(value: f64, width: usize) -> Vec<u8> {
    let mut text = number_text(whole_seconds(value).abs());
    while text.len() < width { text.insert(0, b'0'); }
    let mut output = Vec::with_capacity(text.len() + 1);
    if value < 0.0 { output.push(b'-'); }
    output.extend_from_slice(&text);
    output
}

fn space_pad(value: f64, width: usize) -> Vec<u8> {
    let mut text = number_text(whole_seconds(value));
    while text.len() < width { text.insert(0, b' '); }
    text
}

fn weekday_short(index: f64) -> &'static [u8] { WEEKDAY_SHORT[index_text(index, 7)].as_bytes() }
fn weekday_long(index: f64) -> &'static [u8] { WEEKDAY_LONG[index_text(index, 7)].as_bytes() }
fn month_short(index: f64) -> &'static [u8] { MONTH_SHORT[index_text(index, 12)].as_bytes() }
fn month_long(index: f64) -> &'static [u8] { MONTH_LONG[index_text(index, 12)].as_bytes() }

/// Lua indexes the name tables with a float field; clamp to the table bounds
/// so a corrupted part can never index out of range.
fn index_text(index: f64, length: usize) -> usize {
    if !index.is_finite() { return 0; }
    let index = index.trunc() as i64;
    (index.clamp(1, length as i64) - 1) as usize
}

/// C-locale strftime for the specifiers the VM accepts, used only when the host
/// cannot format an instant itself (pre-epoch local times on Windows).
fn format_time(format: &[u8], parts: &DateParts, zone_name: &str, zone_offset: f64) -> Vec<u8> {
    let mut output = Vec::new();
    let mut index = 0usize;
    while index < format.len() {
        let byte = format[index];
        if byte != b'%' {
            output.push(byte);
            index += 1;
            continue;
        }
        let specifier = format.get(index + 1).copied().unwrap_or(0);
        index += 2;
        match specifier {
            b'a' => output.extend_from_slice(weekday_short(parts.wday)),
            b'A' => output.extend_from_slice(weekday_long(parts.wday)),
            b'b' => output.extend_from_slice(month_short(parts.month)),
            b'B' => output.extend_from_slice(month_long(parts.month)),
            b'c' => output.extend_from_slice(&format_time(b"%a %b %e %H:%M:%S %Y",
                parts, zone_name, zone_offset)),
            b'd' => output.extend_from_slice(&zero_pad(parts.day, 2)),
            b'e' => output.extend_from_slice(&space_pad(parts.day, 2)),
            b'H' => output.extend_from_slice(&zero_pad(parts.hour, 2)),
            b'I' => {
                let hour = lua_mod(parts.hour, 12.0);
                output.extend_from_slice(&zero_pad(if hour == 0.0 { 12.0 } else { hour }, 2));
            }
            b'j' => output.extend_from_slice(&zero_pad(parts.yday, 3)),
            b'm' => output.extend_from_slice(&zero_pad(parts.month, 2)),
            b'M' => output.extend_from_slice(&zero_pad(parts.min, 2)),
            b'p' => output.extend_from_slice(if parts.hour < 12.0 { b"AM" } else { b"PM" }),
            b'S' => output.extend_from_slice(&zero_pad(parts.sec, 2)),
            b'U' => output.extend_from_slice(&zero_pad(floor_div(parts.yday + 7.0 - parts.wday, 7.0), 2)),
            b'w' => output.extend_from_slice(number_text(parts.wday - 1.0).as_slice()),
            b'W' => output.extend_from_slice(&zero_pad(
                floor_div(parts.yday + 7.0 - lua_mod(parts.wday + 5.0, 7.0), 7.0), 2)),
            b'x' => output.extend_from_slice(&format_time(b"%m/%d/%y", parts, zone_name, zone_offset)),
            b'X' => output.extend_from_slice(&format_time(b"%H:%M:%S", parts, zone_name, zone_offset)),
            b'y' => output.extend_from_slice(&zero_pad(lua_mod(parts.year, 100.0), 2)),
            b'Y' => output.extend_from_slice(&zero_pad(parts.year, 4)),
            b'z' => {
                let sign = if zone_offset < 0.0 { b'-' } else { b'+' };
                let magnitude = zone_offset.abs();
                output.push(sign);
                output.extend_from_slice(&zero_pad(floor_div(magnitude, 3600.0), 2));
                output.extend_from_slice(&zero_pad(floor_div(lua_mod(magnitude, 3600.0), 60.0), 2));
            }
            b'Z' => output.extend_from_slice(zone_name.as_bytes()),
            b'%' => output.push(b'%'),
            0 => output.push(b'%'),
            other => { output.push(b'%'); output.push(other); }
        }
    }
    output
}

fn validate_time_format(format: &[u8]) -> Result<(), String> {
    let mut index = 0usize;
    while index < format.len() {
        if format[index] == b'%' {
            if let Some(&specifier) = format.get(index + 1) {
                if !FORMAT_SPECIFIERS.contains(&specifier) {
                    return Err("bad argument #1 to 'date' (invalid conversion specifier)".into());
                }
            }
            index += 2;
        } else {
            index += 1;
        }
    }
    Ok(())
}

/// `tonumber` for a value coming out of a date table: numbers pass through,
/// strings use the VM's C-number syntax, everything else is nil.
fn tonumber_cell(cell: &[u8; TVALUE_STRIDE]) -> Option<f64> {
    match cell_tag(cell) {
        TAG_NUMBER => number_value(cell),
        TAG_STRING => parse_number(&string_value(cell)?),
        _ => None,
    }
}

/// The accepted forms of `luaO_str2d`: C strtod with surrounding whitespace,
/// plus the hexadecimal-integer retry. Rust's float parser covers the decimal
/// grammar (including inf/nan); hex is handled here.
fn parse_number(bytes: &[u8]) -> Option<f64> {
    let text = std::str::from_utf8(bytes).ok()?;
    let trimmed = text.trim_matches(|c: char| c.is_ascii_whitespace());
    if trimmed.is_empty() { return None; }
    if let Ok(value) = trimmed.parse::<f64>() { return Some(value); }
    let (negative, digits) = match trimmed.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, trimmed.strip_prefix('+').unwrap_or(trimmed)),
    };
    let hex = digits.strip_prefix("0x").or_else(|| digits.strip_prefix("0X"))?;
    if hex.is_empty() || !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) { return None; }
    let value = u64::from_str_radix(hex, 16).ok()? as f64;
    Some(if negative { -value } else { value })
}

fn date_field(table: usize, name: &str, default: Option<f64>) -> Result<f64, String> {
    if let Some(cell) = table_field(table, name) {
        if let Some(number) = tonumber_cell(&cell) { return Ok(number); }
    }
    match default {
        Some(default) => Ok(default),
        None => Err(format!("field '{name}' missing in date table")),
    }
}

fn number_argument(cell: Option<[u8; TVALUE_STRIDE]>, position: usize,
    name: &str) -> Result<f64, String> {
    if let Some(cell) = cell.as_ref() {
        if let Some(number) = tonumber_cell(cell) { return Ok(number); }
    }
    let kind = cell.as_ref().map_or("nil", |cell| cell_type_name(cell));
    Err(format!("bad argument #{position} to '{name}' (number expected, got {kind})"))
}

fn allowed_environment_name(name: &[u8]) -> Option<&'static str> {
    ENVIRONMENT_NAMES.iter().copied()
        .find(|allowed| allowed.as_bytes().eq_ignore_ascii_case(name))
}

// ---------------------------------------------------------------------------
// Guest access: game os functions, protected calls and result tables.
// ---------------------------------------------------------------------------

fn stock_os(lua_state: usize) -> Option<usize> {
    let cached = STOCK_OS.load(Ordering::Acquire);
    if cached == STOCK_OS_UNAVAILABLE { return None; }
    if cached != 0 { return Some(cached); }
    let resolved = (|| {
        let getrenv = global_function(lua_state, "getrenv")?;
        let count = call_lua(lua_state, getrenv, &[]).ok()?;
        if count < 1 { return None; }
        let cell = result_cell(lua_state, 0)?;
        if cell_tag(&cell) != TAG_TABLE { return None; }
        let environment = cell_address(&cell);
        if !is_table_object(environment) { return None; }
        table_field_function(environment, "os")
    })();
    STOCK_OS.store(resolved.unwrap_or(STOCK_OS_UNAVAILABLE), Ordering::Release);
    resolved
}

fn stock_function(lua_state: usize, name: &str) -> Option<usize> {
    stock_os(lua_state).and_then(|os| table_field_function(os, name))
}

/// Calls a stock function and reads its first result as a number.
fn call_number(lua_state: usize, closure: usize, arguments: &[[u8; TVALUE_STRIDE]]) -> Option<f64> {
    let count = call_lua(lua_state, closure, arguments).ok()?;
    if count < 1 { return None; }
    result_cell(lua_state, 0).as_ref().and_then(number_value)
}

fn wall_millis_seconds() -> f64 {
    match SystemTime::now().duration_since(UNIX_EPOCH) {
        Ok(elapsed) => elapsed.as_millis() as f64 / 1000.0,
        Err(_) => 0.0,
    }
}

fn wall_seconds(lua_state: usize) -> f64 {
    if let Some(stock_time) = stock_function(lua_state, "time") {
        if let Some(value) = call_number(lua_state, stock_time, &[]) {
            if !value.is_nan() { return value; }
        }
    }
    wall_millis_seconds()
}

/// `stock_date("*t", seconds)`; on success the table is left at the frame base.
fn stock_local_table(lua_state: usize, seconds: f64) -> Option<usize> {
    let stock_date = stock_function(lua_state, "date")?;
    let format = push_text(lua_state, b"*t")?;
    let count = call_lua(lua_state, stock_date, &[format, cell_f64(seconds)]).ok()?;
    if count < 1 { return None; }
    let cell = result_cell(lua_state, 0)?;
    if cell_tag(&cell) != TAG_TABLE { return None; }
    let table = cell_address(&cell);
    is_table_object(table).then_some(table)
}

fn local_offset(lua_state: usize, seconds: f64) -> Option<f64> {
    let table = stock_local_table(lua_state, seconds)?;
    let parts = DateParts {
        year: table_number_field(table, "year")?,
        month: table_number_field(table, "month")?,
        day: table_number_field(table, "day")?,
        hour: table_number_field(table, "hour")?,
        min: table_number_field(table, "min")?,
        sec: table_number_field(table, "sec")?,
        wday: 0.0,
        yday: 0.0,
        isdst: false,
    };
    let offset = epoch_from_parts(&parts) - epoch_from_parts(&utc_parts(seconds));
    if offset.is_nan() { return None; }
    Some(offset)
}

fn table_number_field(table: usize, name: &str) -> Option<f64> {
    table_field(table, name).as_ref().and_then(number_value)
}

fn push_parts_table(lua_state: usize, parts: &DateParts) -> bool {
    let Some(table) = create_table(lua_state, 0, 9) else { return false; };
    let fields = [
        ("year", cell_f64(parts.year)),
        ("month", cell_f64(parts.month)),
        ("day", cell_f64(parts.day)),
        ("hour", cell_f64(parts.hour)),
        ("min", cell_f64(parts.min)),
        ("sec", cell_f64(parts.sec)),
        ("wday", cell_f64(parts.wday)),
        ("yday", cell_f64(parts.yday)),
        ("isdst", cell_boolean(parts.isdst)),
    ];
    for (name, value) in fields {
        if !set_field_value(lua_state, table, name, &value) { return false; }
    }
    true
}

fn local_parts(lua_state: usize, seconds: f64) -> DateParts {
    if let Some(table) = stock_local_table(lua_state, seconds) {
        let parts = DateParts {
            year: table_number_field(table, "year").unwrap_or(0.0),
            month: table_number_field(table, "month").unwrap_or(0.0),
            day: table_number_field(table, "day").unwrap_or(0.0),
            hour: table_number_field(table, "hour").unwrap_or(0.0),
            min: table_number_field(table, "min").unwrap_or(0.0),
            sec: table_number_field(table, "sec").unwrap_or(0.0),
            wday: table_number_field(table, "wday").unwrap_or(0.0),
            yday: table_number_field(table, "yday").unwrap_or(0.0),
            isdst: table_field(table, "isdst")
                .is_some_and(|cell| cell_tag(&cell) == TAG_BOOLEAN && cell[0] != 0),
        };
        return parts;
    }
    // Windows localtime refuses pre-epoch instants; borrow the offset from the
    // nearest representable one so the broken-down fields still exist.
    let offset = local_offset(lua_state, seconds)
        .or_else(|| local_offset(lua_state, seconds.max(0.0)))
        .unwrap_or(0.0);
    let mut parts = utc_parts(seconds + offset);
    parts.isdst = false;
    parts
}

// ---------------------------------------------------------------------------
// Public os functions.
// ---------------------------------------------------------------------------

fn os_time(lua_state: usize) -> i32 {
    let value = argument_cell(lua_state, 1);
    let nil = value.as_ref().is_none_or(|cell| cell_tag(cell) == TAG_NIL);
    if nil { return push_number(lua_state, wall_seconds(lua_state)); }
    let cell = value.unwrap();
    if cell_tag(&cell) != TAG_TABLE {
        return fail(lua_state, &format!(
            "bad argument #1 to 'time' (table expected, got {})", cell_type_name(&cell)));
    }
    let table = cell_address(&cell);
    let fields = (|| -> Result<[f64; 6], String> {
        Ok([
            date_field(table, "year", None)?,
            date_field(table, "month", None)?,
            date_field(table, "day", None)?,
            date_field(table, "hour", Some(12.0))?,
            date_field(table, "min", Some(0.0))?,
            date_field(table, "sec", Some(0.0))?,
        ])
    })();
    match fields {
        // Luau reads the table as UTC, so isdst carries no meaning here.
        Ok([year, month, day, hour, min, sec]) =>
            push_number(lua_state, parts_epoch(year, month, day, hour, min, sec)),
        Err(message) => fail(lua_state, &message),
    }
}

fn os_date(lua_state: usize) -> i32 {
    let format_argument = argument_cell(lua_state, 1);
    let value_argument = argument_cell(lua_state, 2);
    let mut format = match format_argument.as_ref() {
        None => b"%c".to_vec(),
        Some(cell) if cell_tag(cell) == TAG_NIL => b"%c".to_vec(),
        Some(cell) => match string_value(cell) {
            Some(bytes) => bytes,
            None => return fail(lua_state, &format!(
                "bad argument #1 to 'date' (string expected, got {})", cell_type_name(cell))),
        },
    };
    let value = match value_argument.as_ref() {
        None => wall_seconds(lua_state),
        Some(cell) if cell_tag(cell) == TAG_NIL => wall_seconds(lua_state),
        Some(cell) => match number_value(cell) {
            Some(number) => number,
            None => return fail(lua_state, &format!(
                "bad argument #2 to 'date' (number expected, got {})", cell_type_name(cell))),
        },
    };
    let utc = format.first() == Some(&b'!');
    if utc { format.remove(0); }
    if format == b"*t" {
        if utc {
            return if push_parts_table(lua_state, &utc_parts(value)) { 1 } else { 0 };
        }
        if stock_local_table(lua_state, value).is_some() { return 1; }
        return if push_parts_table(lua_state, &local_parts(lua_state, value)) { 1 } else { 0 };
    }
    if let Err(message) = validate_time_format(&format) { return fail(lua_state, &message); }
    if let Some(stock_date) = stock_function(lua_state, "date") {
        let mut requested = Vec::with_capacity(format.len() + 1);
        if utc { requested.push(b'!'); }
        requested.extend_from_slice(&format);
        if let Some(format_cell) = push_text(lua_state, &requested) {
            if let Ok(count) = call_lua(lua_state, stock_date, &[format_cell, cell_f64(value)]) {
                if count >= 1 {
                    if let Some(cell) = result_cell(lua_state, 0) {
                        if cell_tag(&cell) == TAG_STRING { return 1; }
                    }
                }
            }
        }
    }
    let parts = if utc { utc_parts(value) } else { local_parts(lua_state, value) };
    let offset = if utc { 0.0 } else { local_offset(lua_state, value).unwrap_or(0.0) };
    let zone = if utc { "UTC" } else { "" };
    let text = format_time(&format, &parts, zone, offset);
    match push_text(lua_state, &text) {
        Some(_) => 1,
        None => 0,
    }
}

fn os_clock(lua_state: usize) -> i32 {
    let mut seconds: Option<f64> = None;
    if let Some(stock_clock) = stock_function(lua_state, "clock") {
        if let Some(value) = call_number(lua_state, stock_clock, &[]) {
            if !value.is_nan() { seconds = Some(value); }
        }
    }
    if seconds.is_none() {
        seconds = Some(wall_millis_seconds());
    }
    let mut last = LAST_CLOCK.lock().unwrap_or_else(|poison| poison.into_inner());
    let mut value = seconds.unwrap_or(*last);
    if value < *last { value = *last; }
    *last = value;
    drop(last);
    push_number(lua_state, value)
}

fn os_difftime(lua_state: usize) -> i32 {
    let first = match number_argument(argument_cell(lua_state, 1), 1, "difftime") {
        Ok(value) => value,
        Err(message) => return fail(lua_state, &message),
    };
    let second = match argument_cell(lua_state, 2) {
        None => 0.0,
        Some(cell) if cell_tag(&cell) == TAG_NIL => 0.0,
        cell => match number_argument(cell, 2, "difftime") {
            Ok(value) => value,
            Err(message) => return fail(lua_state, &message),
        },
    };
    push_number(lua_state, first - second)
}

fn os_getenv(lua_state: usize) -> i32 {
    let Some(cell) = argument_cell(lua_state, 1) else {
        return fail(lua_state, "bad argument #1 to 'getenv' (string expected, got nil)");
    };
    if cell_tag(&cell) != TAG_STRING {
        return fail(lua_state, &format!(
            "bad argument #1 to 'getenv' (string expected, got {})", cell_type_name(&cell)));
    }
    let Some(name) = string_value(&cell) else { return push_nil(lua_state); };
    let Some(allowed) = allowed_environment_name(&name) else {
        return push_nil(lua_state);
    };
    let Some(provider) = executor_global_function(lua_state, "__synx_os_getenv_raw") else {
        return push_nil(lua_state);
    };
    let Some(name_cell) = push_text(lua_state, allowed.as_bytes()) else {
        return push_nil(lua_state);
    };
    match call_lua(lua_state, provider, &[name_cell]) {
        Ok(count) if count >= 1 => {
            if result_cell(lua_state, 0).is_some_and(|cell| cell_tag(&cell) == TAG_STRING) {
                1
            } else {
                push_nil(lua_state)
            }
        }
        _ => push_nil(lua_state),
    }
}

unsafe extern "sysv64" fn os_time_native(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    os_time(lua_state)
}
unsafe extern "sysv64" fn os_date_native(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    os_date(lua_state)
}
unsafe extern "sysv64" fn os_clock_native(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    os_clock(lua_state)
}
unsafe extern "sysv64" fn os_difftime_native(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    os_difftime(lua_state)
}
unsafe extern "sysv64" fn os_getenv_native(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    os_getenv(lua_state)
}

pub fn register() -> Result<(), String> {
    let snapshot = guest::exec::ready_snapshot()?;
    IMAGE_BASE.store(snapshot.image_base, Ordering::Release);
    STOCK_OS.store(0, Ordering::Release);
    *LAST_CLOCK.lock().unwrap_or_else(|poison| poison.into_inner()) = 0.0;
    let lua_state = snapshot.lua_state;
    let globals = read_ptr(lua_state + LS_GLOBALS).filter(|&p| is_table_object(p))
        .ok_or("executor globals are unavailable for os")?;
    EXECUTOR_GLOBALS.store(globals, Ordering::Release);
    let top_before = read_ptr(lua_state + LS_TOP).filter(|&p| plausible_ptr(p))
        .ok_or("os registration stack is unavailable")?;
    let mut page = guest::abi::ThunkPage::new().ok_or("os callback thunk page is unavailable")?;
    let error_target = crate::native::newcclosure::runtime_error_address();
    if error_target == 0 { return Err("os error target is unavailable".into()); }
    let mut thunk = |inner: usize| page.callback_with_error(inner, error_target, ERROR_SENTINEL)
        .map(|address| unsafe { std::mem::transmute::<usize, unsafe extern "sysv64" fn(usize) -> i32>(address) })
        .ok_or_else(|| "os callback thunk could not be emitted".to_string());
    let entries: [(&[u8], unsafe extern "sysv64" fn(usize) -> i32); 5] = [
        (b"time", thunk(os_time_native as *const () as usize)?),
        (b"date", thunk(os_date_native as *const () as usize)?),
        (b"clock", thunk(os_clock_native as *const () as usize)?),
        (b"difftime", thunk(os_difftime_native as *const () as usize)?),
        (b"getenv", thunk(os_getenv_native as *const () as usize)?),
    ];
    let executor_os = create_table(lua_state, 0, 5).ok_or("executor os table could not be created")?;
    let continuation = crate::native::newcclosure::yieldable_continuation();
    if continuation == 0 { return Err("yieldable continuation is unavailable for os".into()); }
    for (name, callback) in entries {
        let Some(top) = read_ptr(lua_state + LS_TOP) else { return Err("os stack top is unreadable".into()); };
        let Some(last) = read_ptr(lua_state + LS_STACK_LAST) else { return Err("os stack limit is unreadable".into()); };
        if top.checked_add(TVALUE_STRIDE).is_none_or(|next| next > last) {
            return Err("os registration stack is full".into());
        }
        guest::exec::with_guest_fs(|| unsafe {
            let push: unsafe extern "sysv64" fn(usize, unsafe extern "sysv64" fn(usize) -> i32,
                *const c_char, i32, usize) = std::mem::transmute(snapshot.image_base + PUSH_CCLOSURE_RVA);
            let mut terminated = name.to_vec();
            terminated.push(0);
            push(lua_state, callback, terminated.as_ptr().cast(), 0, continuation);
        });
        let Some(closure) = read_ptr(top).filter(|&p| plausible_ptr(p)) else {
            return Err("executor os closure could not be created".into());
        };
        let name_text = std::str::from_utf8(name).map_err(|_| "os name is not UTF-8")?;
        if !set_field_value(lua_state, executor_os, name_text, &function_cell(closure)) {
            return Err(format!("executor os field {name_text} could not be set"));
        }
        // Drop the closure and key cells so the table stays at the stack top.
        let _ = write_ptr(lua_state + LS_TOP, top);
    }
    if !set_field_value(lua_state, globals, "os", &table_cell(executor_os)) {
        return Err("executor os table could not be published".into());
    }
    let _ = write_ptr(lua_state + LS_TOP, top_before);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{
        civil_from_days, days_from_civil, epoch_from_parts, format_time, lua_mod,
        parse_number, parts_epoch, utc_parts,
    };

    fn close(left: f64, right: f64) {
        assert!((left - right).abs() < 1e-9, "{left} != {right}");
    }

    #[test]
    fn days_and_civil_dates_roundtrip_including_negative_years() {
        for days in [-1_000_000.0, -719_468.0, -1.0, 0.0, 1.0, 11_016.0, 2_932_896.0] {
            let (year, month, day) = civil_from_days(days);
            close(days_from_civil(year, month, day), days);
        }
        assert_eq!(days_from_civil(1970.0, 1.0, 1.0), 0.0);
        assert_eq!(days_from_civil(2000.0, 2.0, 29.0), 11016.0);
    }

    #[test]
    fn utc_parts_match_known_instants() {
        let epoch = utc_parts(0.0);
        assert_eq!((epoch.year, epoch.month, epoch.day), (1970.0, 1.0, 1.0));
        assert_eq!((epoch.hour, epoch.min, epoch.sec), (0.0, 0.0, 0.0));
        assert_eq!((epoch.wday, epoch.yday, epoch.isdst), (5.0, 1.0, false));

        let negative = utc_parts(-1.0);
        assert_eq!((negative.year, negative.month, negative.day), (1969.0, 12.0, 31.0));
        assert_eq!((negative.hour, negative.min, negative.sec), (23.0, 59.0, 59.0));
        assert_eq!((negative.wday, negative.yday), (4.0, 365.0));

        let leap = utc_parts(951_782_400.0);
        assert_eq!((leap.year, leap.month, leap.day), (2000.0, 2.0, 29.0));
        assert_eq!((leap.wday, leap.yday), (3.0, 60.0));

        let future = utc_parts(4_102_444_800.0);
        assert_eq!((future.year, future.month, future.day), (2100.0, 1.0, 1.0));
    }

    #[test]
    fn utc_parts_are_exact_for_fractional_seconds() {
        let parts = utc_parts(-0.5);
        assert_eq!((parts.year, parts.month, parts.day), (1970.0, 1.0, 1.0));
        assert_eq!(parts.sec, 0.0);
    }

    #[test]
    fn epoch_from_parts_matches_luau_utc_time() {
        assert_eq!(parts_epoch(2000.0, 1.0, 1.0, 12.0, 0.0, 0.0), 946_728_000.0);
        assert_eq!(parts_epoch(1970.0, 1.0, 1.0, 12.0, 0.0, 0.0), 43_200.0);
        assert_eq!(parts_epoch(1969.0, 12.0, 31.0, 23.0, 59.0, 59.0), -1.0);
        // Out-of-range fields normalize like mktime.
        assert_eq!(parts_epoch(1999.0, 13.0, 1.0, 12.0, 0.0, 0.0),
            parts_epoch(2000.0, 1.0, 1.0, 12.0, 0.0, 0.0));
        assert_eq!(parts_epoch(1970.0, 1.0, 32.0, 0.0, 0.0, 0.0),
            parts_epoch(1970.0, 2.0, 1.0, 0.0, 0.0, 0.0));
    }

    #[test]
    fn epoch_roundtrips_utc_parts_for_every_hour_ish_sample() {
        for sample in [0.0, 1.0, -1.0, 86_400.0, -86_400.0, 951_782_400.0, 1_700_000_000.0] {
            let parts = utc_parts(sample);
            assert_eq!(epoch_from_parts(&parts), sample, "{sample}");
        }
    }

    #[test]
    fn lua_modulo_follows_the_divisor_sign() {
        assert_eq!(lua_mod(7.0, 7.0), 0.0);
        assert_eq!(lua_mod(-1.0, 7.0), 6.0);
        assert_eq!(lua_mod(-8.0, 7.0), 6.0);
        assert_eq!(lua_mod(-1.0, 12.0), 11.0);
    }

    #[test]
    fn parse_number_accepts_the_vm_forms() {
        assert_eq!(parse_number(b"2000"), Some(2000.0));
        assert_eq!(parse_number(b" 12 "), Some(12.0));
        assert_eq!(parse_number(b"-1.5"), Some(-1.5));
        assert_eq!(parse_number(b"1e3"), Some(1000.0));
        assert_eq!(parse_number(b"0x10"), Some(16.0));
        assert_eq!(parse_number(b"-0X10"), Some(-16.0));
        assert_eq!(parse_number(b"abc"), None);
        assert_eq!(parse_number(b""), None);
        assert_eq!(parse_number(b"12abc"), None);
        assert_eq!(parse_number(b"0x"), None);
    }

    #[test]
    fn format_time_matches_strftime_specifiers() {
        let parts = utc_parts(0.0);
        let formatted = |format: &[u8]| String::from_utf8(format_time(format, &parts, "UTC", 0.0)).unwrap();
        assert_eq!(formatted(b"%Y-%m-%d"), "1970-01-01");
        assert_eq!(formatted(b"%a %A %b %B"), "Thu Thursday Jan January");
        assert_eq!(formatted(b"%j %p %y"), "001 AM 70");
        assert_eq!(formatted(b"%H:%M:%S"), "00:00:00");
        assert_eq!(formatted(b"%U %W %w"), "00 00 4");
        assert_eq!(formatted(b"%z %Z"), "+0000 UTC");
        assert_eq!(formatted(b"%%"), "%");
        assert_eq!(formatted(b"100%"), "100%");
        assert_eq!(formatted(b"%c"), "Thu Jan  1 00:00:00 1970");
        assert_eq!(formatted(b"%x %X"), "01/01/70 00:00:00");
        let noon = utc_parts(13.0 * 3600.0);
        assert_eq!(String::from_utf8(format_time(b"%I %p", &noon, "", 0.0)).unwrap(), "01 PM");
        assert_eq!(String::from_utf8(format_time(b"%I %p", &utc_parts(0.0), "", 0.0)).unwrap(), "12 AM");
    }

    #[test]
    fn zero_padded_years_keep_the_sign_outside_the_width() {
        let mut parts = utc_parts(0.0);
        parts.year = -1.0;
        assert_eq!(String::from_utf8(format_time(b"%Y", &parts, "", 0.0)).unwrap(), "-0001");
        parts.year = 70.0;
        assert_eq!(String::from_utf8(format_time(b"%Y", &parts, "", 0.0)).unwrap(), "0070");
    }

    #[test]
    fn time_format_validation_matches_the_lua_specifier_set() {
        for accepted in [&b"%Y-%m-%d"[..], &b"%H:%M:%S"[..], &b"plain"[..], &b"%%"[..], &b"trailing %"[..]] {
            assert!(super::validate_time_format(accepted).is_ok(), "{accepted:?}");
        }
        for rejected in [&b"%Q"[..], &b"%e"[..], &b"%!"[..], &b"%\xff"[..]] {
            assert_eq!(super::validate_time_format(rejected).unwrap_err(),
                "bad argument #1 to 'date' (invalid conversion specifier)", "{rejected:?}");
        }
    }
}
