//! Shared Lua stack, table and call plumbing for the native wrapper ports.
//!
//! Adoption is incremental: wrapper ports move onto these helpers one at a
//! time, so some of them are still unused until the next port lands.
#![allow(dead_code)]

use std::ffi::{c_char, CStr};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

use guest::abi::ThunkPage;
use guest::layout::{LS_BASE, LS_GLOBALS, LS_NAMECALL, LS_STACK_LAST, LS_TOP, TAG_BOOLEAN, TAG_FUNCTION,
    TAG_NIL, TAG_NUMBER, TAG_STRING, TAG_TABLE, TSTRING_DATA, TSTRING_LEN, TVALUE_STRIDE};
use guest::memory::{plausible_ptr, read_ptr, read_raw, read_u8, read_u32, write_ptr, write_raw};

pub(crate) const PUSH_CCLOSURE_RVA: usize = 0x236_554f;
pub(crate) const SET_FIELD_RVA: usize = 0x236_4694;
pub(crate) const CREATE_TABLE_RVA: usize = 0x236_5184;
pub(crate) const SET_TABLE_RVA: usize = 0x236_4756;
pub(crate) const SET_METATABLE_RVA: usize = 0x236_5e24;
pub(crate) const LUA_GLOBALSINDEX: i32 = -10002;
pub(crate) const ERROR_SENTINEL: i32 = -2;
pub(crate) const TAG_MASK: u32 = 0x0f;
pub(crate) const MAX_TEXT_BYTES: usize = 1024 * 1024;
pub(crate) const MAX_FIELD_KEY_LEN: usize = 64;
pub(crate) const MAX_NODE_SCAN: usize = 1 << 18;
pub(crate) const MAX_GLOBAL_CHAIN: usize = 8;
pub(crate) const TABLE_LSIZENODE_OFFSET: usize = 4;
pub(crate) const TABLE_NODE_OFFSET: usize = 0x10;
pub(crate) const TABLE_ARRAY_COUNT_OFFSET: usize = 0x08;
pub(crate) const TABLE_ARRAY_POINTER_OFFSET: usize = 0x18;
pub(crate) const TABLE_METATABLE_OFFSET: usize = 0x28;
pub(crate) const TABLE_NODE_STRIDE: usize = 0x20;
pub(crate) const NODE_VALUE_TAG_OFFSET: usize = 0x0c;
pub(crate) const NODE_KEY_PTR_OFFSET: usize = 0x10;
pub(crate) const NODE_KEY_TAG_OFFSET: usize = 0x1c;

pub(crate) type Cell = [u8; TVALUE_STRIDE];

static IMAGE_BASE: AtomicUsize = AtomicUsize::new(0);
static EXECUTOR_GLOBALS: AtomicUsize = AtomicUsize::new(0);
static KEEPALIVE: AtomicUsize = AtomicUsize::new(0);
static NEXT_KEEPALIVE_KEY: AtomicU64 = AtomicU64::new(1);

/// Records the image and executor table once per session for this module set.
pub(crate) fn install(image: usize, lua_state: usize) -> Result<(), String> {
    IMAGE_BASE.store(image, Ordering::Release);
    let globals = read_ptr(lua_state + LS_GLOBALS).filter(|&p| is_table_object(p))
        .ok_or("executor globals are unavailable")?;
    EXECUTOR_GLOBALS.store(globals, Ordering::Release);
    if KEEPALIVE.load(Ordering::Acquire) == 0 {
        let table = create_table(lua_state, 0, 8).ok_or("keepalive table is unavailable")?;
        guest::exec::with_guest_fs(|| unsafe {
            let set: unsafe extern "sysv64" fn(usize, i32, *const c_char) =
                std::mem::transmute(image + SET_FIELD_RVA);
            set(lua_state, LUA_GLOBALSINDEX, c"__synx_native_keepalive".as_ptr());
        });
        KEEPALIVE.store(table, Ordering::Release);
    }
    Ok(())
}

pub(crate) fn image() -> usize { IMAGE_BASE.load(Ordering::Acquire) }

pub(crate) fn executor_globals() -> Option<usize> {
    Some(EXECUTOR_GLOBALS.load(Ordering::Acquire)).filter(|&table| table != 0)
}

pub(crate) fn cell_tag(cell: &Cell) -> u32 {
    u32::from_le_bytes(cell[12..16].try_into().unwrap()) & TAG_MASK
}

pub(crate) fn cell_address(cell: &Cell) -> usize {
    usize::from_le_bytes(cell[..8].try_into().unwrap())
}

pub(crate) fn cell_from(value: usize, tag: u32) -> Cell {
    let mut cell = [0u8; TVALUE_STRIDE];
    cell[..8].copy_from_slice(&value.to_le_bytes());
    cell[12..16].copy_from_slice(&tag.to_le_bytes());
    cell
}

pub(crate) fn function_cell(value: usize) -> Cell { cell_from(value, TAG_FUNCTION) }
pub(crate) fn table_cell(value: usize) -> Cell { cell_from(value, TAG_TABLE) }
pub(crate) fn boolean_cell(value: bool) -> Cell {
    let mut cell = [0u8; TVALUE_STRIDE];
    cell[0] = value as u8;
    cell[12..16].copy_from_slice(&TAG_BOOLEAN.to_le_bytes());
    cell
}
pub(crate) fn number_cell(value: f64) -> Cell {
    let mut cell = [0u8; TVALUE_STRIDE];
    cell[..8].copy_from_slice(&value.to_bits().to_le_bytes());
    cell[12..16].copy_from_slice(&TAG_NUMBER.to_le_bytes());
    cell
}
pub(crate) fn nil_cell() -> Cell { cell_from(0, TAG_NIL) }

pub(crate) fn read_cell(address: usize) -> Option<Cell> {
    let mut cell = [0u8; TVALUE_STRIDE];
    read_raw(address, &mut cell).then_some(cell)
}

pub(crate) fn string_value(cell: &Cell) -> Option<String> {
    if cell_tag(cell) != TAG_STRING { return None; }
    let string = cell_address(cell);
    if !plausible_ptr(string) || read_u8(string + 1) != Some(TAG_STRING as u8) { return None; }
    let length = read_u32(string + TSTRING_LEN)? as usize;
    if length > MAX_TEXT_BYTES { return None; }
    let mut bytes = vec![0u8; length];
    if length > 0 && !read_raw(string + TSTRING_DATA, &mut bytes) { return None; }
    String::from_utf8(bytes).ok()
}

pub(crate) fn is_table_object(pointer: usize) -> bool {
    plausible_ptr(pointer) && read_u8(pointer + 1) == Some(TAG_TABLE as u8)
}

pub(crate) fn lookup_object_field(table: usize, key_ptr: usize, key_tag: u32) -> Option<(usize, u32)> {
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

pub(crate) fn lookup_string_field(table: usize, key: &str) -> Option<(usize, u32)> {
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
        if &bytes[..length] != key.as_bytes() { continue; }
        return Some((read_ptr(entry).unwrap_or(0), read_u32(entry + NODE_VALUE_TAG_OFFSET)?));
    }
    None
}

pub(crate) fn lookup_number_field(table: usize, index: usize) -> Option<(usize, u32)> {
    if index == 0 || !is_table_object(table) { return None; }
    let count = read_u32(table + TABLE_ARRAY_COUNT_OFFSET).unwrap_or(0) as usize;
    if index <= count {
        let array = read_ptr(table + TABLE_ARRAY_POINTER_OFFSET).filter(|&p| plausible_ptr(p))?;
        let slot = array.checked_add((index - 1).checked_mul(TVALUE_STRIDE)?)?;
        let mut cell = [0u8; TVALUE_STRIDE];
        if !read_raw(slot, &mut cell) || cell_tag(&cell) == TAG_NIL { return None; }
        return Some((cell_address(&cell), u32::from_le_bytes(cell[12..16].try_into().unwrap())));
    }
    lookup_object_field(table, (index as f64).to_bits() as usize, TAG_NUMBER)
}

/// One `next(table, key)` step, so callers can walk a live table without
/// exposing its internal nodes.
pub(crate) fn next_entry(lua_state: usize, table: usize, key: &Cell)
    -> Result<Option<(Cell, Cell)>, usize> {
    let Some(next) = global_function(lua_state, "next") else { return Ok(None); };
    let count = call_lua(lua_state, next, &[table_cell(table), *key])?;
    if count == 0 { return Ok(None); }
    let Some(key) = result_cell(lua_state, 0).filter(|cell| cell_tag(cell) != TAG_NIL)
        else { return Ok(None); };
    let value = result_cell(lua_state, 1).unwrap_or_else(nil_cell);
    Ok(Some((key, value)))
}

pub(crate) fn global_value(lua_state: usize, name: &str) -> Option<Cell> {
    let globals = match EXECUTOR_GLOBALS.load(Ordering::Acquire) {
        0 => read_ptr(lua_state + LS_GLOBALS)?,
        saved => saved,
    };
    table_global_value(globals, name)
}

/// Resolves `name` the way a chunk global read does: the per-script view
/// first, then the shared executor table.
pub(crate) fn script_global_value(lua_state: usize, name: &str) -> Option<Cell> {
    let script = guest::env_native::script_environment();
    if script != 0 {
        if let Some(value) = table_global_value(script, name) { return Some(value); }
    }
    global_value(lua_state, name)
}

pub(crate) fn script_global_function(lua_state: usize, name: &str) -> Option<usize> {
    script_global_value(lua_state, name)
        .filter(|cell| cell_tag(cell) == TAG_FUNCTION)
        .map(|cell| cell_address(&cell))
}

/// Resolves `name` from `table` through its `__index` table chain, the way a
/// Lua global read resolves from a chunk environment.
pub(crate) fn table_global_value(table: usize, name: &str) -> Option<Cell> {
    if !is_table_object(table) { return None; }
    let mut table = table;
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

pub(crate) fn global_function(lua_state: usize, name: &str) -> Option<usize> {
    global_value(lua_state, name).filter(|cell| cell_tag(cell) == TAG_FUNCTION)
        .map(|cell| cell_address(&cell))
}

pub(crate) fn global_table(lua_state: usize, name: &str) -> Option<usize> {
    global_value(lua_state, name)
        .filter(|cell| cell_tag(cell) == TAG_TABLE && is_table_object(cell_address(cell)))
        .map(|cell| cell_address(&cell))
}

pub(crate) fn table_field_function(table: usize, name: &str) -> Option<usize> {
    lookup_string_field(table, name).filter(|(_, tag)| tag & TAG_MASK == TAG_FUNCTION)
        .map(|(value, _)| value)
}

pub(crate) fn create_table(lua_state: usize, array: i32, hash: i32) -> Option<usize> {
    let image = IMAGE_BASE.load(Ordering::Acquire);
    if image == 0 { return None; }
    type Create = unsafe extern "sysv64" fn(usize, i32, i32);
    let create: Create = unsafe { std::mem::transmute(image + CREATE_TABLE_RVA) };
    guest::exec::with_guest_fs(|| unsafe { create(lua_state, array, hash); });
    read_ptr(lua_state + LS_TOP)
        .and_then(|top| top.checked_sub(TVALUE_STRIDE))
        .and_then(read_ptr)
}

pub(crate) fn set_table_value(lua_state: usize, table: &Cell, key: &Cell, value: &Cell) -> bool {
    let image = IMAGE_BASE.load(Ordering::Acquire);
    if image == 0 { return false; }
    type Set = unsafe extern "sysv64" fn(usize, *const u8, *const u8, *const u8);
    let set: Set = unsafe { std::mem::transmute(image + SET_TABLE_RVA) };
    guest::exec::with_guest_fs(|| unsafe {
        set(lua_state, table.as_ptr(), key.as_ptr(), value.as_ptr());
    });
    true
}

pub(crate) fn push_cell(lua_state: usize, cell: &Cell) -> bool {
    let Some(top) = read_ptr(lua_state + LS_TOP).filter(|&p| plausible_ptr(p)) else { return false; };
    let Some(last) = read_ptr(lua_state + LS_STACK_LAST) else { return false; };
    if top.checked_add(TVALUE_STRIDE).is_none_or(|next| next > last) { return false; }
    write_raw(top, cell) && write_ptr(lua_state + LS_TOP, top + TVALUE_STRIDE)
}

pub(crate) fn push_text(lua_state: usize, text: &str) -> Option<Cell> {
    let top = read_ptr(lua_state + LS_TOP).filter(|&p| plausible_ptr(p))?;
    if crate::native::fs::push_bytes(lua_state, text.as_bytes()) != 1 { return None; }
    read_cell(top)
}

pub(crate) fn push_boolean(lua_state: usize, value: bool) -> i32 {
    if push_cell(lua_state, &boolean_cell(value)) { 1 } else { 0 }
}

pub(crate) fn push_number(lua_state: usize, value: f64) -> i32 {
    if push_cell(lua_state, &number_cell(value)) { 1 } else { 0 }
}

pub(crate) fn push_nil(lua_state: usize) -> i32 {
    if push_cell(lua_state, &nil_cell()) { 1 } else { 0 }
}

/// Creates a table with the requested weak mode, as
/// `setmetatable({}, {__mode=mode})`.
pub(crate) fn create_weak_table(lua_state: usize, mode: &str) -> Option<usize> {
    let image = IMAGE_BASE.load(Ordering::Acquire);
    if image == 0 { return None; }
    type Create = unsafe extern "sysv64" fn(usize, i32, i32);
    type SetField = unsafe extern "sysv64" fn(usize, i32, *const c_char);
    type SetMetatable = unsafe extern "sysv64" fn(usize, i32) -> i32;
    let create: Create = unsafe { std::mem::transmute(image + CREATE_TABLE_RVA) };
    let set_field: SetField = unsafe { std::mem::transmute(image + SET_FIELD_RVA) };
    let set_metatable: SetMetatable = unsafe { std::mem::transmute(image + SET_METATABLE_RVA) };
    let top = read_ptr(lua_state + LS_TOP)?;
    let built = (|| -> Option<()> {
        guest::exec::with_guest_fs(|| unsafe {
            create(lua_state, 0, 0);
            create(lua_state, 0, 0);
        });
        if crate::native::fs::push_bytes(lua_state, mode.as_bytes()) != 1 { return None; }
        guest::exec::with_guest_fs(|| unsafe {
            set_field(lua_state, -2, c"__mode".as_ptr());
            set_metatable(lua_state, -2);
        });
        Some(())
    })();
    let _ = write_ptr(lua_state + LS_TOP, top);
    built.and(read_ptr(top).filter(|&p| is_table_object(p)))
}

pub(crate) fn create_weak_key_table(lua_state: usize) -> Option<usize> {
    create_weak_table(lua_state, "k")
}

pub(crate) fn set_metatable(lua_state: usize, object: &Cell, metatable: &Cell) -> bool {
    let image = IMAGE_BASE.load(Ordering::Acquire);
    if image == 0 { return false; }
    type SetMetatable = unsafe extern "sysv64" fn(usize, i32) -> i32;
    let set: SetMetatable = unsafe { std::mem::transmute(image + SET_METATABLE_RVA) };
    let Some(top) = read_ptr(lua_state + LS_TOP) else { return false; };
    if !write_raw(top, object) || !write_raw(top + TVALUE_STRIDE, metatable)
        || !write_ptr(lua_state + LS_TOP, top + 2 * TVALUE_STRIDE) { return false; }
    guest::exec::with_guest_fs(|| unsafe { set(lua_state, -2); });
    let _ = write_ptr(lua_state + LS_TOP, top);
    true
}

pub(crate) fn current_closure(lua_state: usize) -> Option<usize> {
    let call_info = read_ptr(lua_state + guest::layout::LS_CALL_INFO)?;
    let slot = read_ptr(call_info + 0x10).filter(|&p| guest::memory::plausible_ptr(p))?;
    let stack = read_ptr(lua_state + guest::layout::LS_STACK)?;
    let top = read_ptr(lua_state + guest::layout::LS_TOP)?;
    if slot < stack || slot >= top || (slot - stack) % TVALUE_STRIDE != 0 { return None; }
    if read_u32(slot + 12)? != 7 { return None; }
    read_ptr(slot).filter(|&p| guest::memory::plausible_ptr(p))
}

pub(crate) fn upvalue(closure: usize, index: usize) -> Option<Cell> {
    read_cell(closure.checked_add(0x30)?.checked_add(index.checked_mul(TVALUE_STRIDE)?)?)
}

pub(crate) fn set_field_value(lua_state: usize, table: usize, name: &str,
    value: &Cell) -> bool {
    let Some(top) = read_ptr(lua_state + LS_TOP) else { return false; };
    let Some(key) = push_text(lua_state, name) else { return false; };
    let ok = set_table_value(lua_state, &table_cell(table), &key, value);
    let _ = write_ptr(lua_state + LS_TOP, top);
    ok
}

pub(crate) fn publish_value(lua_state: usize, name: &str, value: &Cell) -> bool {
    let Ok(cname) = std::ffi::CString::new(name) else { return false; };
    let image = IMAGE_BASE.load(Ordering::Acquire);
    if image == 0 || !push_cell(lua_state, value) { return false; }
    let set: unsafe extern "sysv64" fn(usize, i32, *const c_char) =
        unsafe { std::mem::transmute(image + SET_FIELD_RVA) };
    guest::exec::with_guest_fs(|| unsafe {
        set(lua_state, LUA_GLOBALSINDEX, cname.as_ptr());
    });
    true
}

pub(crate) fn publish_function(lua_state: usize, name: &str, function: usize) -> bool {
    let Ok(cname) = std::ffi::CString::new(name) else { return false; };
    let image = IMAGE_BASE.load(Ordering::Acquire);
    if image == 0 || !push_cell(lua_state, &function_cell(function)) { return false; }
    let set: unsafe extern "sysv64" fn(usize, i32, *const c_char) =
        unsafe { std::mem::transmute(image + SET_FIELD_RVA) };
    guest::exec::with_guest_fs(|| unsafe {
        set(lua_state, LUA_GLOBALSINDEX, cname.as_ptr());
    });
    true
}

pub(crate) fn argument_cell(lua_state: usize, index: usize) -> Option<Cell> {
    let base = read_ptr(lua_state + LS_BASE).filter(|&p| plausible_ptr(p))?;
    let top = read_ptr(lua_state + LS_TOP)?;
    let slot = base.checked_add(index.checked_sub(1)?.checked_mul(TVALUE_STRIDE)?)?;
    if slot >= top { return None; }
    read_cell(slot)
}

pub(crate) fn argument_count(lua_state: usize) -> Option<usize> {
    let base = read_ptr(lua_state + LS_BASE).filter(|&p| plausible_ptr(p))?;
    let top = read_ptr(lua_state + LS_TOP)?;
    if top < base || (top - base) % TVALUE_STRIDE != 0 { return None; }
    Some((top - base) / TVALUE_STRIDE)
}

pub(crate) fn result_cell(lua_state: usize, index: usize) -> Option<Cell> {
    let base = read_ptr(lua_state + LS_BASE)?;
    read_cell(base + index * TVALUE_STRIDE)
}

pub(crate) fn result_boolean(lua_state: usize, index: usize) -> bool {
    result_cell(lua_state, index).is_some_and(|cell| cell_tag(&cell) == TAG_BOOLEAN && cell[0] != 0)
}

/// Calls `closure` with `arguments`, leaving the results at the frame base.
pub(crate) fn call_lua(lua_state: usize, closure: usize,
    arguments: &[Cell]) -> Result<usize, usize> {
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

/// Converts an inner result into the C return value the error thunk expects.
pub(crate) fn finish(result: Result<usize, usize>) -> i32 {
    match result {
        Ok(count) => count.min(i32::MAX as usize) as i32,
        Err(address) if address == usize::MAX => -1,
        Err(_) => ERROR_SENTINEL,
    }
}

/// Pushes `message` and returns the sentinel that re-raises it.
pub(crate) fn fail(lua_state: usize, message: &str) -> i32 {
    let _ = push_text(lua_state, message);
    ERROR_SENTINEL
}

/// Emits error-aware C closures over a single thunk page.
pub(crate) struct Callbacks {
    page: ThunkPage,
    error_target: usize,
}

impl Callbacks {
    pub(crate) fn new() -> Option<Self> {
        let error_target = crate::native::newcclosure::runtime_error_address();
        if error_target == 0 { return None; }
        Some(Self { page: ThunkPage::new()?, error_target })
    }

    pub(crate) fn thunk(&mut self, inner: unsafe extern "sysv64" fn(usize) -> i32)
        -> Option<usize> {
        self.page.callback_with_error(inner as *const () as usize,
            self.error_target, ERROR_SENTINEL)
    }

    pub(crate) fn closure(&mut self, lua_state: usize, name: &CStr,
        inner: unsafe extern "sysv64" fn(usize) -> i32, upvalues: &[Cell]) -> Option<usize> {
        let thunk = self.thunk(inner)?;
        push_closure(lua_state, thunk, name, upvalues)
    }

    pub(crate) fn publish(&mut self, lua_state: usize, name: &str,
        inner: unsafe extern "sysv64" fn(usize) -> i32) -> Option<usize> {
        let cname = std::ffi::CString::new(name).ok()?;
        let closure = self.closure(lua_state, &cname, inner, &[])?;
        let set: unsafe extern "sysv64" fn(usize, i32, *const c_char) = unsafe {
            std::mem::transmute(IMAGE_BASE.load(Ordering::Acquire) + SET_FIELD_RVA)
        };
        guest::exec::with_guest_fs(|| unsafe {
            set(lua_state, LUA_GLOBALSINDEX, cname.as_ptr());
        });
        Some(closure)
    }
}

/// Pushes a C closure over `upvalues` using an already-emitted thunk.
pub(crate) fn push_closure(lua_state: usize, thunk: usize, name: &CStr,
    upvalues: &[Cell]) -> Option<usize> {
    let image = IMAGE_BASE.load(Ordering::Acquire);
    let continuation = crate::native::newcclosure::yieldable_continuation();
    if image == 0 || continuation == 0 { return None; }
    let slot = read_ptr(lua_state + LS_TOP).filter(|&p| plausible_ptr(p))?;
    let last = read_ptr(lua_state + LS_STACK_LAST)?;
    let mut top = slot;
    for cell in upvalues {
        if top.checked_add(TVALUE_STRIDE).is_none_or(|next| next > last) { return None; }
        if !write_raw(top, cell) || !write_ptr(lua_state + LS_TOP, top + TVALUE_STRIDE) {
            return None;
        }
        top += TVALUE_STRIDE;
    }
    let callback: unsafe extern "sysv64" fn(usize) -> i32 = unsafe { std::mem::transmute(thunk) };
    guest::exec::with_guest_fs(|| unsafe {
        let push: unsafe extern "sysv64" fn(usize,
            unsafe extern "sysv64" fn(usize) -> i32, *const c_char, i32, usize) =
            std::mem::transmute(image + PUSH_CCLOSURE_RVA);
        push(lua_state, callback, name.as_ptr(), upvalues.len() as i32, continuation);
    });
    read_ptr(slot).filter(|&p| plausible_ptr(p))
}

/// Roots a value under a fresh keepalive key, returned for later release.
pub(crate) fn keep(lua_state: usize, cell: &Cell) -> Option<u64> {
    let table = KEEPALIVE.load(Ordering::Acquire);
    if table == 0 { return None; }
    let key = NEXT_KEEPALIVE_KEY.fetch_add(1, Ordering::Relaxed);
    set_table_value(lua_state, &table_cell(table), &number_cell(key as f64), cell)
        .then_some(key)
}

pub(crate) fn kept(key: u64) -> Option<Cell> {
    let table = KEEPALIVE.load(Ordering::Acquire);
    if table == 0 { return None; }
    lookup_number_field(table, key as usize).map(|(value, tag)| cell_from(value, tag))
}

pub(crate) fn release(lua_state: usize, key: u64) -> bool {
    let table = KEEPALIVE.load(Ordering::Acquire);
    if table == 0 { return false; }
    set_table_value(lua_state, &table_cell(table), &number_cell(key as f64), &nil_cell())
}

/// Roots a value for the rest of the session.
pub(crate) fn root(lua_state: usize, cell: &Cell) -> bool {
    let table = KEEPALIVE.load(Ordering::Acquire);
    if table == 0 { return false; }
    let key = NEXT_KEEPALIVE_KEY.fetch_add(1, Ordering::Relaxed);
    set_table_value(lua_state, &table_cell(table), &number_cell(key as f64), cell)
}

/// Roots a value in the shared keepalive table for the length of a native call.
pub(crate) struct Keep {
    lua_state: usize,
    key: u64,
    table: usize,
}

impl Keep {
    pub(crate) fn store(lua_state: usize, cell: &Cell) -> Option<Self> {
        let table = KEEPALIVE.load(Ordering::Acquire);
        if table == 0 { return None; }
        let key = NEXT_KEEPALIVE_KEY.fetch_add(1, Ordering::Relaxed);
        if !set_table_value(lua_state, &table_cell(table), &number_cell(key as f64), cell) {
            return None;
        }
        Some(Self { lua_state, key, table })
    }

    pub(crate) fn get(&self) -> Option<Cell> {
        lookup_number_field(self.table, self.key as usize)
            .map(|(value, tag)| cell_from(value, tag))
    }
}

impl Drop for Keep {
    fn drop(&mut self) {
        set_table_value(self.lua_state, &table_cell(self.table),
            &number_cell(self.key as f64), &nil_cell());
    }
}

pub(crate) fn truthy(cell: Option<Cell>) -> bool {
    cell.is_some_and(|cell| {
        let tag = cell_tag(&cell);
        tag != TAG_NIL && !(tag == TAG_BOOLEAN && cell[0] == 0)
    })
}

fn index_metatable(lua_state: usize, object: &Cell, metatable: usize, name: &str)
    -> Result<Option<Cell>, usize> {
    match lookup_string_field(metatable, "__index") {
        Some((value, tag)) if tag & TAG_MASK == TAG_FUNCTION => {
            let Some(name_cell) = push_text(lua_state, name) else { return Ok(None); };
            let count = call_lua(lua_state, value, &[*object, name_cell])?;
            Ok((count >= 1).then(|| result_cell(lua_state, 0)).flatten())
        }
        Some((value, tag)) if tag & TAG_MASK == TAG_TABLE =>
            Ok(lookup_string_field(value, name).map(|(value, tag)| cell_from(value, tag))),
        _ => Ok(None),
    }
}

/// Normal field read, following a table's `__index` and a userdata metatable.
pub(crate) fn index_object(lua_state: usize, object: &Cell, name: &str)
    -> Result<Option<Cell>, usize> {
    let tag = cell_tag(object);
    let pointer = cell_address(object);
    if tag == TAG_TABLE && is_table_object(pointer) {
        if let Some((value, tag)) = lookup_string_field(pointer, name) {
            if tag & TAG_MASK != TAG_NIL { return Ok(Some(cell_from(value, tag))); }
        }
        if let Some(metatable) = read_ptr(pointer + TABLE_METATABLE_OFFSET)
            .filter(|&p| is_table_object(p)) {
            return index_metatable(lua_state, object, metatable, name);
        }
        return Ok(None);
    }
    let Some(getrawmetatable) = global_function(lua_state, "getrawmetatable") else {
        return Ok(None);
    };
    let count = call_lua(lua_state, getrawmetatable, &[*object])?;
    if count < 1 { return Ok(None); }
    let Some(metatable) = result_cell(lua_state, 0).filter(|cell| cell_tag(cell) == TAG_TABLE)
        else { return Ok(None); };
    index_metatable(lua_state, object, cell_address(&metatable), name)
}

fn newindex_metatable(lua_state: usize, object: &Cell, metatable: usize, name: &str,
    value: &Cell) -> Result<(), usize> {
    match lookup_string_field(metatable, "__newindex") {
        Some((target, tag)) if tag & TAG_MASK == TAG_FUNCTION => {
            let Some(name_cell) = push_text(lua_state, name) else { return Err(0); };
            let _ = call_lua(lua_state, target, &[*object, name_cell, *value])?;
            Ok(())
        }
        Some((target, tag)) if tag & TAG_MASK == TAG_TABLE => {
            let Some(name_cell) = push_text(lua_state, name) else { return Err(0); };
            set_table_value(lua_state, &table_cell(target), &name_cell, value);
            Ok(())
        }
        _ => Err(0),
    }
}

/// Field write through a table's `__newindex` or a userdata metatable.
pub(crate) fn newindex_object(lua_state: usize, object: &Cell, name: &str,
    value: &Cell) -> Result<(), usize> {
    let tag = cell_tag(object);
    let pointer = cell_address(object);
    if tag == TAG_TABLE && is_table_object(pointer) {
        if let Some(metatable) = read_ptr(pointer + TABLE_METATABLE_OFFSET)
            .filter(|&p| is_table_object(p)) {
            if lookup_string_field(metatable, "__newindex").is_some() {
                return newindex_metatable(lua_state, object, metatable, name, value);
            }
        }
        let Some(name_cell) = push_text(lua_state, name) else { return Err(0); };
        set_table_value(lua_state, &table_cell(pointer), &name_cell, value);
        return Ok(());
    }
    let Some(getrawmetatable) = global_function(lua_state, "getrawmetatable") else {
        return Err(0);
    };
    let count = call_lua(lua_state, getrawmetatable, &[*object])?;
    if count < 1 { return Err(0); }
    let Some(metatable) = result_cell(lua_state, 0).filter(|cell| cell_tag(cell) == TAG_TABLE)
        else { return Err(0); };
    newindex_metatable(lua_state, object, cell_address(&metatable), name, value)
}

/// Resolves the raw metatable of `object` through the executor's getrawmetatable.
fn raw_metatable(lua_state: usize, object: &Cell) -> Result<Option<usize>, usize> {
    let Some(getrawmetatable) = global_function(lua_state, "getrawmetatable") else {
        return Ok(None);
    };
    let count = call_lua(lua_state, getrawmetatable, &[*object])?;
    if count < 1 { return Ok(None); }
    let Some(metatable) = result_cell(lua_state, 0).filter(|cell| cell_tag(cell) == TAG_TABLE)
        else { return Ok(None); };
    let pointer = cell_address(&metatable);
    Ok(is_table_object(pointer).then_some(pointer))
}

fn namecall_object(lua_state: usize, object: &Cell, name: &str, extra: &[Cell])
    -> Result<Option<usize>, usize> {
    let Some(metatable) = raw_metatable(lua_state, object)? else { return Ok(None); };
    let Some((value, tag)) = lookup_string_field(metatable, "__namecall") else { return Ok(None); };
    if tag & TAG_MASK != TAG_FUNCTION || !plausible_ptr(value) { return Ok(None); }
    let Some(name_cell) = push_text(lua_state, name) else { return Ok(None); };
    let Some(_keep) = Keep::store(lua_state, &name_cell) else { return Ok(None); };
    let mut arguments = Vec::with_capacity(extra.len() + 1);
    arguments.push(*object);
    arguments.extend_from_slice(extra);
    let previous = read_ptr(lua_state + LS_NAMECALL);
    let _ = write_ptr(lua_state + LS_NAMECALL, cell_address(&name_cell));
    let result = call_lua(lua_state, value, &arguments);
    let _ = write_ptr(lua_state + LS_NAMECALL, previous.unwrap_or(0));
    result.map(Some)
}

/// Calls `object:name(...)`: namecall first when the metatable provides it,
/// otherwise field lookup followed by a plain call.
pub(crate) fn call_object(lua_state: usize, object: &Cell, name: &str,
    extra: &[Cell]) -> Result<usize, usize> {
    if let Some(count) = namecall_object(lua_state, object, name, extra)? {
        return Ok(count);
    }
    let Some(method) = index_object(lua_state, object, name)? else {
        return Err(0);
    };
    if cell_tag(&method) != TAG_FUNCTION { return Err(0); }
    let mut arguments = Vec::with_capacity(extra.len() + 1);
    arguments.push(*object);
    arguments.extend_from_slice(extra);
    call_lua(lua_state, cell_address(&method), &arguments)
}

/// Numeric index following `__index` tables.
pub(crate) fn index_number_chain(table: usize, index: usize) -> Option<(usize, u32)> {
    let mut current = table;
    for _ in 0..MAX_GLOBAL_CHAIN {
        if let Some(found) = lookup_number_field(current, index) { return Some(found); }
        if !is_table_object(current) { return None; }
        let metatable = read_ptr(current + TABLE_METATABLE_OFFSET).filter(|&p| is_table_object(p))?;
        match lookup_string_field(metatable, "__index") {
            Some((next, tag)) if tag & TAG_MASK == TAG_TABLE && is_table_object(next) => current = next,
            _ => return None,
        }
    }
    None
}
