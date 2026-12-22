//! Signal metadata helpers moved out of the environment prelude: the
//! replication whitelist, identity decoding from the native layout string and
//! the argument descriptions. Validation stays in the Lua wiring so the
//! `RBXScriptSignal` assert keeps its exact text.

use std::arch::asm;
use std::ffi::c_char;
use std::sync::atomic::{AtomicUsize, Ordering};

use guest::layout::{LS_BASE, LS_TOP, TAG_BOOLEAN, TAG_FUNCTION, TAG_NUMBER, TAG_STRING, TAG_TABLE,
    TSTRING_DATA, TSTRING_LEN, TVALUE_STRIDE};
use guest::memory::{plausible_ptr, read_ptr, read_raw, read_u32, write_ptr, write_raw};

const PUSH_CCLOSURE_RVA: usize = 0x236_554f;
const SET_FIELD_RVA: usize = 0x236_4694;
const LUA_GLOBALSINDEX: i32 = -10002;
const MAX_TEXT_BYTES: usize = 1024 * 1024;

/// The signals the executor allows to be replicated, as (parent class, event).
const REPLICATION_WHITELIST: &[(&str, &str)] = &[
    ("Player", "Kill"),
    ("Player", "CharacterAdded"),
    ("Humanoid", "Died"),
    ("Players", "PlayerAdded"),
    ("RunService", "Heartbeat"),
];

static LAYOUT_BACKEND: AtomicUsize = AtomicUsize::new(0);
static IMAGE_BASE: AtomicUsize = AtomicUsize::new(0);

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

fn field<'a>(layout: &'a str, prefix: &str) -> Option<&'a str> {
    let start = layout.find(prefix)? + prefix.len();
    let rest = &layout[start..];
    let end = rest.find('|').unwrap_or(rest.len());
    Some(&rest[..end])
}

/// Splits the native layout text into (class, event).
pub(crate) fn signal_identity(layout: &str) -> (Option<&str>, Option<&str>) {
    (field(layout, "class="), field(layout, "event="))
}

pub(crate) fn can_replicate(layout: &str) -> bool {
    let (class, event) = signal_identity(layout);
    match (class, event) {
        (Some(class), Some(event)) =>
            REPLICATION_WHITELIST.iter().any(|(parent, name)| *parent == class && *name == event),
        _ => false,
    }
}

pub(crate) fn arguments_info(layout: &str) -> Vec<(&'static str, &'static str)> {
    let (class, event) = signal_identity(layout);
    match (class, event) {
        (_, Some("Touched")) => vec![("otherPart", "Instance")],
        (Some("UserInputService"), Some("InputBegan")) =>
            vec![("input", "InputObject"), ("gameProcessedEvent", "bool")],
        (_, Some("ChildAdded")) => vec![("child", "Instance")],
        (_, Some("Destroying")) => Vec::new(),
        _ => Vec::new(),
    }
}

fn argument_cell(lua_state: usize, index: usize) -> Option<usize> {
    let base = read_ptr(lua_state + LS_BASE).filter(|&p| plausible_ptr(p))?;
    let top = read_ptr(lua_state + LS_TOP)?;
    let cell = base.checked_add(index.checked_sub(1)?.checked_mul(TVALUE_STRIDE)?)?;
    (top >= cell + TVALUE_STRIDE).then_some(cell)
}

/// Calls the layout backend with the original argument cell and returns the
/// layout text, or the address to re-raise.
fn call_layout(lua_state: usize, argument: &[u8; TVALUE_STRIDE]) -> Result<Option<String>, usize> {
    let backend = LAYOUT_BACKEND.load(Ordering::Relaxed);
    if backend == 0 { return Ok(None); }
    let Some(base) = read_ptr(lua_state + LS_BASE).filter(|&p| plausible_ptr(p)) else { return Ok(None); };
    if !write_raw(base, argument) || !write_ptr(lua_state + LS_TOP, base + TVALUE_STRIDE) {
        return Ok(None);
    }
    let count = crate::native::newcclosure::yieldable_call(lua_state, backend);
    if count == usize::MAX || count == crate::native::newcclosure::runtime_error_address() {
        return Err(count);
    }
    if count == 0 { return Ok(None); }
    let Some(cell) = read_ptr(lua_state + LS_BASE) else { return Ok(None); };
    if read_u32(cell + 12) != Some(TAG_STRING) { return Ok(None); }
    let Some(string) = read_ptr(cell).filter(|&p| plausible_ptr(p)) else { return Ok(None); };
    let Some(length) = read_u32(string + TSTRING_LEN).map(|length| length as usize) else {
        return Ok(None);
    };
    if length > MAX_TEXT_BYTES { return Ok(None); }
    let mut bytes = vec![0u8; length];
    if length > 0 && !read_raw(string + TSTRING_DATA, &mut bytes) { return Ok(None); }
    Ok(String::from_utf8(bytes).ok())
}

fn push_cell(lua_state: usize, cell: &[u8; TVALUE_STRIDE]) -> bool {
    let Some(top) = read_ptr(lua_state + LS_TOP).filter(|&p| plausible_ptr(p)) else { return false; };
    write_raw(top, cell) && write_ptr(lua_state + LS_TOP, top + TVALUE_STRIDE)
}

fn push_boolean(lua_state: usize, value: bool) -> i32 {
    let mut cell = [0u8; TVALUE_STRIDE];
    cell[0] = value as u8;
    cell[12..16].copy_from_slice(&TAG_BOOLEAN.to_le_bytes());
    if push_cell(lua_state, &cell) { 1 } else { 0 }
}

fn number_cell(value: f64) -> [u8; TVALUE_STRIDE] {
    let mut cell = [0u8; TVALUE_STRIDE];
    cell[..8].copy_from_slice(&value.to_bits().to_le_bytes());
    cell[12..16].copy_from_slice(&TAG_NUMBER.to_le_bytes());
    cell
}

/// Builds `{ { Name = ..., Type = ... }, ... }` on the stack.
unsafe fn push_pairs_table(lua_state: usize, entries: &[(&str, &str)], first_key: &str,
    second_key: &str) -> i32 {
    let image = IMAGE_BASE.load(Ordering::Relaxed);
    if image == 0 { return 0; }
    type Create = unsafe extern "sysv64" fn(usize, i32, i32);
    type Set = unsafe extern "sysv64" fn(usize, *const u8, *const u8, *const u8);
    let create: Create = std::mem::transmute(image + CREATE_TABLE_RVA);
    let set: Set = std::mem::transmute(image + SET_TABLE_RVA);
    guest::exec::with_guest_fs(|| create(lua_state, entries.len() as i32, 0));
    let Some(outer_top) = read_ptr(lua_state + LS_TOP) else { return 0; };
    let outer = outer_top - TVALUE_STRIDE;
    if read_u32(outer + 12) != Some(TAG_TABLE) { return 0; }
    for (index, (name, kind)) in entries.iter().enumerate() {
        guest::exec::with_guest_fs(|| create(lua_state, 0, 2));
        let Some(top) = read_ptr(lua_state + LS_TOP) else { return 0; };
        let entry = top - TVALUE_STRIDE;
        if read_u32(entry + 12) != Some(TAG_TABLE) { return 0; }
        for (key, value) in [(first_key, *name), (second_key, *kind)] {
            if !push_field(lua_state, set, entry, key, value) { return 0; }
        }
        let key = number_cell((index + 1) as f64);
        guest::exec::with_guest_fs(|| set(lua_state, outer as *const u8, key.as_ptr(),
            entry as *const u8));
        if !write_ptr(lua_state + LS_TOP, entry) { return 0; }
    }
    1
}

unsafe fn push_field(lua_state: usize, set: unsafe extern "sysv64" fn(usize, *const u8, *const u8, *const u8),
    table: usize, key: &str, value: &str) -> bool {
    if crate::native::fs::push_bytes(lua_state, key.as_bytes()) != 1 { return false; }
    let Some(key_slot) = read_ptr(lua_state + LS_TOP).map(|top| top - TVALUE_STRIDE) else {
        return false;
    };
    if crate::native::fs::push_bytes(lua_state, value.as_bytes()) != 1 { return false; }
    let Some(value_slot) = read_ptr(lua_state + LS_TOP).map(|top| top - TVALUE_STRIDE) else {
        return false;
    };
    let restored = write_ptr(lua_state + LS_TOP, key_slot);
    guest::exec::with_guest_fs(|| set(lua_state, table as *const u8, key_slot as *const u8,
        value_slot as *const u8));
    restored
}

unsafe extern "sysv64" fn signal_info_init_raw(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let Some(cell) = argument_cell(lua_state, 1) else { return 0; };
    if read_u32(cell + 12) != Some(TAG_FUNCTION) { return 0; }
    let Some(backend) = read_ptr(cell).filter(|&p| plausible_ptr(p)) else { return 0; };
    LAYOUT_BACKEND.store(backend, Ordering::Release);
    0
}

unsafe extern "sysv64" fn can_signal_replicate_raw(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let Some(cell) = argument_cell(lua_state, 1) else { return 0; };
    let mut argument = [0u8; TVALUE_STRIDE];
    if !read_raw(cell, &mut argument) { return 0; }
    match call_layout(lua_state, &argument) {
        Ok(Some(layout)) => push_boolean(lua_state, can_replicate(&layout)),
        Ok(None) => push_boolean(lua_state, false),
        Err(address) => address as i32,
    }
}

unsafe extern "sysv64" fn signal_arguments_info_raw(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let Some(cell) = argument_cell(lua_state, 1) else { return 0; };
    let mut argument = [0u8; TVALUE_STRIDE];
    if !read_raw(cell, &mut argument) { return 0; }
    match call_layout(lua_state, &argument) {
        Ok(layout) => push_pairs_table(lua_state,
            &arguments_info(layout.as_deref().unwrap_or("")), "Name", "Type"),
        Err(_) => 0,
    }
}

unsafe extern "sysv64" fn signal_arguments_raw(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let Some(cell) = argument_cell(lua_state, 1) else { return 0; };
    let mut argument = [0u8; TVALUE_STRIDE];
    if !read_raw(cell, &mut argument) { return 0; }
    let Ok(layout) = call_layout(lua_state, &argument) else { return 0; };
    let info = arguments_info(layout.as_deref().unwrap_or(""));
    let image = IMAGE_BASE.load(Ordering::Relaxed);
    if image == 0 { return 0; }
    type Create = unsafe extern "sysv64" fn(usize, i32, i32);
    type Set = unsafe extern "sysv64" fn(usize, *const u8, *const u8, *const u8);
    let create: Create = std::mem::transmute(image + CREATE_TABLE_RVA);
    let set: Set = std::mem::transmute(image + SET_TABLE_RVA);
    guest::exec::with_guest_fs(|| create(lua_state, info.len() as i32, 0));
    let Some(top) = read_ptr(lua_state + LS_TOP) else { return 0; };
    let outer = top - TVALUE_STRIDE;
    for (index, (_, kind)) in info.iter().enumerate() {
        if crate::native::fs::push_bytes(lua_state, kind.as_bytes()) != 1 { return 0; }
        let Some(value) = read_ptr(lua_state + LS_TOP).map(|top| top - TVALUE_STRIDE) else {
            return 0;
        };
        let key = number_cell((index + 1) as f64);
        guest::exec::with_guest_fs(|| set(lua_state, outer as *const u8, key.as_ptr(),
            value as *const u8));
        if !write_ptr(lua_state + LS_TOP, value) { return 0; }
    }
    1
}

unsafe extern "sysv64" fn signal_whitelist_raw(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let entries: Vec<(&str, &str)> = REPLICATION_WHITELIST.to_vec();
    push_pairs_table(lua_state, &entries, "Parent", "Event")
}

const CREATE_TABLE_RVA: usize = 0x236_5184;
const SET_TABLE_RVA: usize = 0x236_4756;

unsafe extern "sysv64" fn is_parallel_raw(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    push_boolean(lua_state, false)
}

unsafe extern "sysv64" fn get_deleted_actors_raw(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let image = IMAGE_BASE.load(Ordering::Relaxed);
    if image == 0 { return 0; }
    type Create = unsafe extern "sysv64" fn(usize, i32, i32);
    let create: Create = std::mem::transmute(image + CREATE_TABLE_RVA);
    guest::exec::with_guest_fs(|| create(lua_state, 0, 0));
    1
}

pub fn register() -> Result<(), String> {
    let snapshot = guest::exec::ready_snapshot()?;
    IMAGE_BASE.store(snapshot.image_base, Ordering::Release);
    guest::exec::with_guest_fs(|| unsafe {
        let push: unsafe extern "sysv64" fn(usize, unsafe extern "sysv64" fn(usize) -> i32,
            *const c_char, i32, usize) = std::mem::transmute(snapshot.image_base + PUSH_CCLOSURE_RVA);
        let set: unsafe extern "sysv64" fn(usize, i32, *const c_char) =
            std::mem::transmute(snapshot.image_base + SET_FIELD_RVA);
        for (name, callback) in [
            (c"__synx_signal_info_init_raw", signal_info_init_raw as unsafe extern "sysv64" fn(usize) -> i32),
            (c"__synx_can_signal_replicate_raw", can_signal_replicate_raw),
            (c"__synx_signal_arguments_info_raw", signal_arguments_info_raw),
            (c"__synx_signal_arguments_raw", signal_arguments_raw),
            (c"__synx_signal_whitelist_raw", signal_whitelist_raw),
            (c"__synx_is_parallel_raw", is_parallel_raw),
            (c"__synx_get_deleted_actors_raw", get_deleted_actors_raw),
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

    #[test]
    fn identity_reads_class_and_event() {
        assert_eq!(signal_identity("class=Player|event=Kill|kind=1"),
            (Some("Player"), Some("Kill")));
        assert_eq!(signal_identity("class=RunService|event=Heartbeat"),
            (Some("RunService"), Some("Heartbeat")));
        assert_eq!(signal_identity("event=Touched"), (None, Some("Touched")));
        assert_eq!(signal_identity("class=Player"), (Some("Player"), None));
        assert_eq!(signal_identity(""), (None, None));
        assert_eq!(signal_identity("garbage"), (None, None));
    }

    #[test]
    fn replication_follows_the_whitelist() {
        assert!(can_replicate("class=Player|event=Kill"));
        assert!(can_replicate("class=RunService|event=Heartbeat"));
        assert!(!can_replicate("class=Player|event=Chatted"));
        assert!(!can_replicate("class=Workspace|event=Heartbeat"));
        assert!(!can_replicate("class=Player"));
        assert!(!can_replicate(""));
    }

    #[test]
    fn argument_descriptions_match_the_lua_branches() {
        assert_eq!(arguments_info("class=BasePart|event=Touched"),
            vec![("otherPart", "Instance")]);
        assert_eq!(arguments_info("class=UserInputService|event=InputBegan"),
            vec![("input", "InputObject"), ("gameProcessedEvent", "bool")]);
        assert_eq!(arguments_info("class=Instance|event=ChildAdded"),
            vec![("child", "Instance")]);
        assert!(arguments_info("class=Instance|event=Destroying").is_empty());
        assert!(arguments_info("class=Instance|event=Changed").is_empty());
        assert!(arguments_info("").is_empty());
    }

    #[test]
    fn whitelist_entries_are_copied_not_shared() {
        let first = REPLICATION_WHITELIST.to_vec();
        let second = REPLICATION_WHITELIST.to_vec();
        assert_eq!(first, second);
        assert_eq!(first.len(), 5);
        assert!(first.contains(&("Humanoid", "Died")));
    }
}
