                                                                                

use std::arch::asm;
use std::collections::HashMap;
use std::ffi::c_char;
use std::ptr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

use guest::layout::{LS_BASE, LS_TOP, TAG_BOOLEAN, TAG_FUNCTION, TAG_NIL, TAG_NUMBER, TAG_STRING,
    TAG_TABLE, TAG_THREAD, TSTRING_DATA, TSTRING_LEN, TVALUE_STRIDE};
use guest::memory::{plausible_ptr, read_ptr, read_raw, read_u32, write_ptr, write_raw};

use crate::native::{fs, support};

const PUSH_CCLOSURE_RVA: usize = 0x236_554f;
const SET_FIELD_RVA: usize = 0x236_4694;
const LUA_GLOBALSINDEX: i32 = -10002;
const MAX_TEXT_BYTES: usize = 1024 * 1024;
const MAX_CLIPBOARD_UNITS: usize = 8 * 1024 * 1024;
const CF_UNICODETEXT: u32 = 13;
const GMEM_MOVEABLE: u32 = 2;
const INPUT_MOUSE: u32 = 0;
const MOUSEEVENTF_MOVE: u32 = 0x0001;
const MOUSEEVENTF_LEFTDOWN: u32 = 0x0002;
const MOUSEEVENTF_LEFTUP: u32 = 0x0004;
const MOUSEEVENTF_RIGHTDOWN: u32 = 0x0008;
const MOUSEEVENTF_RIGHTUP: u32 = 0x0010;
const MOUSEEVENTF_WHEEL: u32 = 0x0800;
const MOUSEEVENTF_VIRTUALDESK: u32 = 0x4000;
const MOUSEEVENTF_ABSOLUTE: u32 = 0x8000;
const SM_XVIRTUALSCREEN: i32 = 76;
const SM_YVIRTUALSCREEN: i32 = 77;
const SM_CXVIRTUALSCREEN: i32 = 78;
const SM_CYVIRTUALSCREEN: i32 = 79;
const MAX_ACTIVE_DIALOGS: usize = 16;
/// Environment names executor scripts may read. The Lua wrapper filters too,
/// but this list is authoritative: a script that calls the raw native directly
/// still cannot reach tokens, keys or unrelated process state.
const EXPOSED_ENVIRONMENT: &[&str] = &[
    "USERNAME", "USERPROFILE", "HOMEDRIVE", "HOMEPATH", "TEMP", "TMP",
    "SystemRoot", "windir", "COMPUTERNAME", "NUMBER_OF_PROCESSORS",
    "PROCESSOR_ARCHITECTURE", "OS", "LANG", "TZ",
];

fn exposed_environment_name(name: &str) -> Option<&'static str> {
    // Windows environment lookup is case-insensitive, so the allowlist is too.
    EXPOSED_ENVIRONMENT.iter().copied().find(|allowed| allowed.eq_ignore_ascii_case(name))
}
static NEXT_DIALOG: AtomicU64 = AtomicU64::new(1);
type DialogResult = Option<Result<i32, String>>;
static DIALOGS: OnceLock<Mutex<HashMap<u64, DialogResult>>> = OnceLock::new();


#[repr(C)]
#[derive(Clone, Copy)]
struct MouseInput {
    dx: i32,
    dy: i32,
    mouse_data: u32,
    flags: u32,
    time: u32,
    extra_info: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Input {
    kind: u32,
    mouse: MouseInput,
}

#[link(name = "user32")]
unsafe extern "system" {
    fn FindWindowW(class_name: *const u16, window_name: *const u16) -> usize;
    fn GetForegroundWindow() -> usize;
    fn OpenClipboard(owner: usize) -> i32;
    fn CloseClipboard() -> i32;
    fn EmptyClipboard() -> i32;
    fn SetClipboardData(format: u32, memory: usize) -> usize;
    fn GetClipboardData(format: u32) -> usize;
    fn GetClipboardOwner() -> usize;
    fn GetWindowThreadProcessId(window: usize, process_id: *mut u32) -> u32;
    fn MessageBoxW(owner: usize, text: *const u16, title: *const u16, flags: u32) -> i32;
    fn SendInput(count: u32, input: *const Input, size: i32) -> u32;
    fn GetSystemMetrics(index: i32) -> i32;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GlobalAlloc(flags: u32, bytes: usize) -> usize;
    fn GlobalFree(memory: usize) -> usize;
    fn GlobalLock(memory: usize) -> *mut u16;
    fn GlobalUnlock(memory: usize) -> i32;
    fn GlobalSize(memory: usize) -> usize;
    fn GetCurrentProcessId() -> u32;
}

struct FsRestore(usize);
impl FsRestore {
    fn new() -> Self {
        let mut base;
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

struct ClipboardGuard;
impl ClipboardGuard {
    fn open() -> Result<Self, String> {
        let owner = game_window();
        if unsafe { OpenClipboard(owner) } == 0 {
            return Err(format!("OpenClipboard: {}", std::io::Error::last_os_error()));
        }
        Ok(Self)
    }
}
impl Drop for ClipboardGuard {
    fn drop(&mut self) { unsafe { CloseClipboard(); } }
}

fn wide(text: &str) -> Vec<u16> { text.encode_utf16().chain(Some(0)).collect() }
fn game_window() -> usize {
    let class = wide("ElixirGameWindow");
    let window = unsafe { FindWindowW(class.as_ptr(), ptr::null()) };
    if window != 0 { window } else { unsafe { GetForegroundWindow() } }
}
fn slot(lua_state: usize, arg: usize) -> Option<usize> {
    let base = read_ptr(lua_state + LS_BASE).filter(|&p| plausible_ptr(p))?;
    let top = read_ptr(lua_state + LS_TOP)?;
    let address = base.checked_add((arg - 1).checked_mul(TVALUE_STRIDE)?)?;
    (top >= address + TVALUE_STRIDE).then_some(address)
}
fn string_arg(lua_state: usize, arg: usize) -> Option<String> {
    let cell = slot(lua_state, arg)?;
    if read_u32(cell + 12)? != TAG_STRING { return None; }
    let string = read_ptr(cell).filter(|&p| plausible_ptr(p))?;
    let length = read_u32(string + TSTRING_LEN)? as usize;
    if length > MAX_TEXT_BYTES { return None; }
    let mut bytes = vec![0; length];
    if !read_raw(string + TSTRING_DATA, &mut bytes) { return None; }
    String::from_utf8(bytes).ok()
}
fn number_arg(lua_state: usize, arg: usize) -> Option<f64> {
    let cell = slot(lua_state, arg)?;
    if read_u32(cell + 12)? != TAG_NUMBER { return None; }
    let mut bytes = [0u8; 8];
    if !read_raw(cell, &mut bytes) { return None; }
    let number = f64::from_le_bytes(bytes);
    number.is_finite().then_some(number)
}
fn bool_arg(lua_state: usize, arg: usize) -> Option<bool> {
    let cell = slot(lua_state, arg)?;
    if read_u32(cell + 12)? != TAG_BOOLEAN { return None; }
    Some(read_ptr(cell).unwrap_or(0) != 0)
}
fn push_cell(lua_state: usize, value: u64, tag: u32) -> i32 {
    let Some(top) = read_ptr(lua_state + LS_TOP).filter(|&p| plausible_ptr(p)) else { return 0; };
    let mut cell = [0u8; TVALUE_STRIDE];
    cell[..8].copy_from_slice(&value.to_le_bytes());
    cell[12..16].copy_from_slice(&tag.to_le_bytes());
    if write_raw(top, &cell) && write_ptr(lua_state + LS_TOP, top + TVALUE_STRIDE) { 1 } else { 0 }
}
fn push_error(lua_state: usize, reason: &str) -> i32 {
    let first = push_cell(lua_state, 0, 0);
    if first == 0 { return 0; }
    if fs::push_bytes(lua_state, reason.as_bytes()) == 1 { 2 } else { 1 }
}
fn push_success(lua_state: usize) -> i32 { push_cell(lua_state, 1, TAG_BOOLEAN) }
fn result_bool(lua_state: usize, result: Result<(), String>) -> i32 {
    match result {
        Ok(()) => push_success(lua_state),
        Err(reason) => push_error(lua_state, &reason),
    }
}
fn os_error(operation: &str) -> String { format!("{operation}: {}", std::io::Error::last_os_error()) }
fn dialogs() -> &'static Mutex<HashMap<u64, Option<Result<i32, String>>>> {
    DIALOGS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn clipboard_set(text: &str) -> Result<(), String> {
    let encoded = wide(text);
    let bytes = encoded.len().checked_mul(2).ok_or("clipboard text too large")?;
    let memory = unsafe { GlobalAlloc(GMEM_MOVEABLE, bytes) };
    if memory == 0 { return Err(os_error("GlobalAlloc")); }
    let pointer = unsafe { GlobalLock(memory) };
    if pointer.is_null() {
        unsafe { GlobalFree(memory); }
        return Err(os_error("GlobalLock"));
    }
    unsafe {
        ptr::copy_nonoverlapping(encoded.as_ptr(), pointer, encoded.len());
        GlobalUnlock(memory);
    }
    let _guard = ClipboardGuard::open().inspect_err(|_| { unsafe { GlobalFree(memory); } })?;
    if unsafe { EmptyClipboard() } == 0 {
        unsafe { GlobalFree(memory); }
        return Err(os_error("EmptyClipboard"));
    }
    if unsafe { SetClipboardData(CF_UNICODETEXT, memory) } == 0 {
        unsafe { GlobalFree(memory); }
        return Err(os_error("SetClipboardData"));
    }
    Ok(())
}
fn clipboard_get() -> Result<String, String> {
    let _guard = ClipboardGuard::open()?;
    // Only expose text copied by Roblox or the executor, never another app's clipboard.
    let owner = unsafe { GetClipboardOwner() };
    if owner == 0 { return Ok(String::new()); }
    let mut owner_process = 0u32;
    unsafe { GetWindowThreadProcessId(owner, &mut owner_process); }
    if owner_process != unsafe { GetCurrentProcessId() } { return Ok(String::new()); }
    let memory = unsafe { GetClipboardData(CF_UNICODETEXT) };
    if memory == 0 { return Ok(String::new()); }
    let length = unsafe { GlobalSize(memory) } / 2;
    if length == 0 { return Ok(String::new()); }
    if length > MAX_CLIPBOARD_UNITS { return Err("clipboard text size is invalid".into()); }
    let pointer = unsafe { GlobalLock(memory) };
    if pointer.is_null() { return Err(os_error("GlobalLock")); }
    let units = unsafe { std::slice::from_raw_parts(pointer, length) };
    let end = units.iter().position(|&unit| unit == 0).unwrap_or(length);
    let text = String::from_utf16_lossy(&units[..end]);
    unsafe { GlobalUnlock(memory); }
    Ok(text)
}
fn mouse(flags: u32, dx: i32, dy: i32, mouse_data: u32) -> Input {
    Input { kind: INPUT_MOUSE, mouse: MouseInput { dx, dy, mouse_data, flags, time: 0, extra_info: 0 } }
}
fn send_mouse(events: &[Input]) -> Result<(), String> {
    let game = unsafe { FindWindowW(wide("ElixirGameWindow").as_ptr(), ptr::null()) };
    if game == 0 || unsafe { GetForegroundWindow() } != game {
        return Err("game window must be foreground for mouse input".into());
    }
    let sent = unsafe { SendInput(events.len() as u32, events.as_ptr(), std::mem::size_of::<Input>() as i32) };
    if sent == events.len() as u32 { Ok(()) } else { Err(os_error("SendInput")) }
}
fn coordinate(number: f64) -> Option<i32> {
    (number >= i32::MIN as f64 && number <= i32::MAX as f64).then_some(number.round() as i32)
}
fn normalized_axis(value: i32, origin: i32, extent: i32) -> Result<i32, String> {
    if extent <= 1 { return Err("virtual desktop size is invalid".into()); }
    let value = ((value as i64 - origin as i64) * 65535) / (extent as i64 - 1);
    Ok(value.clamp(0, 65535) as i32)
}
fn absolute_move(x: f64, y: f64) -> Result<Input, String> {
    let x = coordinate(x).ok_or("absolute x is invalid")?;
    let y = coordinate(y).ok_or("absolute y is invalid")?;
    let vx = unsafe { GetSystemMetrics(SM_XVIRTUALSCREEN) };
    let vy = unsafe { GetSystemMetrics(SM_YVIRTUALSCREEN) };
    let vw = unsafe { GetSystemMetrics(SM_CXVIRTUALSCREEN) };
    let vh = unsafe { GetSystemMetrics(SM_CYVIRTUALSCREEN) };
    Ok(mouse(MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
        normalized_axis(x, vx, vw)?, normalized_axis(y, vy, vh)?, 0))
}
fn optional_position(x: Option<f64>, y: Option<f64>) -> Result<Vec<Input>, String> {
    match (x, y) {
        (None, None) => Ok(Vec::new()),
        (Some(x), Some(y)) => Ok(vec![absolute_move(x, y)?]),
        _ => Err("mouse coordinates require both x and y".into()),
    }
}
fn mouse_action(kind: &str, x: Option<f64>, y: Option<f64>,
    forward: Option<bool>, internal: Option<bool>) -> Result<(), String> {
    if internal == Some(true) {
        return Err("internal mouse events are unavailable; use physical movement".into());
    }
    let events = match kind {
        "left_click" => vec![mouse(MOUSEEVENTF_LEFTDOWN, 0, 0, 0), mouse(MOUSEEVENTF_LEFTUP, 0, 0, 0)],
        "left_down" => { let mut events = optional_position(x, y)?; events.push(mouse(MOUSEEVENTF_LEFTDOWN, 0, 0, 0)); events },
        "left_up" => { let mut events = optional_position(x, y)?; events.push(mouse(MOUSEEVENTF_LEFTUP, 0, 0, 0)); events },
        "right_click" => vec![mouse(MOUSEEVENTF_RIGHTDOWN, 0, 0, 0), mouse(MOUSEEVENTF_RIGHTUP, 0, 0, 0)],
        "right_down" => { let mut events = optional_position(x, y)?; events.push(mouse(MOUSEEVENTF_RIGHTDOWN, 0, 0, 0)); events },
        "right_up" => { let mut events = optional_position(x, y)?; events.push(mouse(MOUSEEVENTF_RIGHTUP, 0, 0, 0)); events },
        "wheel" => {
            let mut events = optional_position(x, y)?;
            let forward = forward.ok_or("mousescroll expects a boolean direction")?;
            events.push(mouse(MOUSEEVENTF_WHEEL, 0, 0, (if forward { 120i32 } else { -120i32 }) as u32));
            events
        }
        "move_rel" => {
            let dx = coordinate(x.ok_or("mousemoverel expects x and y")?).ok_or("relative x is invalid")?;
            let dy = coordinate(y.ok_or("mousemoverel expects x and y")?).ok_or("relative y is invalid")?;
            vec![mouse(MOUSEEVENTF_MOVE, dx, dy, 0)]
        }
        "move_abs" => {
            vec![absolute_move(x.ok_or("mousemoveabs expects x and y")?,
                y.ok_or("mousemoveabs expects x and y")?)?]
        }
        _ => return Err("unknown mouse operation".into()),
    };
    send_mouse(&events)
}

unsafe extern "sysv64" fn clipboard_set_raw(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let result = string_arg(lua_state, 1).ok_or_else(|| "setclipboard expects a string".to_owned())
        .and_then(|text| clipboard_set(&text));
    result_bool(lua_state, result)
}
unsafe extern "sysv64" fn clipboard_get_raw(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    match clipboard_get() {
        Ok(text) => fs::push_bytes(lua_state, text.as_bytes()),
        Err(reason) => push_error(lua_state, &reason),
    }
}
unsafe extern "sysv64" fn message_box_start_raw(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let Some(text) = string_arg(lua_state, 1) else { return push_error(lua_state, "messagebox expects text"); };
    let title = string_arg(lua_state, 2).unwrap_or_else(|| "Synapse X".into());
    let flags = number_arg(lua_state, 3).unwrap_or(0.0);
    if flags < 0.0 || flags > u32::MAX as f64 { return push_error(lua_state, "messagebox flags are invalid"); }
    let id = NEXT_DIALOG.fetch_add(1, Ordering::Relaxed);
    {
        let Ok(mut pending) = dialogs().lock() else { return push_error(lua_state, "messagebox state is unavailable"); };
        if pending.len() >= MAX_ACTIVE_DIALOGS { return push_error(lua_state, "too many active message boxes"); }
        pending.insert(id, None);
    }
    let started = std::thread::Builder::new().name("synapse-messagebox".into()).spawn(move || {
        let code = unsafe { MessageBoxW(game_window(), wide(&text).as_ptr(), wide(&title).as_ptr(), flags as u32) };
        let result = if code == 0 { Err(os_error("MessageBoxW")) } else { Ok(code) };
        if let Ok(mut pending) = dialogs().lock() { pending.insert(id, Some(result)); }
    });
    if let Err(error) = started {
        if let Ok(mut pending) = dialogs().lock() { pending.remove(&id); }
        return push_error(lua_state, &format!("messagebox thread: {error}"));
    }
    push_cell(lua_state, (id as f64).to_bits(), TAG_NUMBER)
}
unsafe extern "sysv64" fn message_box_poll_raw(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let Some(id) = number_arg(lua_state, 1) else { return push_error(lua_state, "messagebox id is invalid"); };
    if id < 1.0 || id > u64::MAX as f64 || id.fract() != 0.0 {
        return push_error(lua_state, "messagebox id is invalid");
    }
    let Ok(mut pending) = dialogs().lock() else { return push_error(lua_state, "messagebox state is unavailable"); };
    match pending.get(&(id as u64)) {
        Some(None) => push_cell(lua_state, 0, 0),
        Some(Some(_)) => match pending.remove(&(id as u64)).unwrap().unwrap() {
            Ok(code) => push_cell(lua_state, (code as f64).to_bits(), TAG_NUMBER),
            Err(reason) => push_error(lua_state, &reason),
        },
        None => push_error(lua_state, "messagebox id is unknown"),
    }
}
unsafe extern "sysv64" fn mouse_input_raw(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let Some(kind) = string_arg(lua_state, 1) else { return push_error(lua_state, "mouse operation is missing"); };
    let result = if kind == "wheel" {
        mouse_action(&kind, number_arg(lua_state, 3), number_arg(lua_state, 4),
            bool_arg(lua_state, 2), None)
    } else {
        mouse_action(&kind, number_arg(lua_state, 2), number_arg(lua_state, 3),
            None, bool_arg(lua_state, 4))
    };
    result_bool(lua_state, result)
}
unsafe extern "sysv64" fn getpid_raw(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    push_cell(lua_state, (GetCurrentProcessId() as f64).to_bits(), TAG_NUMBER)
}
unsafe extern "sysv64" fn os_getenv_raw(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let Some(name) = string_arg(lua_state, 1) else {
        return push_error(lua_state, "getenv expects a variable name");
    };
    // Denied and unset names both return nil so scripts cannot probe for keys.
    let Some(canonical) = exposed_environment_name(&name) else {
        return push_cell(lua_state, 0, 0);
    };
    match std::env::var(canonical) {
        Ok(value) => if fs::push_bytes(lua_state, value.as_bytes()) == 1 { 1 } else { 0 },
        Err(_) => push_cell(lua_state, 0, 0),
    }
}

/// Field wiring installed by the codec alias bundle. Kept as data so the
/// offline stub and the native installer cannot drift apart.
const CRYPT_ALIASES: &[(&str, &str)] = &[
    ("lz4compress", "lz4compress"),
    ("lz4decompress", "lz4decompress"),
    ("zstdcompress", "zstdcompress"),
    ("zstddecompress", "zstddecompress"),
];
const CRYPT_BASE64_ALIASES: &[(&str, &str)] = &[
    ("encode", "base64encode"),
    ("decode", "base64decode"),
    ("lz4compress", "lz4compress"),
    ("lz4decompress", "lz4decompress"),
    ("zstdcompress", "zstdcompress"),
    ("zstddecompress", "zstddecompress"),
];
const BASE64_ALIASES: &[(&str, &str)] = &[("encode", "base64encode"), ("decode", "base64decode")];

fn table_or_create(lua_state: usize, name: &str) -> Option<usize> {
    if let Some(cell) = support::global_value(lua_state, name) {
        if support::cell_tag(&cell) == TAG_TABLE {
            return Some(support::cell_address(&cell));
        }
    }
    let table = support::create_table(lua_state, 0, 8)?;
    let cell = support::table_cell(table);
    let top = read_ptr(lua_state + LS_TOP)?;
    let _ = write_ptr(lua_state + LS_TOP, top - TVALUE_STRIDE);
    if !support::publish_value(lua_state, name, &cell) { return None; }
    Some(table)
}

fn assign_global_field(lua_state: usize, table: usize, target: &str, source: &str) -> bool {
    let value = support::global_value(lua_state, source).unwrap_or_else(support::nil_cell);
    support::set_field_value(lua_state, table, target, &value)
}

unsafe extern "sysv64" fn zstd_compress_native(lua_state: usize) -> i32 {
    let Some(data) = support::argument_cell(lua_state, 1)
        .filter(|cell| support::cell_tag(cell) == TAG_STRING) else {
        return support::fail(lua_state, "zstdcompress expects a string");
    };
    let level = support::argument_cell(lua_state, 2);
    if level.as_ref().is_some_and(|cell| support::cell_tag(cell) != TAG_NUMBER) {
        return support::fail(lua_state, "zstdcompress level must be a number");
    }
    let Some(raw) = support::global_function(lua_state, "__synx_zstd_compress_raw") else {
        return support::fail(lua_state, "native extension is unavailable: __synx_zstd_compress_raw");
    };
    let arguments = level.map_or_else(|| vec![data], |level| vec![data, level]);
    match support::call_lua(lua_state, raw, &arguments) {
        Ok(count) if count >= 1 && support::result_cell(lua_state, 0)
            .is_some_and(|cell| support::cell_tag(&cell) != TAG_NIL) => 1,
        Ok(count) => {
            let reason = if count >= 2 { support::result_cell(lua_state, 1)
                .and_then(|cell| support::string_value(&cell)) } else { None };
            support::fail(lua_state, reason.as_deref().unwrap_or("zstdcompress failed"))
        }
        Err(address) => support::finish(Err(address)),
    }
}

unsafe extern "sysv64" fn zstd_decompress_native(lua_state: usize) -> i32 {
    let Some(data) = support::argument_cell(lua_state, 1)
        .filter(|cell| support::cell_tag(cell) == TAG_STRING) else {
        return support::fail(lua_state, "zstddecompress expects a string");
    };
    let Some(raw) = support::global_function(lua_state, "__synx_zstd_decompress_raw") else {
        return support::fail(lua_state, "native extension is unavailable: __synx_zstd_decompress_raw");
    };
    match support::call_lua(lua_state, raw, &[data]) {
        Ok(count) if count >= 1 && support::result_cell(lua_state, 0)
            .is_some_and(|cell| support::cell_tag(&cell) != TAG_NIL) => 1,
        Ok(count) => {
            let reason = if count >= 2 { support::result_cell(lua_state, 1)
                .and_then(|cell| support::string_value(&cell)) } else { None };
            support::fail(lua_state, reason.as_deref().unwrap_or("zstddecompress failed"))
        }
        Err(address) => support::finish(Err(address)),
    }
}

unsafe extern "sysv64" fn install_codec_aliases_native(lua_state: usize) -> i32 {
    let Some(mut callbacks) = support::Callbacks::new() else { return 0; };
    if callbacks.publish(lua_state, "zstdcompress", zstd_compress_native).is_none()
        || callbacks.publish(lua_state, "zstddecompress", zstd_decompress_native).is_none() {
        return 0;
    }
    let Some(crypt) = table_or_create(lua_state, "crypt") else { return 0; };
    for (target, source) in CRYPT_ALIASES {
        if !assign_global_field(lua_state, crypt, target, source) { return 0; }
    }
    let base64_ordered = match support::lookup_string_field(crypt, "base64") {
        Some((value, tag)) if tag & support::TAG_MASK == TAG_TABLE => value,
        _ => {
            let Some(table) = support::create_table(lua_state, 0, 8) else { return 0; };
            if !support::set_field_value(lua_state, crypt, "base64", &support::table_cell(table)) {
                return 0;
            }
            let top = read_ptr(lua_state + LS_TOP).unwrap_or(0);
            let _ = write_ptr(lua_state + LS_TOP, top - TVALUE_STRIDE);
            table
        }
    };
    for (target, source) in CRYPT_BASE64_ALIASES {
        if !assign_global_field(lua_state, base64_ordered, target, source) { return 0; }
    }
    let Some(base64) = table_or_create(lua_state, "base64") else { return 0; };
    for (target, source) in BASE64_ALIASES {
        if !assign_global_field(lua_state, base64, target, source) { return 0; }
    }
    0
}

const MAX_BUNDLE_ITEMS: usize = 65536;

fn pop_cells(lua_state: usize, count: usize) -> bool {
    let Some(top) = read_ptr(lua_state + LS_TOP) else { return false; };
    let Some(reduced) = top.checked_sub(count.saturating_mul(TVALUE_STRIDE)) else { return false; };
    write_ptr(lua_state + LS_TOP, reduced)
}

fn raise(lua_state: usize, message: &str) -> usize {
    let _ = support::push_text(lua_state, message);
    0
}

unsafe extern "sysv64" fn getthreads_native(lua_state: usize) -> i32 {
    support::finish(getthreads_api(lua_state))
}
unsafe extern "sysv64" fn getscriptglobals_native(lua_state: usize) -> i32 {
    support::finish(getscriptglobals_api(lua_state))
}
unsafe extern "sysv64" fn getinstancesbyclass_native(lua_state: usize) -> i32 {
    support::finish(getinstancesbyclass_api(lua_state))
}
unsafe extern "sysv64" fn getinstancecache_native(lua_state: usize) -> i32 {
    support::finish(getinstancecache_api(lua_state))
}

fn push_or_nil(lua_state: usize, cell: Option<support::Cell>) -> usize {
    match cell {
        Some(cell) => if support::push_cell(lua_state, &cell) { 1 } else { 0 },
        None => support::push_nil(lua_state) as usize,
    }
}

fn typeof_text(lua_state: usize, value: &support::Cell) -> Result<Option<String>, usize> {
    let Some(function) = support::global_function(lua_state, "typeof") else { return Ok(None); };
    let count = support::call_lua(lua_state, function, &[*value])?;
    Ok((count >= 1).then(|| support::result_cell(lua_state, 0)
        .and_then(|cell| support::string_value(&cell))).flatten())
}

fn accept_thread(tag: u32, pointer: usize, current: Option<usize>,
    seen: &mut std::collections::HashSet<usize>) -> bool {
    if tag & support::TAG_MASK != TAG_THREAD { return false; }
    if current == Some(pointer) { return false; }
    seen.insert(pointer)
}

fn class_matches(name: Option<&str>, wanted: &str) -> bool {
    name == Some(wanted)
}

fn is_event_type(name: Option<&str>) -> bool {
    name == Some("RBXScriptSignal")
}

fn get_event_member(lua_state: usize) -> Result<usize, usize> {
    let instance = support::argument_cell(lua_state, 1).unwrap_or_else(support::nil_cell);
    if typeof_text(lua_state, &instance)?.as_deref() != Some("Instance") {
        return Err(raise(lua_state, "geteventmember expects an Instance"));
    }
    let Some(name) = support::argument_cell(lua_state, 2)
        .filter(|cell| support::cell_tag(cell) == TAG_STRING)
        .and_then(|cell| support::string_value(&cell)) else {
        return Err(raise(lua_state, "geteventmember expects a property string"));
    };
    let value = support::index_object(lua_state, &instance, &name)?;
    let is_signal = match value.as_ref() {
        Some(cell) => is_event_type(typeof_text(lua_state, cell)?.as_deref()),
        None => false,
    };
    if !is_signal { return Err(raise(lua_state, "member is not an event")); }
    Ok(push_or_nil(lua_state, value))
}

unsafe extern "sysv64" fn get_event_member_native(lua_state: usize) -> i32 {
    support::finish(get_event_member(lua_state))
}

unsafe extern "sysv64" fn get_executor_version_native(lua_state: usize) -> i32 {
    support::finish((|| -> Result<usize, usize> {
        let Some(identify) = support::global_function(lua_state, "identifyexecutor") else {
            return Ok(0);
        };
        let count = support::call_lua(lua_state, identify, &[])?;
        let version = if count >= 2 { support::result_cell(lua_state, 1) } else { None };
        match version {
            Some(version) => Ok(if support::push_cell(lua_state, &version) { 1 } else { 0 }),
            None => Ok(support::push_nil(lua_state) as usize),
        }
    })())
}

unsafe extern "sysv64" fn saveplace_native(lua_state: usize) -> i32 {
    support::finish((|| -> Result<usize, usize> {
        let Some(save) = support::global_function(lua_state, "saveinstance") else {
            return Ok(0);
        };
        let first = support::argument_cell(lua_state, 1).unwrap_or_else(support::nil_cell);
        let second = support::argument_cell(lua_state, 2).unwrap_or_else(support::nil_cell);
        let _ = support::call_lua(lua_state, save, &[first, second])?;
        Ok(support::push_nil(lua_state) as usize)
    })())
}

unsafe extern "sysv64" fn get_process_identifier_native(lua_state: usize) -> i32 {
    support::finish((|| -> Result<usize, usize> {
        let Some(getpid) = support::global_function(lua_state, "__synx_getpid_raw") else {
            return Ok(0);
        };
        support::call_lua(lua_state, getpid, &[])
    })())
}

fn getthreads_api(lua_state: usize) -> Result<usize, usize> {
    let current = match support::global_table(lua_state, "coroutine")
        .and_then(|table| support::table_field_function(table, "running")) {
        Some(running) => {
            let count = support::call_lua(lua_state, running, &[])?;
            if count >= 1 { support::result_cell(lua_state, 0) } else { None }
        }
        None => None,
    };
    let threads = match (support::global_function(lua_state, "pcall"),
        support::global_function(lua_state, "getallthreads")) {
        (Some(pcall), Some(all)) => {
            let count = support::call_lua(lua_state, pcall, &[support::function_cell(all)])?;
            if count >= 2 && support::result_boolean(lua_state, 0) {
                support::result_cell(lua_state, 1).filter(|cell| support::cell_tag(cell) == TAG_TABLE)
            } else { None }
        }
        _ => None,
    };
    let threads_keep = match threads.as_ref() {
        Some(cell) => support::Keep::store(lua_state, cell),
        None => None,
    };
    let Some(result) = support::create_table(lua_state, 0, 0) else { return Ok(0); };
    let mut seen = std::collections::HashSet::new();
    let mut written = 0usize;
    if let Some(cell) = threads_keep.as_ref().and_then(|keep| keep.get()) {
        for index in 1..=MAX_BUNDLE_ITEMS {
            let Some((value, tag)) = support::lookup_number_field(support::cell_address(&cell), index)
                else { break; };
            let current = current.as_ref().map(support::cell_address);
            if !accept_thread(tag, value, current, &mut seen) { continue; }
            written += 1;
            support::set_table_value(lua_state, &support::table_cell(result),
                &support::number_cell(written as f64), &support::cell_from(value, tag));
        }
    }
    Ok(1)
}

fn getscriptglobals_api(lua_state: usize) -> Result<usize, usize> {
    let value = support::argument_cell(lua_state, 1);
    match value {
        None => match support::global_function(lua_state, "getgenv") {
            Some(getgenv) => support::call_lua(lua_state, getgenv, &[]),
            None => Ok(0),
        },
        Some(cell) if support::cell_tag(&cell) == TAG_THREAD => {
            match support::global_function(lua_state, "gettenv") {
                Some(gettenv) => support::call_lua(lua_state, gettenv, &[cell]),
                None => Ok(0),
            }
        }
        Some(cell) if support::cell_tag(&cell) == TAG_FUNCTION => {
            let (Some(pcall), Some(getfenv)) = (support::global_function(lua_state, "pcall"),
                support::global_function(lua_state, "getfenv")) else { return Ok(0); };
            let count = support::call_lua(lua_state, pcall,
                &[support::function_cell(getfenv), cell])?;
            if count >= 1 && support::result_boolean(lua_state, 0) {
                return Ok(1);
            }
            Err(raise(lua_state, "getscriptglobals could not read the function environment"))
        }
        Some(cell) => {
            if typeof_text(lua_state, &cell)?.as_deref() != Some("Instance") {
                return Err(raise(lua_state,
                    "getscriptglobals expects script, thread, function, or nil"));
            }
            match support::global_function(lua_state, "getsenv") {
                Some(getsenv) => support::call_lua(lua_state, getsenv, &[cell]),
                None => Ok(0),
            }
        }
    }
}

fn getinstancesbyclass_api(lua_state: usize) -> Result<usize, usize> {
    let Some(class_name) = support::argument_cell(lua_state, 1)
        .filter(|cell| support::cell_tag(cell) == TAG_STRING)
        .and_then(|cell| support::string_value(&cell)) else {
        return Err(raise(lua_state, "getinstancesbyclass expects a class name"));
    };
    let Some(result) = support::create_table(lua_state, 0, 0) else { return Ok(0); };
    let Some(result_keep) = support::Keep::store(lua_state, &support::table_cell(result))
        else { return Ok(0); };
    let _ = pop_cells(lua_state, 1);
    let descendants = (|| -> Result<Option<support::Cell>, usize> {
        let Some(game) = support::global_value(lua_state, "game") else { return Ok(None); };
        let (Some(pcall), Some(method)) = (support::global_function(lua_state, "pcall"),
            support::index_object(lua_state, &game, "GetDescendants")?) else { return Ok(None); };
        if support::cell_tag(&method) != TAG_FUNCTION { return Ok(None); }
        let count = support::call_lua(lua_state, pcall, &[method, game])?;
        if count < 2 || !support::result_boolean(lua_state, 0) { return Ok(None); }
        Ok(support::result_cell(lua_state, 1).filter(|cell| support::cell_tag(cell) == TAG_TABLE))
    })()?;
    let descendants_keep = match descendants.as_ref() {
        Some(cell) => support::Keep::store(lua_state, cell),
        None => None,
    };
    let mut written = 0usize;
    if let Some(descendants) = descendants_keep.as_ref().and_then(|keep| keep.get()) {
        for index in 1..=MAX_BUNDLE_ITEMS {
            let Some((value, tag)) = support::lookup_number_field(
                support::cell_address(&descendants), index) else { break; };
            let instance = support::cell_from(value, tag);
            if typeof_text(lua_state, &instance)?.as_deref() != Some("Instance") { continue; }
            let name = match support::index_object(lua_state, &instance, "ClassName") {
                Ok(Some(cell)) => support::string_value(&cell),
                Ok(None) => None,
                Err(address) if address == usize::MAX => return Err(address),
                Err(_) => { let _ = write_ptr(lua_state + LS_TOP, base(lua_state).unwrap_or(0)); None }
            };
            if class_matches(name.as_deref(), &class_name) {
                written += 1;
                support::set_table_value(lua_state, &support::table_cell(result),
                    &support::number_cell(written as f64), &instance);
            }
        }
    }
    Ok(push_or_nil(lua_state, result_keep.get()))
}

fn getinstancecache_api(lua_state: usize) -> Result<usize, usize> {
    let Some(result) = support::create_table(lua_state, 0, 0) else { return Ok(0); };
    let Some(result_keep) = support::Keep::store(lua_state, &support::table_cell(result))
        else { return Ok(0); };
    let _ = pop_cells(lua_state, 1);
    let registry = (|| -> Result<Option<support::Cell>, usize> {
        let Some(getreg) = support::global_function(lua_state, "getreg") else { return Ok(None); };
        let count = support::call_lua(lua_state, getreg, &[])?;
        Ok((count >= 1).then(|| support::result_cell(lua_state, 0)
            .filter(|cell| support::cell_tag(cell) == TAG_TABLE)).flatten())
    })()?;
    let Some(registry) = registry else { return Ok(push_or_nil(lua_state, result_keep.get())) };
    let Some(_registry_keep) = support::Keep::store(lua_state, &registry) else { return Ok(0); };
    let key = (|| -> Result<Option<support::Cell>, usize> {
        let Some(registry_key) = support::global_function(lua_state,
            "__synapse_instance_cache_registry_key") else { return Ok(None); };
        let count = support::call_lua(lua_state, registry_key, &[])?;
        Ok((count >= 1).then(|| support::result_cell(lua_state, 0)
            .filter(|cell| support::cell_tag(cell) != TAG_NIL)).flatten())
    })()?;
    let Some(key) = key else { return Ok(push_or_nil(lua_state, result_keep.get())) };
    let Some(_key_keep) = support::Keep::store(lua_state, &key) else { return Ok(0); };
    let cache = support::lookup_object_field(support::cell_address(&registry),
        support::cell_address(&key), support::cell_tag(&key))
        .filter(|(_, tag)| tag & support::TAG_MASK == TAG_TABLE)
        .map(|(value, tag)| support::cell_from(value, tag));
    let Some(cache) = cache else { return Ok(push_or_nil(lua_state, result_keep.get())) };
    let Some(cache_keep) = support::Keep::store(lua_state, &cache) else { return Ok(0); };
    let Some(next) = support::global_function(lua_state, "next") else {
        return Ok(push_or_nil(lua_state, result_keep.get()));
    };
    let Some(type_of) = support::global_function(lua_state, "typeof") else {
        return Ok(push_or_nil(lua_state, result_keep.get()));
    };
    let cache = support::cell_address(&cache_keep.get().unwrap_or(cache));
    let mut key = support::nil_cell();
    for _ in 0..MAX_BUNDLE_ITEMS {
        let count = support::call_lua(lua_state, next, &[support::table_cell(cache), key])?;
        if count == 0 { break; }
        let Some(entry_key) = support::result_cell(lua_state, 0)
            .filter(|cell| support::cell_tag(cell) != TAG_NIL) else { break; };
        let value = support::result_cell(lua_state, 1).unwrap_or_else(support::nil_cell);
        let Some(key_keep) = support::Keep::store(lua_state, &entry_key) else { break; };
        let Some(value_keep) = support::Keep::store(lua_state, &value) else { break; };
        let count = support::call_lua(lua_state, type_of, &[value])?;
        let is_instance = count >= 1 && support::result_cell(lua_state, 0)
            .and_then(|cell| support::string_value(&cell)).as_deref() == Some("Instance");
        if is_instance {
            let entry_key = key_keep.get().unwrap_or_else(support::nil_cell);
            let value = value_keep.get().unwrap_or_else(support::nil_cell);
            support::set_table_value(lua_state, &support::table_cell(result), &entry_key, &value);
        }
        key = key_keep.get().unwrap_or_else(support::nil_cell);
    }
    Ok(push_or_nil(lua_state, result_keep.get()))
}

fn base(lua_state: usize) -> Option<usize> {
    read_ptr(lua_state + LS_BASE)
}

pub fn register() -> Result<(), String> {
    let snapshot = guest::exec::ready_snapshot()?;
    guest::exec::with_guest_fs(|| unsafe {
        let push: unsafe extern "sysv64" fn(usize, unsafe extern "sysv64" fn(usize) -> i32, *const c_char, i32, usize) =
            std::mem::transmute(snapshot.image_base + PUSH_CCLOSURE_RVA);
        let set: unsafe extern "sysv64" fn(usize, i32, *const c_char) =
            std::mem::transmute(snapshot.image_base + SET_FIELD_RVA);
        for (name, callback) in [
            (c"__synx_clipboard_set", clipboard_set_raw as unsafe extern "sysv64" fn(usize) -> i32),
            (c"__synx_clipboard_get", clipboard_get_raw),
            (c"__synx_message_box_start", message_box_start_raw),
            (c"__synx_message_box_poll", message_box_poll_raw),
            (c"__synx_mouse_input", mouse_input_raw),
            (c"__synx_getpid_raw", getpid_raw),
            (c"__synx_os_getenv_raw", os_getenv_raw),
        ] {
            push(snapshot.lua_state, callback, name.as_ptr(), 0, 0);
            set(snapshot.lua_state, LUA_GLOBALSINDEX, name.as_ptr());
        }
    });
    support::install(snapshot.image_base, snapshot.lua_state)?;
    let mut callbacks = support::Callbacks::new()
        .ok_or("misc callback thunk is unavailable")?;
    callbacks.publish(snapshot.lua_state, "__synx_install_codec_aliases_raw",
        install_codec_aliases_native)
        .ok_or("codec alias installer could not be installed")?;
    for (name, callback) in [
        ("geteventmember", get_event_member_native as unsafe extern "sysv64" fn(usize) -> i32),
        ("get_event_member", get_event_member_native),
        ("getexecutorversion", get_executor_version_native),
        ("get_process_identifier", get_process_identifier_native),
        ("saveplace", saveplace_native),
        ("getthreads", getthreads_native),
        ("getinstancesbyclass", getinstancesbyclass_native),
        ("getinstancecache", getinstancecache_native),
        ("getscriptglobals", getscriptglobals_native),
    ] {
        callbacks.publish(snapshot.lua_state, name, callback)
            .ok_or_else(|| format!("extension helper {name} could not be installed"))?;
    }
    Ok(())
}

/// Clipboard forwards and the fps estimate.
///
/// Startup stage `window_api`; the shared prelude state is in scope.
pub(crate) const PRELUDE_API_SOURCE: &str = r#"publish("setclipboard", function(text)
    return synx.native("setclipboard", text)
end)

publish("toclipboard", function(text)
    return setclipboard(text)
end)

publish("getclipboard", function()
    return synx.native("getclipboard")
end)

publish("getfps", function()
    if synx.has("getfps") then
        return synx.native("getfps")
    end
    return math.floor(1 / math.max(task.wait(), 1 / 240))
end)"#;

/// BindableEvent communication channels.
///
/// Startup stage `comm_channels`; the shared prelude state is in scope.
pub(crate) const PRELUDE_COMM_SOURCE: &str = r#"local comm_channel_folder_name = "__SynapseXCommChannels_2_0"
local function comm_channel_folder(create)
    local storage = game:GetService("ReplicatedStorage")
    local folder = storage:FindFirstChild(comm_channel_folder_name)
    if folder ~= nil then
        assert(folder:IsA("Folder"), "communication channel folder is invalid")
        return folder
    end
    if not create then return nil end
    folder = Instance.new("Folder")
    folder.Name = comm_channel_folder_name
    folder.Parent = storage
    return folder
end

publish("createcommchannel", function()
    local folder = comm_channel_folder(true)
    local id
    repeat
        id = math.random(1, 2147483647)
    until folder:FindFirstChild(tostring(id)) == nil
    local channel = Instance.new("BindableEvent")
    channel.Name = tostring(id)
    channel.Parent = folder
    return id, channel
end)

publish("getcommchannel", function(id)
    if type(id) ~= "number" or id % 1 ~= 0 or id < 1 then return nil end
    local folder = comm_channel_folder(false)
    if folder == nil then return nil end
    local channel = folder:FindFirstChild(tostring(id))
    return channel and channel:IsA("BindableEvent") and channel or nil
end)"#;

#[cfg(test)]
mod tests {
    use super::{accept_thread, class_matches, exposed_environment_name, BASE64_ALIASES,
        CRYPT_ALIASES, CRYPT_BASE64_ALIASES};
    use crate::native::support;
    use std::collections::HashSet;

    #[test]
    fn thread_filter_matches_the_lua_loop() {
        let mut seen = HashSet::new();
        assert!(accept_thread(9, 0x10, Some(0x20), &mut seen));
        assert!(!accept_thread(9, 0x10, Some(0x20), &mut seen));
        assert!(!accept_thread(9, 0x20, Some(0x20), &mut seen));
        assert!(!accept_thread(support::TAG_MASK & 6, 0x30, None, &mut seen));
        assert!(accept_thread(9, 0x30, None, &mut seen));
    }

    #[test]
    fn event_members_require_the_signal_type() {
        assert!(super::is_event_type(Some("RBXScriptSignal")));
        assert!(!super::is_event_type(Some("Instance")));
        assert!(!super::is_event_type(None));
    }

    #[test]
    fn class_names_compare_exactly() {
        assert!(class_matches(Some("Part"), "Part"));
        assert!(!class_matches(Some("Part"), "MeshPart"));
        assert!(!class_matches(None, "Part"));
    }

    #[test]
    fn codec_alias_tables_match_the_wrapper_contract() {
        assert_eq!(CRYPT_ALIASES, &[("lz4compress", "lz4compress"),
            ("lz4decompress", "lz4decompress"), ("zstdcompress", "zstdcompress"),
            ("zstddecompress", "zstddecompress")]);
        assert_eq!(CRYPT_BASE64_ALIASES.len(), 6);
        assert!(CRYPT_BASE64_ALIASES.contains(&("encode", "base64encode")));
        assert!(CRYPT_BASE64_ALIASES.contains(&("zstddecompress", "zstddecompress")));
        assert_eq!(BASE64_ALIASES, &[("encode", "base64encode"), ("decode", "base64decode")]);
    }

    #[test]
    fn environment_allowlist_is_case_insensitive_and_closed() {
        assert_eq!(exposed_environment_name("USERNAME"), Some("USERNAME"));
        assert_eq!(exposed_environment_name("username"), Some("USERNAME"));
        assert_eq!(exposed_environment_name("SystemRoot"), Some("SystemRoot"));
        assert_eq!(exposed_environment_name("SYSTEMROOT"), Some("SystemRoot"));
        for denied in ["PATH", "APPDATA", "SYNAPSE_TOKEN", "OPENAI_API_KEY",
            "AWS_SECRET_ACCESS_KEY", "", "USERNAME "] {
            assert_eq!(exposed_environment_name(denied), None, "{denied}");
        }
    }
}

            
           
                 
           
                                                    
                                                     
                                                                    
                                                                       
     
           
                                     
                                                                                                    
     
 

/// Former `-- @wrapper misc.WRAPPER` block, now owned by this module.
pub(crate) const WRAPPER_SOURCE: &str = r#"local clipboard_set = __synx_clipboard_set
local clipboard_get = __synx_clipboard_get
local message_box_start = __synx_message_box_start
local message_box_poll = __synx_message_box_poll
local mouse_input = __synx_mouse_input

local function checked(callback, ...)
    local result, reason = callback(...)
    assert(result ~= nil and result ~= false, reason or "Windows operation failed")
    return result
end
function setclipboard(text) checked(clipboard_set, text) end
function getclipboard() return checked(clipboard_get) end
function messagebox(text, title, flags)
    local id = checked(message_box_start, tostring(text), tostring(title or "Synapse X"), flags or 0)
    while true do
        local result, reason = message_box_poll(id)
        assert(reason == nil, reason)
        if result ~= nil then return result end
        task.wait()
    end
end
local virtual_input_manager_service
local user_input_service_instance
local keycode_by_name
local DIGIT_KEY_NAMES = {
    [0x30] = "Zero", [0x31] = "One", [0x32] = "Two", [0x33] = "Three", [0x34] = "Four",
    [0x35] = "Five", [0x36] = "Six", [0x37] = "Seven", [0x38] = "Eight", [0x39] = "Nine",
}
local NAMED_KEY_CODES = {
    [0x08] = "Backspace", [0x09] = "Tab", [0x0D] = "Return", [0x13] = "Pause",
    [0x14] = "CapsLock", [0x1B] = "Escape", [0x20] = "Space", [0x21] = "PageUp",
    [0x22] = "PageDown", [0x23] = "End", [0x24] = "Home", [0x25] = "Left",
    [0x26] = "Up", [0x27] = "Right", [0x28] = "Down", [0x2C] = "PrintScreen",
    [0x2D] = "Insert", [0x2E] = "Delete", [0x5B] = "LeftMeta", [0x5C] = "RightMeta",
    [0x90] = "NumLock", [0x91] = "ScrollLock", [0xA0] = "LeftShift", [0xA1] = "RightShift",
    [0xA2] = "LeftControl", [0xA3] = "RightControl", [0xA4] = "LeftAlt", [0xA5] = "RightAlt",
}
local function virtual_input_manager()
    if virtual_input_manager_service == nil then
        virtual_input_manager_service = game:GetService("VirtualInputManager")
    end
    return virtual_input_manager_service
end
local function user_input_service()
    if user_input_service_instance == nil then
        user_input_service_instance = game:GetService("UserInputService")
    end
    return user_input_service_instance
end
local function mouse_event_position(x, y)
    if type(x) == "number" and type(y) == "number" then return x, y end
    local position = user_input_service():GetMouseLocation()
    return position.X, position.Y
end
local function send_mouse_button(button, down, x, y)
    local px, py = mouse_event_position(x, y)
    virtual_input_manager():SendMouseButtonEvent(px, py, button, down, game, 1)
end
function mouse1click() send_mouse_button(0, true); send_mouse_button(0, false) end
function mouse1press(x, y) send_mouse_button(0, true, x, y) end
function mouse1release(x, y) send_mouse_button(0, false, x, y) end
function mouse2click() send_mouse_button(1, true); send_mouse_button(1, false) end
function mouse2press(x, y) send_mouse_button(1, true, x, y) end
function mouse2release(x, y) send_mouse_button(1, false, x, y) end
function mousemoveabs(x, y) virtual_input_manager():SendMouseMoveEvent(x, y, game) end
function mousemoverel(x, y)
    local position = user_input_service():GetMouseLocation()
    virtual_input_manager():SendMouseMoveEvent(position.X + x, position.Y + y, game)
end
function mousescroll(delta, x, y)
    local forward, notches
    if type(delta) == "boolean" then
        forward, notches = delta, 1
    else
        assert(type(delta) == "number" and delta == delta and delta ~= 0,
            "mousescroll expects a non-zero delta")
        forward = delta > 0
        notches = math.max(1, math.floor(math.abs(delta) / 120))
    end
    local px, py = mouse_event_position(x, y)
    local manager = virtual_input_manager()
    for _ = 1, notches do
        manager:SendMouseWheelEvent(px, py, forward, game)
    end
end
local function windows_keycode(code)
    assert(type(code) == "number" and code >= 0 and code <= 0xFF and code % 1 == 0,
        "key code must be a Windows virtual-key code")
    if keycode_by_name == nil then
        keycode_by_name = {}
        for _, item in ipairs(Enum.KeyCode:GetEnumItems()) do
            keycode_by_name[item.Name] = item
        end
    end
    local name
    if code >= 0x41 and code <= 0x5A then
        name = string.char(code)
    elseif code >= 0x30 and code <= 0x39 then
        name = DIGIT_KEY_NAMES[code]
    elseif code >= 0x70 and code <= 0x87 then
        name = "F" .. tostring(code - 0x70 + 1)
    else
        name = NAMED_KEY_CODES[code]
    end
    local item = name and keycode_by_name[name]
    assert(item ~= nil, "unsupported Windows key code: " .. tostring(code))
    return item
end
function keypress(code)
    virtual_input_manager():SendKeyEvent(true, windows_keycode(code), false, game)
end
function keyrelease(code)
    virtual_input_manager():SendKeyEvent(false, windows_keycode(code), false, game)
end
function keyclick(code)
    local key = windows_keycode(code)
    local manager = virtual_input_manager()
    manager:SendKeyEvent(true, key, false, game)
    manager:SendKeyEvent(false, key, false, game)
end
key_press, key_release, key_click = keypress, keyrelease, keyclick
keytap, key_tap = keyclick, keyclick"#;

#[cfg(test)]
mod wrapper_tests {
    use super::WRAPPER_SOURCE;

    #[test]
    fn wrapper_source_keeps_the_input_aliases() {
        for needle in [
            "key_press, key_release, key_click = keypress, keyrelease, keyclick",
            "keytap, key_tap = keyclick, keyclick",
            "mousescroll expects a non-zero delta",
            "key code must be a Windows virtual-key code",
        ] {
            assert!(WRAPPER_SOURCE.contains(needle), "misc wrapper lost {needle:?}");
        }
        crate::scripts::luau::compile(WRAPPER_SOURCE).expect("misc wrapper source compiles");
    }
}