                                                                                

use std::arch::asm;
use std::collections::HashMap;
use std::ffi::c_char;
use std::ptr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

use guest::layout::{LS_BASE, LS_TOP, TAG_BOOLEAN, TAG_NUMBER, TAG_STRING, TSTRING_DATA, TSTRING_LEN, TVALUE_STRIDE};
use guest::memory::{plausible_ptr, read_ptr, read_raw, read_u32, write_ptr, write_raw};

use crate::native::fs;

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
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::exposed_environment_name;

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

            
           
                 
           
                                                    
                                                     
                                                                    
                                                                       
     
           
                                     
                                                                                                    
     
 
