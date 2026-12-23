use std::arch::asm;
use std::collections::HashSet;
use std::ffi::c_char;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use guest::layout::{LS_BASE, LS_TOP, TAG_BOOLEAN, TAG_NUMBER, TAG_STRING, TSTRING_DATA,
    TSTRING_LEN, TVALUE_STRIDE};
use guest::memory::{plausible_ptr, read_ptr, read_raw, read_u32, write_ptr, write_raw};

use crate::native::support;

const PUSH_CCLOSURE_RVA: usize = 0x236_554f;
const SET_FIELD_RVA: usize = 0x236_4694;
const LUA_GLOBALSINDEX: i32 = -10002;
const MAX_TEXT_BYTES: usize = 10 * 1024 * 1024;
const MAX_ABS_FILE_BYTES: u64 = 64 * 1024 * 1024;
const MAX_DIRECTORY_ENTRIES: usize = 100_000;
const MAX_APPROVED_PATHS: usize = 100_000;

const OFN_OVERWRITEPROMPT: u32 = 0x0000_0002;
const OFN_NOCHANGEDIR: u32 = 0x0000_0008;
const OFN_ALLOWMULTISELECT: u32 = 0x0000_0200;
const OFN_PATHMUSTEXIST: u32 = 0x0000_0800;
const OFN_FILEMUSTEXIST: u32 = 0x0000_1000;
const OFN_EXPLORER: u32 = 0x0008_0000;
const BIF_RETURNONLYFSDIRS: u32 = 0x0000_0001;
const BIF_NEWDIALOGSTYLE: u32 = 0x0000_0040;

#[repr(C)]
struct OpenFileNameW {
    struct_size: u32,
    owner: usize,
    instance: usize,
    filter: *const u16,
    custom_filter: *mut u16,
    max_custom_filter: u32,
    filter_index: u32,
    file: *mut u16,
    max_file: u32,
    file_title: *mut u16,
    max_file_title: u32,
    initial_dir: *const u16,
    title: *const u16,
    flags: u32,
    file_offset: u16,
    file_extension: u16,
    default_extension: *const u16,
    custom_data: isize,
    hook: usize,
    template_name: *const u16,
    reserved: usize,
    reserved_u32: u32,
    flags_ex: u32,
}

#[repr(C)]
struct BrowseInfoW {
    owner: usize,
    root: usize,
    display_name: *mut u16,
    title: *const u16,
    flags: u32,
    callback: usize,
    parameter: isize,
    image: i32,
}

#[link(name = "comdlg32")]
unsafe extern "system" {
    fn GetOpenFileNameW(options: *mut OpenFileNameW) -> i32;
    fn GetSaveFileNameW(options: *mut OpenFileNameW) -> i32;
}

#[link(name = "shell32")]
unsafe extern "system" {
    fn SHBrowseForFolderW(info: *mut BrowseInfoW) -> *mut u16;
    fn SHGetPathFromIDListW(pidl: *const u16, path: *mut u16) -> i32;
}

#[link(name = "ole32")]
unsafe extern "system" {
    fn CoTaskMemFree(pointer: *mut u16);
}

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

fn approved_paths() -> &'static Mutex<HashSet<PathBuf>> {
    static APPROVED: OnceLock<Mutex<HashSet<PathBuf>>> = OnceLock::new();
    APPROVED.get_or_init(|| Mutex::new(HashSet::new()))
}

fn argument(lua_state: usize, index: usize) -> Option<(usize, u32)> {
    let base = read_ptr(lua_state + LS_BASE).filter(|&p| plausible_ptr(p))?;
    let top = read_ptr(lua_state + LS_TOP)?;
    let cell = base.checked_add(index.checked_sub(1)?.checked_mul(TVALUE_STRIDE)?)?;
    if top < cell + TVALUE_STRIDE { return None; }
    Some((cell, read_u32(cell + 12)?))
}

fn bytes_arg(lua_state: usize, index: usize) -> Option<Vec<u8>> {
    let (cell, tag) = argument(lua_state, index)?;
    if tag != TAG_STRING { return None; }
    let string = read_ptr(cell).filter(|&p| plausible_ptr(p))?;
    let length = read_u32(string + TSTRING_LEN)? as usize;
    if length > MAX_TEXT_BYTES { return None; }
    let mut bytes = vec![0u8; length];
    if length > 0 && !read_raw(string + TSTRING_DATA, &mut bytes) { return None; }
    Some(bytes)
}

fn string_arg(lua_state: usize, index: usize) -> Option<String> {
    String::from_utf8(bytes_arg(lua_state, index)?).ok()
}

fn optional_string(lua_state: usize, index: usize) -> String {
    string_arg(lua_state, index).unwrap_or_default()
}

fn lossy_string(lua_state: usize, index: usize) -> String {
    match bytes_arg(lua_state, index) {
        Some(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
        None => String::new(),
    }
}

unsafe extern "sysv64" fn console_enabled_raw(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    push_bool(lua_state, crate::communication::console_log::enabled())
}

unsafe extern "sysv64" fn report_script_error_raw(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let kind = crate::communication::error::ScriptErrorKind::from_name(&lossy_string(lua_state, 1))
        .unwrap_or(crate::communication::error::ScriptErrorKind::Runtime);
    let source = lossy_string(lua_state, 2);
    let message = lossy_string(lua_state, 3);
    let traceback = lossy_string(lua_state, 4);
    let _ = crate::communication::error::record(kind, &source, &message, &traceback);
    0
}

fn integer_arg(lua_state: usize, index: usize) -> Option<i64> {
    let (cell, tag) = argument(lua_state, index)?;
    if tag != TAG_NUMBER { return None; }
    let bits = read_ptr(cell)? as u64;
    let value = f64::from_bits(bits);
    (value.is_finite() && value >= i64::MIN as f64 && value <= i64::MAX as f64)
        .then_some(value.trunc() as i64)
}

fn bool_arg(lua_state: usize, index: usize) -> Option<bool> {
    let (cell, tag) = argument(lua_state, index)?;
    if tag != TAG_BOOLEAN { return None; }
    Some(guest::memory::read_u8(cell).unwrap_or(0) != 0)
}

fn push_nil(lua_state: usize) -> i32 {
    let Some(top) = read_ptr(lua_state + LS_TOP).filter(|&p| plausible_ptr(p)) else { return 0; };
    if write_raw(top, &[0u8; TVALUE_STRIDE]) && write_ptr(lua_state + LS_TOP, top + TVALUE_STRIDE) {
        1
    } else { 0 }
}

fn push_bool(lua_state: usize, value: bool) -> i32 {
    let Some(top) = read_ptr(lua_state + LS_TOP).filter(|&p| plausible_ptr(p)) else { return 0; };
    let mut cell = [0u8; TVALUE_STRIDE];
    cell[..8].copy_from_slice(&(value as u64).to_le_bytes());
    cell[12..16].copy_from_slice(&TAG_BOOLEAN.to_le_bytes());
    if write_raw(top, &cell) && write_ptr(lua_state + LS_TOP, top + TVALUE_STRIDE) { 1 } else { 0 }
}

fn push_string_result(lua_state: usize, result: Result<Option<String>, String>) -> i32 {
    match result {
        Ok(Some(text)) => crate::native::fs::push_bytes(lua_state, text.as_bytes()),
        Ok(None) => push_nil(lua_state),
        Err(message) => {
            if push_nil(lua_state) == 0 { return 0; }
            if crate::native::fs::push_bytes(lua_state, message.as_bytes()) == 1 { 2 } else { 1 }
        },
    }
}

fn push_bytes_result(lua_state: usize, result: Result<Option<Vec<u8>>, String>) -> i32 {
    match result {
        Ok(Some(bytes)) => crate::native::fs::push_bytes(lua_state, &bytes),
        Ok(None) => push_nil(lua_state),
        Err(message) => {
            if push_nil(lua_state) == 0 { return 0; }
            if crate::native::fs::push_bytes(lua_state, message.as_bytes()) == 1 { 2 } else { 1 }
        },
    }
}

fn push_unit_result(lua_state: usize, result: Result<(), String>) -> i32 {
    match result {
        Ok(()) => push_bool(lua_state, true),
        Err(message) => {
            if push_nil(lua_state) == 0 { return 0; }
            if crate::native::fs::push_bytes(lua_state, message.as_bytes()) == 1 { 2 } else { 1 }
        },
    }
}

fn path_key(path: &Path) -> Option<PathBuf> {
    if let Ok(canonical) = fs::canonicalize(path) { return Some(canonical); }
    let parent = path.parent()?;
    let name = path.file_name()?;
    fs::canonicalize(parent).ok().map(|directory| directory.join(name))
}

fn approve_path(path: &Path) -> Option<PathBuf> {
    let key = path_key(path)?;
    if let Ok(mut set) = approved_paths().lock() {
        if set.len() >= MAX_APPROVED_PATHS { set.clear(); }
        set.insert(key.clone());
    }
    Some(key)
}

fn require_approved(path: &Path) -> Result<PathBuf, String> {
    let key = path_key(path).ok_or("dialog path could not be resolved")?;
    let known = approved_paths().lock().map(|set| set.contains(&key)).unwrap_or(false);
    if !known { return Err("path was not selected by a file dialog".into()); }
    Ok(key)
}

fn display_path(path: &Path) -> String {
    let text = path.to_string_lossy();
    if let Some(rest) = text.strip_prefix("\\\\?\\UNC\\") {
        format!("\\\\{rest}")
    } else if let Some(rest) = text.strip_prefix("\\\\?\\") {
        rest.to_string()
    } else {
        text.into_owned()
    }
}

fn wide_null(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}

fn wide_filter(filter: &str) -> Vec<u16> {
    if filter.is_empty() { return wide_filter("All Files\0*.*\0"); }
    let mut output = Vec::new();
    for part in filter.split('\0') {
        if part.is_empty() { continue; }
        output.extend(part.encode_utf16());
        output.push(0);
    }
    if output.is_empty() {
        output.extend("All Files".encode_utf16());
        output.push(0);
        output.extend("*.*".encode_utf16());
        output.push(0);
    }
    while output.len() < 2 || output[output.len() - 1] != 0 || output[output.len() - 2] != 0 {
        output.push(0);
    }
    output
}

fn optional_wide(pointer: *const u16, buffer: &[u16]) -> *const u16 {
    if buffer.is_empty() || buffer.len() == 1 { pointer } else { buffer.as_ptr() }
}

fn read_wide_segment(buffer: &[u16], start: usize) -> (String, usize) {
    let mut end = start;
    while end < buffer.len() && buffer[end] != 0 { end += 1; }
    let text = String::from_utf16_lossy(&buffer[start..end]);
    (text, (end + 1).min(buffer.len()))
}

fn dialog_filter_flags(kind: i64) -> u32 {
    match kind {
        0 => OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR,
        1 => OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR
            | OFN_ALLOWMULTISELECT | OFN_EXPLORER,
        _ => OFN_OVERWRITEPROMPT | OFN_NOCHANGEDIR,
    }
}

fn run_file_dialog(kind: i64, title: &str, filter: &str, initial_dir: &str,
    suggested: &str, default_extension: &str) -> Result<Option<Vec<String>>, String> {
    let title_wide = wide_null(title);
    let filter_wide = wide_filter(filter);
    let initial_wide = if initial_dir.is_empty() { Vec::new() } else { wide_null(initial_dir) };
    let default_wide = if default_extension.is_empty() { Vec::new() } else { wide_null(default_extension) };
    if kind == 3 {
        let mut info = BrowseInfoW {
            owner: 0,
            root: 0,
            display_name: std::ptr::null_mut(),
            title: title_wide.as_ptr(),
            flags: BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE,
            callback: 0,
            parameter: 0,
            image: 0,
        };
        let pidl = unsafe { SHBrowseForFolderW(&mut info) };
        if pidl.is_null() { return Ok(None); }
        let mut buffer = [0u16; 32768];
        let ok = unsafe { SHGetPathFromIDListW(pidl, buffer.as_mut_ptr()) } != 0;
        unsafe { CoTaskMemFree(pidl); }
        if !ok { return Ok(None); }
        let (path, _) = read_wide_segment(&buffer, 0);
        if path.is_empty() { return Ok(None); }
        return Ok(Some(vec![path]));
    }
    let mut file_buffer = vec![0u16; 32768];
    if kind != 1 && !suggested.is_empty() {
        let units: Vec<u16> = suggested.encode_utf16().take(file_buffer.len() - 1).collect();
        file_buffer[..units.len()].copy_from_slice(&units);
    }
    let mut options = OpenFileNameW {
        struct_size: std::mem::size_of::<OpenFileNameW>() as u32,
        owner: 0,
        instance: 0,
        filter: filter_wide.as_ptr(),
        custom_filter: std::ptr::null_mut(),
        max_custom_filter: 0,
        filter_index: 0,
        file: file_buffer.as_mut_ptr(),
        max_file: file_buffer.len() as u32,
        file_title: std::ptr::null_mut(),
        max_file_title: 0,
        initial_dir: optional_wide(std::ptr::null(), &initial_wide),
        title: title_wide.as_ptr(),
        flags: dialog_filter_flags(kind),
        file_offset: 0,
        file_extension: 0,
        default_extension: optional_wide(std::ptr::null(), &default_wide),
        custom_data: 0,
        hook: 0,
        template_name: std::ptr::null(),
        reserved: 0,
        reserved_u32: 0,
        flags_ex: 0,
    };
    let accepted = unsafe {
        if kind == 2 { GetSaveFileNameW(&mut options) } else { GetOpenFileNameW(&mut options) }
    } != 0;
    if !accepted { return Ok(None); }
    if kind == 1 {
        let (directory, next) = read_wide_segment(&file_buffer, 0);
        let mut results = Vec::new();
        if next >= file_buffer.len() || file_buffer[next] == 0 {
            if !directory.is_empty() { results.push(directory); }
        } else {
            let mut position = next;
            while position < file_buffer.len() && file_buffer[position] != 0 {
                let (name, following) = read_wide_segment(&file_buffer, position);
                position = following;
                if !name.is_empty() { results.push(format!("{directory}\\{name}")); }
            }
        }
        if results.is_empty() { return Ok(None); }
        return Ok(Some(results));
    }
    let (path, _) = read_wide_segment(&file_buffer, 0);
    if path.is_empty() { Ok(None) } else { Ok(Some(vec![path])) }
}

unsafe extern "sysv64" fn file_dialog_raw(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let result = (|| -> Result<Option<String>, String> {
        let kind = integer_arg(lua_state, 1).ok_or("file dialog kind is invalid")?;
        if !(0..=3).contains(&kind) { return Err("file dialog kind is invalid".into()); }
        let title = optional_string(lua_state, 2);
        let filter = optional_string(lua_state, 3);
        let initial = optional_string(lua_state, 4);
        let suggested = optional_string(lua_state, 5);
        let extension = optional_string(lua_state, 6);
        let selected = run_file_dialog(kind, &title, &filter, &initial, &suggested, &extension)?;
        let Some(paths) = selected else { return Ok(None); };
        for path in &paths { approve_path(Path::new(path)); }
        Ok(Some(paths.join("\n")))
    })();
    push_string_result(lua_state, result)
}

unsafe extern "sysv64" fn abs_read_raw(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let result = (|| -> Result<Option<Vec<u8>>, String> {
        let path = string_arg(lua_state, 1).ok_or("Read expects a path")?;
        let path = PathBuf::from(path);
        let key = require_approved(&path)?;
        let metadata = fs::metadata(&key).map_err(|error| format!("Read: {error}"))?;
        if !metadata.is_file() { return Err("Read: item is not a file".into()); }
        if metadata.len() > MAX_ABS_FILE_BYTES { return Err("Read: file is too large".into()); }
        let bytes = fs::read(&key).map_err(|error| format!("Read: {error}"))?;
        Ok(Some(bytes))
    })();
    push_bytes_result(lua_state, result)
}

unsafe extern "sysv64" fn abs_write_raw(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let result = (|| -> Result<(), String> {
        let path = string_arg(lua_state, 1).ok_or("Write expects a path")?;
        let key = require_approved(Path::new(&path))?;
        let data = bytes_arg(lua_state, 2).ok_or("Write expects data")?;
        let append = bool_arg(lua_state, 3).unwrap_or(false);
        let mut options = OpenOptions::new();
        options.create(true).write(true).append(append).truncate(!append);
        let mut file = options.open(&key).map_err(|error| format!("Write: {error}"))?;
        file.write_all(&data).map_err(|error| format!("Write: {error}"))
    })();
    push_unit_result(lua_state, result)
}

unsafe extern "sysv64" fn abs_delete_raw(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let result = (|| -> Result<(), String> {
        let path = string_arg(lua_state, 1).ok_or("Delete expects a path")?;
        let key = require_approved(Path::new(&path))?;
        let metadata = fs::symlink_metadata(&key).map_err(|error| format!("Delete: {error}"))?;
        let outcome = if metadata.is_dir() { fs::remove_dir_all(&key) } else { fs::remove_file(&key) };
        outcome.map_err(|error| format!("Delete: {error}"))?;
        if let Ok(mut set) = approved_paths().lock() {
            set.retain(|known| !known.starts_with(&key));
        }
        Ok(())
    })();
    push_unit_result(lua_state, result)
}

unsafe extern "sysv64" fn abs_isfile_raw(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let value = (|| -> bool {
        let Some(path) = string_arg(lua_state, 1) else { return false; };
        let Ok(key) = require_approved(Path::new(&path)) else { return false; };
        fs::metadata(key).is_ok_and(|metadata| metadata.is_file())
    })();
    push_bool(lua_state, value)
}

unsafe extern "sysv64" fn abs_isfolder_raw(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let value = (|| -> bool {
        let Some(path) = string_arg(lua_state, 1) else { return false; };
        let Ok(key) = require_approved(Path::new(&path)) else { return false; };
        fs::metadata(key).is_ok_and(|metadata| metadata.is_dir())
    })();
    push_bool(lua_state, value)
}

unsafe extern "sysv64" fn abs_list_raw(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let result = (|| -> Result<Option<String>, String> {
        let path = string_arg(lua_state, 1).ok_or("List expects a path")?;
        let recursive = bool_arg(lua_state, 2).unwrap_or(false);
        let key = require_approved(Path::new(&path))?;
        if !fs::metadata(&key).is_ok_and(|metadata| metadata.is_dir()) {
            return Err("MadiumFileDialogItem.List: item is not a folder".into());
        }
        let mut entries = Vec::new();
        let mut pending = vec![key.clone()];
        while let Some(directory) = pending.pop() {
            let iterator = fs::read_dir(&directory)
                .map_err(|_| "MadiumFileDialogItem.List: cannot list folder".to_string())?;
            for entry in iterator {
                let entry = entry.map_err(|_| "MadiumFileDialogItem.List: cannot list folder".to_string())?;
                let child = entry.path();
                entries.push(child.clone());
                if entries.len() > MAX_DIRECTORY_ENTRIES {
                    return Err("MadiumFileDialogItem.List: too many entries".into());
                }
                if recursive && entry.file_type().map(|kind| kind.is_dir()).unwrap_or(false) {
                    pending.push(child);
                }
            }
            if !recursive { break; }
        }
        entries.sort();
        let mut lines = Vec::with_capacity(entries.len());
        for entry in entries {
            approve_path(&entry);
            lines.push(display_path(&entry));
        }
        Ok(Some(lines.join("\n")))
    })();
    push_string_result(lua_state, result)
}

unsafe extern "sysv64" fn abs_makefolder_raw(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let result = (|| -> Result<Option<String>, String> {
        let parent = string_arg(lua_state, 1).ok_or("MakeFolder expects a parent path")?;
        let name = string_arg(lua_state, 2).ok_or("MakeFolder expects a folder name")?;
        if name.is_empty() || name == "." || name == ".." || name.len() > 255
            || name.chars().any(|character| character < ' '
                || matches!(character, '/' | '\\' | ':')) {
            return Err("MadiumFileDialogItem.MakeFolder: invalid folder name".into());
        }
        let parent_path = PathBuf::from(&parent);
        let parent_key = require_approved(&parent_path)?;
        let target = parent_key.join(&name);
        fs::create_dir_all(&target)
            .map_err(|error| format!("MadiumFileDialogItem.MakeFolder: {error}"))?;
        let canonical = fs::canonicalize(&target)
            .map_err(|error| format!("MadiumFileDialogItem.MakeFolder: {error}"))?;
        approve_path(&canonical);
        Ok(Some(display_path(&canonical)))
    })();
    push_string_result(lua_state, result)
}

// Every entry republishes the target's own function object under the alias
// name, so `clonereference == cloneref` and the rest stay identity-equal.
// Targets are resolved in order, so a later entry may alias an earlier one.
const EXTENSION_ALIASES: &[(&str, &str)] = &[
    ("getsignalwhitelist", "__synx_signal_whitelist_raw"),
    ("getsignalarguments", "__synx_signal_arguments_raw"),
    ("isparallel", "__synx_is_parallel_raw"),
    ("getdeletedactors", "__synx_get_deleted_actors_raw"),
    ("setcallbackvalue", "__synx_callback_set_raw"),
    ("getcallbackvalue", "__synx_callback_get_raw"),
    ("getcallbackthread", "__synx_callback_thread_raw"),
    ("can_signal_replicate", "cansignalreplicate"),
    ("get_signal_arguments_info", "getsignalargumentsinfo"),
    ("get_signal_arguments", "getsignalarguments"),
    ("is_parallel", "isparallel"),
    ("checkparallel", "isparallel"),
    ("get_deleted_actors", "getdeletedactors"),
    ("clonereference", "cloneref"),
    ("compareclosures", "comparefunctions"),
    ("comparefunction", "comparefunctions"),
    ("clear_draw_cache", "cleardrawcache"),
    ("create_comm_channel", "createcommchannel"),
    ("get_comm_channel", "getcommchannel"),
    ("gethiddenprop", "gethiddenproperty"),
    ("get_hidden_prop", "gethiddenproperty"),
    ("get_hidden_property", "gethiddenproperty"),
    ("sethiddenprop", "sethiddenproperty"),
    ("set_hidden_prop", "sethiddenproperty"),
    ("set_hidden_property", "sethiddenproperty"),
    ("get_render_property", "getrenderproperty"),
    ("set_render_property", "setrenderproperty"),
    ("isrenderobject", "isrenderobj"),
    ("is_render_obj", "isrenderobj"),
    ("getreferencedby", "getobjectreferences"),
    ("getreferences", "getobjectreferences"),
    ("runfile", "dofile"),
    ("set_stack_hidden", "setstackhidden"),
    ("is_stack_hidden", "isstackhidden"),
    ("iscustomcclosure", "isnewcclosure"),
    ("isexecutorfunction", "isexecutorclosure"),
    ("getfriends", "getconnections"),
    ("get_signal_cons", "getconnections"),
    ("setcallbackmember", "setcallbackvalue"),
    ("set_callback_value", "setcallbackvalue"),
    ("set_callback_member", "setcallbackvalue"),
    ("getcallbackmember", "getcallbackvalue"),
    ("get_callback_value", "getcallbackvalue"),
    ("get_callback_member", "getcallbackvalue"),
    ("get_callback_thread", "getcallbackthread"),
];

fn install_extension_aliases(lua_state: usize) -> i32 {
    for (alias, target) in EXTENSION_ALIASES {
        let Some(value) = support::global_value(lua_state, target) else { return 0; };
        if !support::publish_value(lua_state, alias, &value) { return 0; }
    }
    0
}

unsafe extern "sysv64" fn install_extension_aliases_native(lua_state: usize) -> i32 {
    install_extension_aliases(lua_state)
}

pub fn register() -> Result<(), String> {
    let snapshot = guest::exec::ready_snapshot()?;
    crate::communication::error::clear();
    guest::exec::with_guest_fs(|| unsafe {
        let push: unsafe extern "sysv64" fn(usize, unsafe extern "sysv64" fn(usize) -> i32,
            *const c_char, i32, usize) = std::mem::transmute(snapshot.image_base + PUSH_CCLOSURE_RVA);
        let set: unsafe extern "sysv64" fn(usize, i32, *const c_char) =
            std::mem::transmute(snapshot.image_base + SET_FIELD_RVA);
        for (name, callback) in [
            (c"__synx_file_dialog_raw", file_dialog_raw as unsafe extern "sysv64" fn(usize) -> i32),
            (c"__synx_abs_read_raw", abs_read_raw),
            (c"__synx_abs_write_raw", abs_write_raw),
            (c"__synx_abs_delete_raw", abs_delete_raw),
            (c"__synx_abs_isfile_raw", abs_isfile_raw),
            (c"__synx_abs_isfolder_raw", abs_isfolder_raw),
            (c"__synx_abs_list_raw", abs_list_raw),
            (c"__synx_abs_makefolder_raw", abs_makefolder_raw),
            (c"__synx_report_script_error_raw", report_script_error_raw),
            (c"__synx_console_enabled_raw", console_enabled_raw),
            (c"__synx_install_extension_aliases_raw", install_extension_aliases_native),
        ] {
            push(snapshot.lua_state, callback, name.as_ptr(), 0, 0);
            set(snapshot.lua_state, LUA_GLOBALSINDEX, name.as_ptr());
        }
        Ok(())
    })
}

/// Debug extension forwards installed into `synx` and `debug`.
///
/// Startup stage `extensions_api`; the shared prelude state is in scope.
pub(crate) const PRELUDE_API_SOURCE: &str = r#"do
    local extensions = {
        getupvalue = "getupvalue",
        getconstant = "getconstant",
        getconstants = "getconstants",
        setconstant = "setconstant",
        getproto = "getproto",
        getprotos = "getprotos",
        getstack = "getstack",
        setstack = "setstack",
        getupvalues = "getupvalues",
        setupvalue = "setupvalue",
        getinfo = "getinfo",
    }
    for exposed, native_name in pairs(extensions) do
        local function_ = function(...)
            return synx.native(native_name, ...)
        end
        mark_forwarder(function_)
        synx[exposed] = function_


        pcall(rawset, debug, exposed, function_)
    end
end"#;

#[cfg(test)]
mod tests {
    use super::EXTENSION_ALIASES;
    use std::collections::HashSet;

    #[test]
    fn aliases_are_unique_and_never_shadow_their_target() {
        let mut names = HashSet::new();
        for (alias, target) in EXTENSION_ALIASES {
            assert_ne!(alias, target);
            assert!(!alias.is_empty() && !target.is_empty());
            assert!(names.insert(*alias), "duplicate alias {alias}");
        }
    }

    #[test]
    fn an_alias_that_targets_another_alias_reads_it_after_publication() {
        let mut published: HashSet<&str> = HashSet::new();
        for (alias, target) in EXTENSION_ALIASES {
            if EXTENSION_ALIASES.iter().any(|(other, _)| other == target) {
                assert!(published.contains(target),
                    "alias {alias} reads {target} before it is published");
            }
            published.insert(*alias);
        }
    }
}

/// Former `-- @wrapper extensions.WRAPPER` block, now owned by this module.
pub(crate) const WRAPPER_SOURCE: &str = r#"-- Signal metadata now lives in the signal_info native module; the asserts
-- stay here so the RBXScriptSignal error text is unchanged.
__synx_signal_info_init_raw(__synx_signal_layout_raw)
function cansignalreplicate(signal)
    assert(typeof(signal) == "RBXScriptSignal", "cansignalreplicate expects an RBXScriptSignal")
    return __synx_can_signal_replicate_raw(signal)
end
function getsignalargumentsinfo(signal)
    assert(typeof(signal) == "RBXScriptSignal", "getsignalargumentsinfo expects an RBXScriptSignal")
    return __synx_signal_arguments_info_raw(signal)
end
local extension_env = getgenv()
local extension_raw_getenv = extension_env
local function extension_require(name)
    local value = rawget(extension_raw_getenv, name)
    assert(type(value) == "function", "native extension is unavailable: " .. tostring(name))
    return value
end

------------------------------------------------------------------------
-- simple aliases and small pure-Lua APIs
------------------------------------------------------------------------
GetObjects = function(instance, asset)
    assert(typeof(instance) == "Instance", "GetObjects expects an Instance")
    assert(type(asset) == "string", "GetObjects expects an asset string")
    local service = game:GetService("InsertService")
    local container = service:LoadLocalAsset(asset)
    if type(container) == "string" then error(container, 2) end
    assert(typeof(container) == "Instance", "GetObjects could not load the asset")
    return { container }
end
do
    local previous_getobjects = getobjects
    function getobjects(asset)
        if type(asset) == "number" and asset == asset and asset ~= math.huge
            and asset ~= -math.huge and asset == math.floor(asset) then
            asset = "rbxassetid://" .. string.format("%.0f", asset)
        end
        assert(type(asset) == "string", "getobjects expects an asset string")
        return previous_getobjects(asset)
    end
end
__synx_install_closure_helpers_raw()

------------------------------------------------------------------------
-- callbacks and event members
------------------------------------------------------------------------
__synx_callback_extension_init_raw(__synx_callback_get_base_raw)
__synx_install_extension_aliases_raw()
__synx_install_alias_rows_raw()
------------------------------------------------------------------------
-- actors and LuaStateProxy
------------------------------------------------------------------------
__synx_install_luastate_proxy_raw()

------------------------------------------------------------------------
-- compression
------------------------------------------------------------------------
__synx_install_codec_aliases_raw()

------------------------------------------------------------------------
-- filesystem extras and file dialogs
------------------------------------------------------------------------
------------------------------------------------------------------------
-- HTTP aliases and legacy wrappers
------------------------------------------------------------------------
__synx_install_http_aliases_raw()

------------------------------------------------------------------------
-- saveplace
------------------------------------------------------------------------

            
                                                                        "#;