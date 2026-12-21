                                                                        
                                                                      

use std::arch::asm;
use std::collections::VecDeque;
use std::ffi::c_char;
use std::sync::{Mutex, OnceLock};

use guest::layout::{LS_BASE, LS_TOP, TAG_NUMBER, TAG_STRING, TSTRING_DATA, TSTRING_LEN, TVALUE_STRIDE};
use guest::memory::{plausible_ptr, read_ptr, read_raw, read_u8, read_u32, write_ptr, write_raw};

use crate::native::fs;

const PUSH_CCLOSURE_RVA: usize = 0x236_554f;
const SET_FIELD_RVA: usize = 0x236_4694;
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

pub fn register() -> Result<(), String> {
    let snapshot = guest::exec::ready_snapshot()?;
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
    Ok(())
}

            
           
           
                                     
                                                                                                       
     
           
                                     
                                                                  
     
 
