                                                                        
                                                                      

use std::arch::asm;
use std::collections::VecDeque;
use std::ffi::c_char;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};

use guest::layout::{LS_BASE, LS_GLOBALS, LS_STACK_LAST, LS_TOP, TAG_FUNCTION,
    TAG_NIL, TAG_NUMBER, TAG_STRING, TAG_TABLE, TSTRING_DATA, TSTRING_LEN, TVALUE_STRIDE};
use guest::memory::{plausible_ptr, read_ptr, read_raw, read_u8, read_u32, write_ptr, write_raw};

use crate::native::fs;

const PUSH_CCLOSURE_RVA: usize = 0x236_554f;
const SET_FIELD_RVA: usize = 0x236_4694;
const SET_TABLE_RVA: usize = 0x236_4756;
const CREATE_TABLE_RVA: usize = 0x236_5184;
const LUA_GLOBALSINDEX: i32 = -10002;
const MAX_TEXT_BYTES: usize = 1024 * 1024;
const MAX_INPUT_UNITS: usize = 4096;
const GENERIC_READ: u32 = 0x8000_0000;
const GENERIC_WRITE: u32 = 0x4000_0000;
const FILE_SHARE_READ: u32 = 1;
const FILE_SHARE_WRITE: u32 = 2;
const OPEN_EXISTING: u32 = 3;
const ENABLE_PROCESSED_INPUT: u32 = 1;
const ENABLE_LINE_INPUT: u32 = 2;
const ENABLE_ECHO_INPUT: u32 = 4;
const KEY_EVENT: u16 = 1;


#[repr(C)]
#[derive(Clone, Copy)]
struct Coord { x: i16, y: i16 }

#[repr(C)]
struct SmallRect { left: i16, top: i16, right: i16, bottom: i16 }

#[repr(C)]
struct ScreenBufferInfo {
    size: Coord,
    cursor: Coord,
    attributes: u16,
    window: SmallRect,
    maximum: Coord,
}

#[repr(C)]
struct InputRecord { event_type: u16, padding: u16, event: [u8; 16] }

#[link(name = "user32")]
unsafe extern "system" {
    fn ShowWindow(window: isize, command: i32) -> i32;
    fn IsWindowVisible(window: isize) -> i32;
    fn SetWindowPos(window: isize, insert_after: isize, x: i32, y: i32,
        width: i32, height: i32, flags: u32) -> i32;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn AllocConsole() -> i32;
    fn FreeConsole() -> i32;
    fn GetConsoleWindow() -> usize;
    fn CreateFileW(name: *const u16, access: u32, share: u32, security: usize,
        creation: u32, flags: u32, template: usize) -> usize;
    fn CloseHandle(handle: usize) -> i32;
    fn GetConsoleMode(handle: usize, mode: *mut u32) -> i32;
    fn SetConsoleMode(handle: usize, mode: u32) -> i32;
    fn WriteConsoleW(handle: usize, text: *const u16, len: u32, written: *mut u32,
        reserved: usize) -> i32;
    fn SetConsoleTitleW(title: *const u16) -> i32;
    fn GetConsoleScreenBufferInfo(handle: usize, info: *mut ScreenBufferInfo) -> i32;
    fn FillConsoleOutputCharacterW(handle: usize, character: u16, length: u32,
        origin: Coord, written: *mut u32) -> i32;
    fn FillConsoleOutputAttribute(handle: usize, attribute: u16, length: u32,
        origin: Coord, written: *mut u32) -> i32;
    fn SetConsoleCursorPosition(handle: usize, position: Coord) -> i32;
    fn GetNumberOfConsoleInputEvents(handle: usize, count: *mut u32) -> i32;
    fn ReadConsoleInputW(handle: usize, buffer: *mut InputRecord, length: u32,
        read: *mut u32) -> i32;
}

struct Console {
    owned: bool,
    input: usize,
    output: usize,
    input_mode: u32,
    line: Vec<u16>,
    completed: VecDeque<String>,
}

static CONSOLE: OnceLock<Mutex<Option<Console>>> = OnceLock::new();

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

fn wide(value: &str) -> Vec<u16> { value.encode_utf16().chain(Some(0)).collect() }
fn os_error(operation: &str) -> String { format!("{operation}: {}", std::io::Error::last_os_error()) }
fn valid_handle(handle: usize) -> bool { handle != 0 && handle != usize::MAX }
fn state() -> &'static Mutex<Option<Console>> { CONSOLE.get_or_init(|| Mutex::new(None)) }

fn create_console() -> Result<(), String> {
    let mut slot = state().lock().map_err(|_| "console lock poisoned")?;
    if slot.is_some() { return Ok(()); }
    let owned = unsafe { GetConsoleWindow() } == 0;
    if owned && unsafe { AllocConsole() } == 0 { return Err(os_error("AllocConsole")); }
    let input = unsafe { CreateFileW(wide("CONIN$").as_ptr(), GENERIC_READ | GENERIC_WRITE,
        FILE_SHARE_READ | FILE_SHARE_WRITE, 0, OPEN_EXISTING, 0, 0) };
    let output = unsafe { CreateFileW(wide("CONOUT$").as_ptr(), GENERIC_READ | GENERIC_WRITE,
        FILE_SHARE_READ | FILE_SHARE_WRITE, 0, OPEN_EXISTING, 0, 0) };
    if !valid_handle(input) || !valid_handle(output) {
        if valid_handle(input) { unsafe { CloseHandle(input); } }
        if valid_handle(output) { unsafe { CloseHandle(output); } }
        if owned { unsafe { FreeConsole(); } }
        return Err(os_error("opening console handles"));
    }
    let mut input_mode = 0;
    if unsafe { GetConsoleMode(input, &mut input_mode) } == 0 {
        unsafe { CloseHandle(input); CloseHandle(output); }
        if owned { unsafe { FreeConsole(); } }
        return Err(os_error("GetConsoleMode"));
    }
    let raw_mode = input_mode & !(ENABLE_PROCESSED_INPUT | ENABLE_LINE_INPUT | ENABLE_ECHO_INPUT);
    if unsafe { SetConsoleMode(input, raw_mode) } == 0 {
        unsafe { CloseHandle(input); CloseHandle(output); }
        if owned { unsafe { FreeConsole(); } }
        return Err(os_error("SetConsoleMode"));
    }
    *slot = Some(Console { owned, input, output, input_mode, line: Vec::new(), completed: VecDeque::new() });
    Ok(())
}

fn destroy_console() -> Result<(), String> {
    let mut slot = state().lock().map_err(|_| "console lock poisoned")?;
    if let Some(console) = slot.take() {
        unsafe {
            if !console.owned { SetConsoleMode(console.input, console.input_mode); }
            CloseHandle(console.input);
            CloseHandle(console.output);
            if console.owned { FreeConsole(); }
        }
    }
    Ok(())
}

fn write_text_to(handle: usize, value: &str) -> Result<(), String> {
    let units: Vec<u16> = value.encode_utf16().collect();
    for chunk in units.chunks(16384) {
        let mut written = 0;
        if unsafe { WriteConsoleW(handle, chunk.as_ptr(), chunk.len() as u32, &mut written, 0) } == 0
            || written as usize != chunk.len() { return Err(os_error("WriteConsoleW")); }
    }
    Ok(())
}

fn print_text(value: &str) -> Result<(), String> {
    create_console()?;
    let slot = state().lock().map_err(|_| "console lock poisoned")?;
    let console = slot.as_ref().ok_or("console unavailable")?;
    write_text_to(console.output, value)
}

fn title(value: &str) -> Result<(), String> {
    create_console()?;
    if value.encode_utf16().count() > 32767 || value.contains('\0') { return Err("invalid console title".into()); }
    if unsafe { SetConsoleTitleW(wide(value).as_ptr()) } == 0 { Err(os_error("SetConsoleTitleW")) }
    else { Ok(()) }
}

fn clear_console() -> Result<(), String> {
    create_console()?;
    let slot = state().lock().map_err(|_| "console lock poisoned")?;
    let console = slot.as_ref().ok_or("console unavailable")?;
    let mut info = ScreenBufferInfo {
        size: Coord { x: 0, y: 0 }, cursor: Coord { x: 0, y: 0 }, attributes: 0,
        window: SmallRect { left: 0, top: 0, right: 0, bottom: 0 },
        maximum: Coord { x: 0, y: 0 },
    };
    if unsafe { GetConsoleScreenBufferInfo(console.output, &mut info) } == 0 {
        return Err(os_error("GetConsoleScreenBufferInfo"));
    }
    let cells = (info.size.x as u32).saturating_mul(info.size.y as u32);
    let origin = Coord { x: 0, y: 0 };
    let mut written = 0;
    if unsafe { FillConsoleOutputCharacterW(console.output, b' ' as u16, cells, origin, &mut written) } == 0
        || unsafe { FillConsoleOutputAttribute(console.output, info.attributes, cells, origin, &mut written) } == 0
        || unsafe { SetConsoleCursorPosition(console.output, origin) } == 0 {
        return Err(os_error("clearing console"));
    }
    Ok(())
}

fn poll_line() -> Result<Option<String>, String> {
    create_console()?;
    let mut slot = state().lock().map_err(|_| "console lock poisoned")?;
    let console = slot.as_mut().ok_or("console unavailable")?;
    if let Some(line) = console.completed.pop_front() { return Ok(Some(line)); }
    for _ in 0..128 {
        let mut count = 0;
        if unsafe { GetNumberOfConsoleInputEvents(console.input, &mut count) } == 0 {
            return Err(os_error("GetNumberOfConsoleInputEvents"));
        }
        if count == 0 { break; }
        let mut record = InputRecord { event_type: 0, padding: 0, event: [0; 16] };
        let mut read = 0;
        if unsafe { ReadConsoleInputW(console.input, &mut record, 1, &mut read) } == 0 {
            return Err(os_error("ReadConsoleInputW"));
        }
        if read == 0 || record.event_type != KEY_EVENT { continue; }
        let key_down = u32::from_ne_bytes(record.event[0..4].try_into().unwrap()) != 0;
        if !key_down { continue; }
        let repeat = u16::from_ne_bytes(record.event[4..6].try_into().unwrap()).min(16);
        let character = u16::from_ne_bytes(record.event[10..12].try_into().unwrap());
        for _ in 0..repeat {
            match character {
                13 => {
                    let line = String::from_utf16_lossy(&console.line);
                    console.line.clear();
                    write_text_to(console.output, "\r\n")?;
                    console.completed.push_back(line);
                }
                8 => {
                    if console.line.pop().is_some() { write_text_to(console.output, "\u{8} \u{8}")?; }
                }
                32..=0xffff if console.line.len() < MAX_INPUT_UNITS => {
                    console.line.push(character);
                    write_text_to(console.output, &String::from_utf16_lossy(&[character]))?;
                }
                _ => {}
            }
        }
    }
    Ok(console.completed.pop_front())
}

fn string_arg(lua_state: usize) -> Option<String> {
    let base = read_ptr(lua_state + LS_BASE).filter(|&p| plausible_ptr(p))?;
    let top = read_ptr(lua_state + LS_TOP)?;
    if top < base + TVALUE_STRIDE || read_u32(base + 12)? != TAG_STRING { return None; }
    let string = read_ptr(base).filter(|&p| plausible_ptr(p))?;
    let size = read_u32(string + TSTRING_LEN)? as usize;
    if size > MAX_TEXT_BYTES { return None; }
    let mut bytes = vec![0; size];
    if !read_raw(string + TSTRING_DATA, &mut bytes) { return None; }
    String::from_utf8(bytes).ok()
}

fn push_nil(lua_state: usize) -> bool {
    let Some(top) = read_ptr(lua_state + LS_TOP) else { return false; };
    write_raw(top, &[0; TVALUE_STRIDE]) && write_ptr(lua_state + LS_TOP, top + TVALUE_STRIDE)
}
fn push_bool(lua_state: usize) -> i32 {
    let Some(top) = read_ptr(lua_state + LS_TOP) else { return 0; };
    let mut cell = [0u8; TVALUE_STRIDE];
    cell[..8].copy_from_slice(&1u64.to_le_bytes());
    cell[12..16].copy_from_slice(&1u32.to_le_bytes());
    if write_raw(top, &cell) && write_ptr(lua_state + LS_TOP, top + TVALUE_STRIDE) { 1 } else { 0 }
}
fn reply(lua_state: usize, value: Result<Option<String>, String>) -> i32 {
    match value {
        Ok(Some(text)) => fs::push_bytes(lua_state, text.as_bytes()),
        Ok(None) => if push_nil(lua_state) { 1 } else { 0 },
        Err(error) => {
            if !push_nil(lua_state) { return 0; }
            if fs::push_bytes(lua_state, error.as_bytes()) == 1 { 2 } else { 1 }
        }
    }
}
fn reply_unit(lua_state: usize, value: Result<(), String>) -> i32 {
    match value {
        Ok(()) => push_bool(lua_state),
        Err(error) => reply(lua_state, Err(error)),
    }
}

const TAG_BOOLEAN: u32 = 1;
const SW_SHOW: i32 = 5;
const SW_HIDE: i32 = 0;
const SWP_NOSIZE: u32 = 0x0001;
const SWP_NOMOVE: u32 = 0x0002;
const HWND_TOPMOST: isize = -1;
const HWND_NOTOPMOST: isize = -2;

fn show_console() -> Result<(), String> {
    create_console()?;
    let window = unsafe { GetConsoleWindow() } as isize;
    if window != 0 { unsafe { ShowWindow(window, SW_SHOW); } }
    Ok(())
}
fn hide_console() -> Result<(), String> {
    let window = unsafe { GetConsoleWindow() } as isize;
    if window != 0 { unsafe { ShowWindow(window, SW_HIDE); } }
    Ok(())
}
fn toggle_console() -> Result<(), String> {
    let window = unsafe { GetConsoleWindow() } as isize;
    if window != 0 {
        let visible = unsafe { IsWindowVisible(window) } != 0;
        unsafe { ShowWindow(window, if visible { SW_HIDE } else { SW_SHOW }); }
    }
    Ok(())
}
fn top_console(lua_state: usize) -> Result<(), String> {
    let mut topmost = true;
    if let Some(base) = read_ptr(lua_state + LS_BASE).filter(|&p| plausible_ptr(p)) {
        if let Some(top) = read_ptr(lua_state + LS_TOP) {
            if top >= base + TVALUE_STRIDE && read_u32(base + 12) == Some(TAG_BOOLEAN) {
                topmost = read_u8(base).unwrap_or(1) != 0;
            }
        }
    }
    let window = unsafe { GetConsoleWindow() } as isize;
    if window != 0 {
        unsafe {
            SetWindowPos(window, if topmost { HWND_TOPMOST } else { HWND_NOTOPMOST },
                0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE);
        }
    }
    Ok(())
}

unsafe extern "sysv64" fn lua_show(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    reply_unit(lua_state, show_console())
}
unsafe extern "sysv64" fn lua_hide(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    reply_unit(lua_state, hide_console())
}
unsafe extern "sysv64" fn lua_toggle(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    reply_unit(lua_state, toggle_console())
}
unsafe extern "sysv64" fn lua_top(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    reply_unit(lua_state, top_console(lua_state))
}

unsafe extern "sysv64" fn lua_create(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    reply_unit(lua_state, create_console())
}
unsafe extern "sysv64" fn lua_destroy(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    reply_unit(lua_state, destroy_console())
}
unsafe extern "sysv64" fn lua_clear(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    reply_unit(lua_state, clear_console())
}
unsafe extern "sysv64" fn lua_print(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    reply_unit(lua_state, string_arg(lua_state).ok_or("rconsoleprint expects UTF-8 text".into()).and_then(|text| print_text(&text)))
}
unsafe extern "sysv64" fn lua_title(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    reply_unit(lua_state, string_arg(lua_state).ok_or("rconsolesettitle expects UTF-8 text".into()).and_then(|text| title(&text)))
}
unsafe extern "sysv64" fn lua_poll(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    reply(lua_state, poll_line())
}

fn console_output_arg(lua_state: usize, index: usize) -> Option<String> {
    let base = read_ptr(lua_state + LS_BASE).filter(|&p| plausible_ptr(p))?;
    let top = read_ptr(lua_state + LS_TOP)?;
    let cell = base.checked_add(index.checked_mul(TVALUE_STRIDE)?)?;
    if top < cell.checked_add(TVALUE_STRIDE)? || read_u32(cell + 12)? != TAG_STRING {
        return None;
    }
    let string = read_ptr(cell).filter(|&p| plausible_ptr(p))?;
    let size = read_u32(string + TSTRING_LEN)? as usize;
    if size > MAX_TEXT_BYTES { return None; }
    let mut bytes = vec![0; size];
    if size != 0 && !read_raw(string + TSTRING_DATA, &mut bytes) { return None; }
    String::from_utf8(bytes).ok()
}

unsafe extern "sysv64" fn lua_output(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let base = read_ptr(lua_state + LS_BASE).filter(|&p| plausible_ptr(p));
    let top = read_ptr(lua_state + LS_TOP);
    let level = match (base, top) {
        (Some(base), Some(top)) if top >= base.saturating_add(2 * TVALUE_STRIDE)
            && read_u32(base + 12) == Some(TAG_NUMBER) =>
            read_ptr(base).map(|bits| f64::from_bits(bits as u64)).and_then(|value| {
                if value == 0.0 { Some(crate::communication::console_log::OutputLevel::Info) }
                else if value == 1.0 { Some(crate::communication::console_log::OutputLevel::Warning) }
                else if value == 2.0 { Some(crate::communication::console_log::OutputLevel::Error) }
                else { None }
            }),
        _ => None,
    };
    if let (Some(level), Some(text)) = (level, console_output_arg(lua_state, 1)) {
        crate::communication::console_log::record(level, &text);
    }
    0
}

// ---------------------------------------------------------------------------
// Public console functions and the error-reporting bridge.
//
// The Lua wrapper that used to define these is gone; names, messages, return
// shapes and the executor-thread origin filter are unchanged. The console
// originals are still routed through `__synx_console_originals` because the
// environment finalize step installs the print/warn hook and swaps in the
// private original clones afterwards.
// ---------------------------------------------------------------------------

const ERROR_SENTINEL: i32 = -2;
const SCRATCH_STRIDE: u64 = 1024;
const MAX_ARGUMENTS: usize = 1024;
const TABLE_LSIZENODE_OFFSET: usize = 4;
const TABLE_ARRAY_COUNT_OFFSET: usize = 0x08;
const TABLE_NODE_OFFSET: usize = 0x10;
const TABLE_ARRAY_POINTER_OFFSET: usize = 0x18;
const TABLE_METATABLE_OFFSET: usize = 0x28;
const TABLE_NODE_STRIDE: usize = 0x20;
const NODE_VALUE_TAG_OFFSET: usize = 0x0c;
const NODE_KEY_PTR_OFFSET: usize = 0x10;
const NODE_KEY_TAG_OFFSET: usize = 0x1c;
const MAX_NODE_SCAN: usize = 1 << 18;
const MAX_FIELD_KEY_LEN: usize = 64;
const TAG_MASK: u32 = 0x0f;

static IMAGE_BASE: AtomicUsize = AtomicUsize::new(0);
static EXECUTOR_GLOBALS: AtomicUsize = AtomicUsize::new(0);
static CONSOLE_OUTPUT: AtomicUsize = AtomicUsize::new(0);
static CHECK_CALLER: AtomicUsize = AtomicUsize::new(0);
static CONSOLE_ENABLED: AtomicUsize = AtomicUsize::new(0);
static KEEPALIVE: AtomicUsize = AtomicUsize::new(0);
static NEXT_SCRATCH: AtomicU64 = AtomicU64::new(1);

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

fn function_cell(value: usize) -> [u8; TVALUE_STRIDE] { cell_from(value, TAG_FUNCTION) }
fn table_cell(value: usize) -> [u8; TVALUE_STRIDE] { cell_from(value, TAG_TABLE) }
fn nil_cell() -> [u8; TVALUE_STRIDE] { cell_from(0, TAG_NIL) }

fn read_cell(address: usize) -> Option<[u8; TVALUE_STRIDE]> {
    let mut cell = [0u8; TVALUE_STRIDE];
    read_raw(address, &mut cell).then_some(cell)
}

fn push_boolean(lua_state: usize, value: bool) -> i32 {
    if append_cell(lua_state, &cell_from(u64::from(value) as usize, TAG_BOOLEAN)) { 1 } else { 0 }
}

fn string_bytes(cell: &[u8; TVALUE_STRIDE]) -> Option<Vec<u8>> {
    if cell_tag(cell) != TAG_STRING { return None; }
    let string = cell_address(cell);
    if !plausible_ptr(string) { return None; }
    let length = read_u32(string + TSTRING_LEN)? as usize;
    if length > MAX_TEXT_BYTES { return None; }
    let mut bytes = vec![0u8; length];
    if length > 0 && !read_raw(string + TSTRING_DATA, &mut bytes) { return None; }
    Some(bytes)
}

fn lua_truthy(cell: &[u8; TVALUE_STRIDE]) -> bool {
    match cell_tag(cell) {
        TAG_NIL => false,
        TAG_BOOLEAN => cell[0] != 0,
        _ => true,
    }
}

/// Strict `value == true`, as the origin filter uses it.
fn lua_is_true(cell: &[u8; TVALUE_STRIDE]) -> bool {
    cell_tag(cell) == TAG_BOOLEAN && cell[0] != 0
}

fn lua_is_false(cell: &[u8; TVALUE_STRIDE]) -> bool {
    cell_tag(cell) == TAG_BOOLEAN && cell[0] == 0
}

fn is_table_object(pointer: usize) -> bool {
    plausible_ptr(pointer) && read_u8(pointer + 1) == Some(TAG_TABLE as u8)
}

fn lookup_object_field(table: usize, key_ptr: usize, key_tag: u32) -> Option<(usize, u32)> {
    if !is_table_object(table) { return None; }
    let lsizenode = read_u8(table + TABLE_LSIZENODE_OFFSET)?;
    if lsizenode > 20 { return None; }
    let count = 1usize << lsizenode;
    if count > MAX_NODE_SCAN { return None; }
    let nodes = read_ptr(table + TABLE_NODE_OFFSET).filter(|&p| plausible_ptr(p))?;
    for index in 0..count {
        let entry = index.checked_mul(TABLE_NODE_STRIDE).and_then(|offset| nodes.checked_add(offset))?;
        if read_u32(entry + NODE_KEY_TAG_OFFSET)? & TAG_MASK != key_tag { continue; }
        if read_ptr(entry + NODE_KEY_PTR_OFFSET) != Some(key_ptr) { continue; }
        return Some((read_ptr(entry).unwrap_or(0), read_u32(entry + NODE_VALUE_TAG_OFFSET)?));
    }
    None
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

fn lookup_number_field(table: usize, index: usize) -> Option<(usize, u32)> {
    if index == 0 || !is_table_object(table) { return None; }
    let count = read_u32(table + TABLE_ARRAY_COUNT_OFFSET)? as usize;
    if index <= count {
        let array = read_ptr(table + TABLE_ARRAY_POINTER_OFFSET).filter(|&p| plausible_ptr(p))?;
        let slot = array.checked_add((index - 1).checked_mul(TVALUE_STRIDE)?)?;
        let cell = read_cell(slot)?;
        if cell_tag(&cell) == TAG_NIL { return None; }
        return Some((cell_address(&cell), u32::from_le_bytes(cell[12..16].try_into().unwrap())));
    }
    lookup_object_field(table, (index as f64).to_bits() as usize, TAG_NUMBER)
}

fn global_value(lua_state: usize, name: &str) -> Option<[u8; TVALUE_STRIDE]> {
    let globals = match EXECUTOR_GLOBALS.load(Ordering::Acquire) {
        0 => read_ptr(lua_state + LS_GLOBALS)?,
        saved => saved,
    };
    if !is_table_object(globals) { return None; }
    let mut table = globals;
    for _ in 0..8 {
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

fn global_table(lua_state: usize, name: &str) -> Option<usize> {
    global_value(lua_state, name)
        .filter(|cell| cell_tag(cell) == TAG_TABLE && is_table_object(cell_address(cell)))
        .map(|cell| cell_address(&cell))
}

fn executor_table(lua_state: usize) -> Option<usize> {
    match EXECUTOR_GLOBALS.load(Ordering::Acquire) {
        0 => read_ptr(lua_state + LS_GLOBALS).filter(|&p| is_table_object(p)),
        saved if is_table_object(saved) => Some(saved),
        _ => None,
    }
}

fn executor_table_field(lua_state: usize, name: &str) -> Option<[u8; TVALUE_STRIDE]> {
    executor_table(lua_state).and_then(|globals| {
        lookup_string_field(globals, name).map(|(value, tag)| cell_from(value, tag))
    })
}

fn executor_function(lua_state: usize, name: &str) -> Option<usize> {
    executor_table_field(lua_state, name)
        .filter(|cell| cell_tag(cell) == TAG_FUNCTION)
        .map(|cell| cell_address(&cell))
}

fn table_field_function(table: usize, name: &str) -> Option<usize> {
    lookup_string_field(table, name)
        .filter(|(_, tag)| tag & TAG_MASK == TAG_FUNCTION)
        .map(|(value, _)| value)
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

fn push_text(lua_state: usize, text: &[u8]) -> Option<[u8; TVALUE_STRIDE]> {
    let top = read_ptr(lua_state + LS_TOP).filter(|&p| plausible_ptr(p))?;
    if fs::push_bytes(lua_state, text) != 1 { return None; }
    read_cell(top)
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

fn pcall_lua(lua_state: usize, closure: usize,
    arguments: &[[u8; TVALUE_STRIDE]]) -> Option<Vec<[u8; TVALUE_STRIDE]>> {
    let pcall = global_function(lua_state, "pcall")?;
    let mut call_arguments = Vec::with_capacity(arguments.len() + 1);
    call_arguments.push(function_cell(closure));
    call_arguments.extend_from_slice(arguments);
    let count = call_lua(lua_state, pcall, &call_arguments).ok()?;
    (0..count).map(|index| result_cell(lua_state, index)).collect()
}

fn text_of(lua_state: usize, cell: &[u8; TVALUE_STRIDE]) -> Vec<u8> {
    if cell_tag(cell) == TAG_STRING { return string_bytes(cell).unwrap_or_default(); }
    let Some(tostring) = global_function(lua_state, "tostring") else {
        return b"<unprintable>".to_vec();
    };
    match call_lua(lua_state, tostring, &[*cell]) {
        Ok(count) if count >= 1 => result_cell(lua_state, 0).and_then(|c| string_bytes(&c))
            .unwrap_or_else(|| b"<unprintable>".to_vec()),
        _ => b"<unprintable>".to_vec(),
    }
}

/// Varargs captured into a GC-visible scratch table so nested calls can
/// clobber the frame base without losing the values.
struct ArgumentScratch { id: u64, count: usize }

impl ArgumentScratch {
    fn capture(lua_state: usize) -> Option<Self> {
        let keepalive = KEEPALIVE.load(Ordering::Acquire);
        if keepalive == 0 { return None; }
        let base = read_ptr(lua_state + LS_BASE).filter(|&p| plausible_ptr(p))?;
        let top = read_ptr(lua_state + LS_TOP)?;
        if top < base || (top - base) % TVALUE_STRIDE != 0 { return None; }
        let count = (top - base) / TVALUE_STRIDE;
        if count > MAX_ARGUMENTS { return None; }
        let id = NEXT_SCRATCH.fetch_add(1, Ordering::Relaxed);
        for index in 0..count {
            let cell = read_cell(base + index * TVALUE_STRIDE)?;
            if !set_table_value(lua_state, &table_cell(keepalive),
                &cell_f64((id * SCRATCH_STRIDE) as f64 + index as f64), &cell) {
                return None;
            }
        }
        Some(Self { id, count })
    }

    fn get(&self, _lua_state: usize, index: usize) -> Option<[u8; TVALUE_STRIDE]> {
        let keepalive = KEEPALIVE.load(Ordering::Acquire);
        if keepalive == 0 || index >= self.count { return None; }
        let key = (self.id * SCRATCH_STRIDE) as f64 + index as f64;
        let (value, tag) = lookup_number_field(keepalive, key as usize)?;
        if tag & TAG_MASK == TAG_NIL { return None; }
        Some(cell_from(value, tag))
    }

    fn clear(&self, lua_state: usize) {
        let keepalive = KEEPALIVE.load(Ordering::Acquire);
        if keepalive == 0 { return; }
        for index in 0..self.count {
            let key = cell_f64((self.id * SCRATCH_STRIDE) as f64 + index as f64);
            let _ = set_table_value(lua_state, &table_cell(keepalive), &key, &nil_cell());
        }
    }
}

fn format_values(lua_state: usize, scratch: &ArgumentScratch) -> Vec<u8> {
    let mut output = Vec::new();
    for index in 0..scratch.count {
        if index > 0 { output.push(b'\t'); }
        let cell = scratch.get(lua_state, index).unwrap_or_else(nil_cell);
        output.extend_from_slice(&text_of(lua_state, &cell));
    }
    output
}

fn from_executor_thread(lua_state: usize) -> bool {
    let caller = CHECK_CALLER.load(Ordering::Acquire);
    if caller == 0 { return true; }
    match call_lua(lua_state, caller, &[]) {
        Ok(count) if count >= 1 => result_cell(lua_state, 0).is_some_and(|cell| lua_is_true(&cell)),
        _ => false,
    }
}

fn console_enabled(lua_state: usize) -> bool {
    let enabled = CONSOLE_ENABLED.load(Ordering::Acquire);
    if enabled == 0 { return true; }
    match call_lua(lua_state, enabled, &[]) {
        Ok(count) if count >= 1 => !result_cell(lua_state, 0).is_some_and(|cell| lua_is_false(&cell)),
        Ok(_) => true,
        Err(_) => true,
    }
}

fn report(level: f64, lua_state: usize, text: &[u8]) {
    let output = CONSOLE_OUTPUT.load(Ordering::Acquire);
    if output == 0 { return; }
    if !from_executor_thread(lua_state) || !console_enabled(lua_state) { return; }
    let Some(text_cell) = push_text(lua_state, text) else { return; };
    let _ = pcall_lua(lua_state, output, &[cell_f64(level), text_cell]);
}

fn checked(lua_state: usize, result: Result<(), String>) -> i32 {
    match result {
        Ok(()) => 0,
        Err(reason) => {
            // The Lua wrapper's `assert(ok, reason or default)`: an empty
            // reason is a truthy string there, so it is raised as-is.
            let _ = fs::push_bytes(lua_state, reason.as_bytes());
            ERROR_SENTINEL
        }
    }
}

fn boolean_cell(value: bool) -> [u8; TVALUE_STRIDE] {
    let mut cell = [0u8; TVALUE_STRIDE];
    cell[0] = value as u8;
    cell[12..16].copy_from_slice(&TAG_BOOLEAN.to_le_bytes());
    cell
}

/// `select("#", ...) > 0 and not not (select(1, ...)) or true`
fn topmost_argument(first: Option<&[u8; TVALUE_STRIDE]>) -> bool {
    match first {
        Some(cell) => lua_truthy(cell),
        None => true,
    }
}

fn console_operation(lua_state: usize, name: &str,
    arguments: &[[u8; TVALUE_STRIDE]]) -> i32 {
    let Some(callback) = global_function(lua_state, name) else { return 0; };
    match call_lua(lua_state, callback, arguments) {
        Ok(count) => {
            let exact = count >= 1 && result_cell(lua_state, 0)
                .is_some_and(|cell| cell_tag(&cell) == TAG_BOOLEAN && cell[0] != 0);
            if exact { return 0; }
            let reason = if count >= 2 {
                result_cell(lua_state, 1).and_then(|cell| string_bytes(&cell))
                    .and_then(|bytes| String::from_utf8(bytes).ok())
            } else { None };
            let message = reason.unwrap_or_else(|| "console operation failed".into());
            let _ = fs::push_bytes(lua_state, message.as_bytes());
            ERROR_SENTINEL
        }
        Err(usize::MAX) => -1,
        Err(_) => ERROR_SENTINEL,
    }
}

unsafe extern "sysv64" fn rconsole_show_native(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    console_operation(lua_state, "__synx_console_show", &[])
}
unsafe extern "sysv64" fn rconsole_hide_native(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    console_operation(lua_state, "__synx_console_hide", &[])
}
unsafe extern "sysv64" fn rconsole_toggle_native(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    console_operation(lua_state, "__synx_console_toggle", &[])
}
unsafe extern "sysv64" fn rconsole_top_native(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let first = argument_cell(lua_state, 1);
    let topmost = topmost_argument(first.as_ref());
    console_operation(lua_state, "__synx_console_top", &[boolean_cell(topmost)])
}

fn rconsole_text(lua_state: usize, level: f64) -> i32 {
    let Some(scratch) = ArgumentScratch::capture(lua_state) else { return 0; };
    let text = format_values(lua_state, &scratch);
    report(level, lua_state, &text);
    let result = match std::str::from_utf8(&text) {
        Ok(value) => print_text(value),
        Err(_) => Err("rconsoleprint expects UTF-8 text".into()),
    };
    let outcome = checked(lua_state, result);
    scratch.clear(lua_state);
    outcome
}

unsafe extern "sysv64" fn rconsole_create_native(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    checked(lua_state, create_console())
}
unsafe extern "sysv64" fn rconsole_destroy_native(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    checked(lua_state, destroy_console())
}
unsafe extern "sysv64" fn rconsole_clear_native(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    checked(lua_state, clear_console())
}
unsafe extern "sysv64" fn rconsole_print_native(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    rconsole_text(lua_state, 0.0)
}
unsafe extern "sysv64" fn rconsole_info_native(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    rconsole_text(lua_state, 0.0)
}
unsafe extern "sysv64" fn rconsole_warn_native(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    rconsole_text(lua_state, 1.0)
}
unsafe extern "sysv64" fn rconsole_err_native(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    rconsole_text(lua_state, 2.0)
}

/// One iteration of the input loop. When no line is pending the next
/// `task.wait` yields; the custom continuation below re-enters this step on
/// every resume, which is what a Rust frame could not do by itself.
fn console_input_step(lua_state: usize, error_sentinel: i32) -> i32 {
    match poll_line() {
        Ok(Some(line)) => match push_text(lua_state, line.as_bytes()) { Some(_) => 1, None => 0 },
        Ok(None) => {
            let Some(wait) = global_table(lua_state, "task")
                .and_then(|task| table_field_function(task, "wait")) else { return 0; };
            match call_lua(lua_state, wait, &[]) {
                Ok(count) => count as i32,
                Err(address) if address == usize::MAX => -1,
                Err(_) => error_sentinel,
            }
        }
        Err(reason) => {
            let _ = fs::push_bytes(lua_state, reason.as_bytes());
            error_sentinel
        }
    }
}

unsafe extern "sysv64" fn rconsole_input_native(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    console_input_step(lua_state, ERROR_SENTINEL)
}

unsafe extern "sysv64" fn console_input_continue(lua_state: usize, status: i32) -> i32 {
    let _fs = FsRestore::new();
    if status != 0 { return -3; }
    console_input_step(lua_state, -3)
}
unsafe extern "sysv64" fn rconsole_title_native(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let Some(scratch) = ArgumentScratch::capture(lua_state) else { return 0; };
    let title_cell = scratch.get(lua_state, 0).unwrap_or_else(nil_cell);
    let text = text_of(lua_state, &title_cell);
    let result = match std::str::from_utf8(&text) {
        Ok(value) => title(value),
        Err(_) => Err("rconsolesettitle expects UTF-8 text".into()),
    };
    let outcome = checked(lua_state, result);
    scratch.clear(lua_state);
    outcome
}

fn print_like(lua_state: usize, level: f64, name: &str) -> i32 {
    let Some(scratch) = ArgumentScratch::capture(lua_state) else { return 0; };
    let text = format_values(lua_state, &scratch);
    report(level, lua_state, &text);
    let callback = executor_table_field(lua_state, "__synx_console_originals")
        .filter(|cell| cell_tag(cell) == TAG_TABLE)
        .and_then(|cell| table_field_function(cell_address(&cell), name));
    let Some(callback) = callback else {
        scratch.clear(lua_state);
        return 0;
    };
    let mut arguments = Vec::with_capacity(scratch.count);
    for index in 0..scratch.count {
        arguments.push(scratch.get(lua_state, index).unwrap_or_else(nil_cell));
    }
    let outcome = match call_lua(lua_state, callback, &arguments) {
        Ok(count) => count as i32,
        Err(address) => {
            scratch.clear(lua_state);
            return if address == usize::MAX { -1 } else { ERROR_SENTINEL };
        }
    };
    scratch.clear(lua_state);
    outcome
}

unsafe extern "sysv64" fn print_native(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    print_like(lua_state, 0.0, "print")
}
unsafe extern "sysv64" fn warn_native(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    print_like(lua_state, 1.0, "warn")
}

fn lowercase(bytes: &[u8]) -> Vec<u8> {
    bytes.iter().map(|byte| byte.to_ascii_lowercase()).collect()
}

/// The Lua wrapper's `error_titles[string.lower(kind)] or "Runtime Error"`.
fn error_title(kind: &[u8]) -> &'static [u8] {
    match lowercase(kind).as_slice() {
        b"syntax" => b"Syntax Error",
        b"runtime" => b"Runtime Error",
        b"timeout" => b"Execution Timed Out",
        b"environment" => b"Executor Environment Error",
        b"internal" => b"Internal Executor Error",
        _ => b"Runtime Error",
    }
}

fn defaulted_text(lua_state: usize, scratch: &ArgumentScratch, index: usize,
    default: &[u8]) -> Vec<u8> {
    match scratch.get(lua_state, index) {
        None => default.to_vec(),
        Some(cell) if cell_tag(&cell) == TAG_NIL || lua_is_false(&cell) => default.to_vec(),
        Some(cell) => text_of(lua_state, &cell),
    }
}

unsafe extern "sysv64" fn report_error_native(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let Some(scratch) = ArgumentScratch::capture(lua_state) else { return 0; };
    let kind = defaulted_text(lua_state, &scratch, 0, b"runtime");
    let source = defaulted_text(lua_state, &scratch, 1, b"Synapse X User Script");
    let message = defaulted_text(lua_state, &scratch, 2, b"unknown error");
    let trace = defaulted_text(lua_state, &scratch, 3, &message);
    let title = error_title(&kind);
    let mut banner = b"[Synapse X] ".to_vec();
    banner.extend_from_slice(title);
    banner.push(b'\n');
    banner.extend_from_slice(&trace);
    let mut recorded = false;
    if let Some(reporter) = executor_function(lua_state, "__synx_report_script_error_raw") {
        let arguments = (|| -> Option<Vec<[u8; TVALUE_STRIDE]>> {
            let mut cells = Vec::with_capacity(4);
            for text in [&kind, &source, &message, &trace] {
                cells.push(push_text(lua_state, text)?);
            }
            Some(cells)
        })();
        if let Some(arguments) = arguments {
            if let Some(results) = pcall_lua(lua_state, reporter, &arguments) {
                let ok = results.first().is_some_and(lua_truthy);
                let accepted = results.get(1);
                recorded = ok && accepted.is_some() && !accepted.is_some_and(lua_is_false);
            }
        }
    }
    let console_on = match executor_function(lua_state, "__synx_console_enabled_raw") {
        Some(enabled) => match pcall_lua(lua_state, enabled, &[]) {
            Some(results) => !(results.first().is_some_and(lua_truthy)
                && results.get(1).is_some_and(lua_is_false)),
            None => true,
        },
        None => true,
    };
    if !recorded && console_on {
        if let Some(output) = executor_function(lua_state, "__synx_console_output_raw") {
            if let Some(banner_cell) = push_text(lua_state, &banner) {
                if let Some(results) = pcall_lua(lua_state, output, &[cell_f64(1.0), banner_cell]) {
                    recorded = results.first().is_some_and(lua_truthy)
                        && !results.get(1).is_some_and(lua_is_false);
                }
            }
        }
    }
    if !console_on || !recorded {
        let forward = executor_table_field(lua_state, "__synx_console_originals")
            .filter(|cell| cell_tag(cell) == TAG_TABLE)
            .and_then(|cell| table_field_function(cell_address(&cell), "warn"));
        if let Some(forward) = forward {
            if let Some(banner_cell) = push_text(lua_state, &banner) {
                let _ = pcall_lua(lua_state, forward, &[banner_cell]);
            }
        }
    }
    scratch.clear(lua_state);
    push_boolean(lua_state, recorded)
}


pub fn register() -> Result<(), String> {
    let snapshot = guest::exec::ready_snapshot()?;
    let lua_state = snapshot.lua_state;
    IMAGE_BASE.store(snapshot.image_base, Ordering::Release);
    let top_before = read_ptr(lua_state + LS_TOP).filter(|&p| plausible_ptr(p))
        .ok_or("console registration stack is unavailable")?;
    let globals = read_ptr(lua_state + LS_GLOBALS).filter(|&p| is_table_object(p))
        .ok_or("executor globals are unavailable for the console")?;
    EXECUTOR_GLOBALS.store(globals, Ordering::Release);
    CONSOLE_OUTPUT.store(0, Ordering::Release);
    CHECK_CALLER.store(0, Ordering::Release);
    CONSOLE_ENABLED.store(0, Ordering::Release);
    KEEPALIVE.store(0, Ordering::Release);
    guest::exec::with_guest_fs(|| unsafe {
        let push: unsafe extern "sysv64" fn(usize, unsafe extern "sysv64" fn(usize) -> i32,
            *const c_char, i32, usize) = std::mem::transmute(snapshot.image_base + PUSH_CCLOSURE_RVA);
        let set: unsafe extern "sysv64" fn(usize, i32, *const c_char) =
            std::mem::transmute(snapshot.image_base + SET_FIELD_RVA);
        for (name, callback) in [
            (c"__synx_console_create", lua_create as unsafe extern "sysv64" fn(usize) -> i32),
            (c"__synx_console_destroy", lua_destroy),
            (c"__synx_console_clear", lua_clear),
            (c"__synx_console_print", lua_print),
            (c"__synx_console_title", lua_title),
            (c"__synx_console_poll", lua_poll),
            (c"__synx_console_show", lua_show),
            (c"__synx_console_hide", lua_hide),
            (c"__synx_console_toggle", lua_toggle),
            (c"__synx_console_top", lua_top),
            (c"__synx_console_output_raw", lua_output),
        ] {
            push(snapshot.lua_state, callback, name.as_ptr(), 0, 0);
            set(snapshot.lua_state, LUA_GLOBALSINDEX, name.as_ptr());
        }
    });
    CONSOLE_OUTPUT.store(global_function(lua_state, "__synx_console_output_raw").unwrap_or(0),
        Ordering::Release);
    CHECK_CALLER.store(global_function(lua_state, "checkcaller").unwrap_or(0), Ordering::Release);
    CONSOLE_ENABLED.store(global_function(lua_state, "__synx_console_enabled_raw").unwrap_or(0),
        Ordering::Release);
    let keepalive = create_table(lua_state, 0, 0)
        .ok_or("console keepalive table could not be created")?;
    KEEPALIVE.store(keepalive, Ordering::Release);
    if !set_field_value(lua_state, globals, "__synx_console_keepalive", &table_cell(keepalive)) {
        return Err("console keepalive table could not be published".into());
    }
    let originals = create_table(lua_state, 0, 2)
        .ok_or("console originals table could not be created")?;
    for name in ["print", "warn"] {
        let value = global_value(lua_state, name).unwrap_or_else(nil_cell);
        if !set_field_value(lua_state, originals, name, &value) {
            return Err("console originals could not be captured".into());
        }
    }
    if !set_field_value(lua_state, globals, "__synx_console_originals", &table_cell(originals)) {
        return Err("console originals could not be published".into());
    }
    let mut page = guest::abi::ThunkPage::new().ok_or("console callback thunk page is unavailable")?;
    let error_target = crate::native::newcclosure::runtime_error_address();
    if error_target == 0 { return Err("console error target is unavailable".into()); }
    let continuation = crate::native::newcclosure::yieldable_continuation();
    if continuation == 0 {
        return Err("yieldable continuation is unavailable for the console".into());
    }
    let input_continuation = page.yieldable_continuation(
        console_input_continue as *const () as usize, error_target)
        .ok_or("console input continuation could not be emitted")?;
    let mut thunk = |inner: usize| page.callback_with_error(inner, error_target, ERROR_SENTINEL)
        .map(|address| unsafe { std::mem::transmute::<usize, unsafe extern "sysv64" fn(usize) -> i32>(address) })
        .ok_or_else(|| "console callback thunk could not be emitted".to_string());
    let entries: [(&[&str], unsafe extern "sysv64" fn(usize) -> i32, usize); 16] = [
        (&["rconsolecreate", "consolecreate"],
            thunk(rconsole_create_native as *const () as usize)?, continuation),
        (&["rconsoledestroy", "consoledestroy"],
            thunk(rconsole_destroy_native as *const () as usize)?, continuation),
        (&["rconsoleclear", "consoleclear"],
            thunk(rconsole_clear_native as *const () as usize)?, continuation),
        (&["rconsoleprint", "consoleprint"],
            thunk(rconsole_print_native as *const () as usize)?, continuation),
        (&["rconsolesettitle", "rconsolename", "consolesettitle"],
            thunk(rconsole_title_native as *const () as usize)?, continuation),
        (&["rconsoleinfo", "consoleinfo", "consolesinfo", "rconsole_info"],
            thunk(rconsole_info_native as *const () as usize)?, continuation),
        (&["rconsolewarn", "consolewarn", "rconsole_warn"],
            thunk(rconsole_warn_native as *const () as usize)?, continuation),
        (&["rconsoleerr", "consoleerr", "consoleerror", "rconsole_err",
            "rconsole_error", "rconsoleerror"],
            thunk(rconsole_err_native as *const () as usize)?, continuation),
        (&["rconsoleinput", "consoleinput"],
            thunk(rconsole_input_native as *const () as usize)?, input_continuation),
        (&["print"], thunk(print_native as *const () as usize)?, continuation),
        (&["warn"], thunk(warn_native as *const () as usize)?, continuation),
        (&["__synx_report_error_raw"],
            thunk(report_error_native as *const () as usize)?, continuation),
        (&["rconsoleshow"], thunk(rconsole_show_native as *const () as usize)?, continuation),
        (&["rconsolehide", "rconsolehidden"],
            thunk(rconsole_hide_native as *const () as usize)?, continuation),
        (&["rconsoletoggle"], thunk(rconsole_toggle_native as *const () as usize)?, continuation),
        (&["rconsoletop"], thunk(rconsole_top_native as *const () as usize)?, continuation),
    ];
    for (names, callback, cont) in entries {
        let Some(top) = read_ptr(lua_state + LS_TOP) else {
            return Err("console stack top is unreadable".into());
        };
        let Some(last) = read_ptr(lua_state + LS_STACK_LAST) else {
            return Err("console stack limit is unreadable".into());
        };
        if top.checked_add(TVALUE_STRIDE).is_none_or(|next| next > last) {
            return Err("console registration stack is full".into());
        }
        let mut terminated = names[0].as_bytes().to_vec();
        terminated.push(0);
        guest::exec::with_guest_fs(|| unsafe {
            let push: unsafe extern "sysv64" fn(usize, unsafe extern "sysv64" fn(usize) -> i32,
                *const c_char, i32, usize) =
                std::mem::transmute(snapshot.image_base + PUSH_CCLOSURE_RVA);
            push(lua_state, callback, terminated.as_ptr().cast(), 0, cont);
        });
        let Some(closure) = read_ptr(top).filter(|&p| plausible_ptr(p)) else {
            return Err("console closure could not be created".into());
        };
        let closure_cell = function_cell(closure);
        for name in names {
            if !set_field_value(lua_state, globals, name, &closure_cell) {
                return Err(format!("console field {name} could not be set"));
            }
        }
        let _ = write_ptr(lua_state + LS_TOP, top);
    }
    let _ = write_ptr(lua_state + LS_TOP, top_before);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{boolean_cell, error_title, lowercase, topmost_argument, TVALUE_STRIDE};

    #[test]
    fn topmost_defaults_true_and_follows_lua_truthiness() {
        assert!(topmost_argument(None));
        let mut false_cell = [0u8; TVALUE_STRIDE];
        false_cell[12..16].copy_from_slice(&1u32.to_le_bytes());
        assert!(!topmost_argument(Some(&false_cell)));
        let mut true_cell = false_cell;
        true_cell[0] = 1;
        assert!(topmost_argument(Some(&true_cell)));
        let mut zero_cell = [0u8; TVALUE_STRIDE];
        zero_cell[12..16].copy_from_slice(&3u32.to_le_bytes());
        assert!(topmost_argument(Some(&zero_cell)));
        assert_eq!(boolean_cell(true)[0], 1);
        assert_eq!(boolean_cell(false)[0], 0);
    }

    #[test]
    fn lowercase_is_byte_wise_ascii() {
        assert_eq!(lowercase(b"RUNTIME").as_slice(), b"runtime");
        assert_eq!(lowercase(b"MiXeD-1").as_slice(), b"mixed-1");
        assert_eq!(lowercase(&[0xC3, 0x89]).as_slice(), &[0xC3, 0x89]);
    }

    #[test]
    fn error_titles_match_the_lua_table_and_fallback() {
        assert_eq!(error_title(b"runtime"), b"Runtime Error".as_slice());
        assert_eq!(error_title(b"RUNTIME"), b"Runtime Error".as_slice());
        assert_eq!(error_title(b"syntax"), b"Syntax Error".as_slice());
        assert_eq!(error_title(b"timeout"), b"Execution Timed Out".as_slice());
        assert_eq!(error_title(b"environment"), b"Executor Environment Error".as_slice());
        assert_eq!(error_title(b"internal"), b"Internal Executor Error".as_slice());
        assert_eq!(error_title(b"unknown"), b"Runtime Error".as_slice());
        assert_eq!(error_title(b""), b"Runtime Error".as_slice());
    }
}

            
           
           
                                     
                                                                                                       
     
           
                                     
                                                                  
     
 
