                                                          
   
                                                                          
                                                                              

use core::{arch::asm, ffi::c_char, ptr, sync::atomic::{AtomicUsize, Ordering}};

use elixir_win::guard;

use crate::exec::with_guest_fs;
use crate::layout::{LS_BASE, LS_BASE_CI, LS_CALL_INFO, LS_CI_LIMIT, LS_GLOBAL, LS_GLOBALS, LS_TOP, TAG_FUNCTION, TAG_NIL,
    TAG_NUMBER, TAG_STRING, TAG_TABLE, TAG_THREAD, TSTRING_DATA, TSTRING_LEN, TVALUE_STRIDE};
use crate::memory::{plausible_ptr, read_ptr, read_raw, read_u8, read_u32, read_window, write_ptr, write_raw, write_u8};

const LUA_GLOBALSINDEX: i32 = -10002;
const LUA_REGISTRYINDEX: i32 = -10000;
const LUA_L_WHERE_RVA: usize = 0x354_652a;
const LUA_PUSHSTRING_RVA: usize = 0x236_603f;
const LUA_CONCAT_RVA: usize = 0x352_fb1b;
pub const LUA_ERROR_RVA: usize = 0x352_f119;
const LUA_L_WHERE_BYTES: [u8; 16] = [
    0x55, 0x48, 0x89, 0xe5, 0x41, 0x57, 0x41, 0x56, 0x53, 0x48, 0x81, 0xec, 0x48, 0x01, 0x00, 0x00,
];
const LUA_PUSHSTRING_BYTES: [u8; 17] = [
    0x55, 0x48, 0x89, 0xe5, 0x41, 0x56, 0x53, 0x49, 0x89, 0xfe, 0x48, 0x85, 0xf6, 0x74, 0x1d, 0x48, 0x89,
];
const LUA_CONCAT_BYTES: [u8; 17] = [
    0x55, 0x48, 0x89, 0xe5, 0x41, 0x56, 0x53, 0x41, 0x89, 0xf6, 0x48, 0x89, 0xfb, 0x83, 0xfe, 0x02, 0x7c,
];
const LUA_ERROR_BYTES: [u8; 9] = [0x55, 0x48, 0x89, 0xe5, 0xbe, 0x02, 0x00, 0x00, 0x00];
const LUA_CALLBACK_ERROR: i32 = -4;
const CALL_INFO_STRIDE: usize = 0x30;
const CALL_INFO_FUNCTION: usize = 0x10;
// Luau allocates CallInfo up to ci_limit, so derive the depth from the live
// stack bounds instead of capping at a small fixed frame count. Deep
// recursion probes (for example Luraph's stack check) call getfenv() well
// beyond 1024 frames before Lua's own stack limit fires.
const CALL_INFO_MAX_SPAN_BYTES: usize = 48 * 65536;
const CLOSURE_ENV_OFFSET: usize = 0x10;
const CLOSURE_IS_C_OFFSET: usize = 3;
const LUA_PUSHVALUE_RVA: usize = 0x236_45cc;
const LUA_PUSHCLOSUREK_RVA: usize = 0x236_554f;
const LUA_SETFIELD_RVA: usize = 0x236_4694;
const LUA_CREATETABLE_RVA: usize = 0x236_5184;
pub const LUA_SETMETATABLE_RVA: usize = 0x236_5e24;
const LUA_H_SETREADONLY_RVA: usize = 0x236_5b8c;
const TABLE_SAFEENV_OFFSET: usize = 5;
const TABLE_ARRAY_COUNT_OFFSET: usize = 0x08;
const TABLE_ARRAY_POINTER_OFFSET: usize = 0x18;
const MAX_DEBUG_LEVEL: i32 = 1_000_000;
const MAX_NUMERIC_STRING_BYTES: usize = 4096;
// Roblox's sandboxed tables live behind proxy metatables, so the globals chain
// is walked through LuaTable's hash nodes and metatable fields for this build.
const TABLE_LSIZENODE_OFFSET: usize = 4;
const TABLE_NODE_OFFSET: usize = 0x10;
const TABLE_METATABLE_OFFSET: usize = 0x28;
const TABLE_NODE_STRIDE: usize = 0x20;
const NODE_VALUE_TAG_OFFSET: usize = 0x0c;
const NODE_KEY_PTR_OFFSET: usize = 0x10;
const NODE_KEY_TAG_OFFSET: usize = 0x1c;
const MAX_FIELD_KEY_LEN: usize = 32;
const MAX_NODE_SCAN: usize = 1 << 18;

// Standard libraries are frozen by luaL_sandbox in the Roblox global table.
// Executors expose the same tables through getgenv()/getfenv()/getrenv(), and
// scripts routinely monkeypatch them (for example table.create or buffer.create).
const WRITABLE_LIBRARIES: &[&str] = &[
    "bit32", "buffer", "class", "coroutine", "debug", "math", "os", "shared",
    "string", "table", "task", "utf8", "vector",
];
                                                                            
type PushValue = unsafe extern "sysv64" fn(usize, i32);
type PushClosure = unsafe extern "sysv64" fn(
    usize,
    unsafe extern "sysv64" fn(usize) -> i32,
    *const u8,
    i32,
    usize,
);
type SetField = unsafe extern "sysv64" fn(usize, i32, *const u8);
type CreateTable = unsafe extern "sysv64" fn(usize, i32, i32);
type SetMetatable = unsafe extern "sysv64" fn(usize, i32) -> i32;

extern "C" {
    fn strtod(text: *const c_char, end: *mut *mut c_char) -> f64;
    fn strtoull(text: *const c_char, end: *mut *mut c_char, base: i32) -> u64;
}

static PUSH_VALUE_ADDRESS: AtomicUsize = AtomicUsize::new(0);
static GAME_ENV_ADDRESS: AtomicUsize = AtomicUsize::new(0);
static EXECUTOR_ENV_ADDRESS: AtomicUsize = AtomicUsize::new(0);
static SCRIPT_ENV_ADDRESS: AtomicUsize = AtomicUsize::new(0);
static PREPARED_STATE: AtomicUsize = AtomicUsize::new(0);
static IMAGE_BASE_ADDRESS: AtomicUsize = AtomicUsize::new(0);
static TRAMPOLINE_SHARED_ADDRESS: AtomicUsize = AtomicUsize::new(0);

pub fn script_environment() -> usize {
    SCRIPT_ENV_ADDRESS.load(Ordering::Acquire)
}

pub fn is_executor_environment(environment: usize) -> bool {
    environment != 0 && (environment == EXECUTOR_ENV_ADDRESS.load(Ordering::Acquire)
        || environment == SCRIPT_ENV_ADDRESS.load(Ordering::Acquire))
}

struct FsRestore(usize);
impl FsRestore {
    fn new() -> Self {
        let mut base: usize;
        unsafe { asm!("rdfsbase {}", out(reg) base, options(nostack, preserves_flags)); }
        if base == 0 { base = guard::expected_guest_fs(); }
        Self(base)
    }
}
impl Drop for FsRestore {
    fn drop(&mut self) {
        unsafe { asm!("wrfsbase {}", in(reg) self.0, options(nostack, preserves_flags)); }
    }
}

                                                                       
                                                                               
                                                              
fn disable_direct_userdata_access(lua_state: usize, image_base: usize) {
    let Some(global) = read_ptr(lua_state + LS_GLOBAL).filter(|&p| plausible_ptr(p)) else { return; };
    let low = image_base.saturating_add(0x1000);
    let high = image_base.saturating_add(0x800_0000);
    let array = global.saturating_add(0x930);
    for tag in 0..130usize {
        let entry = array.saturating_add(tag.saturating_mul(0x48));
        for (tm_offset, fn_offset) in [(0x00usize, 0x30usize), (0x10, 0x38), (0x20, 0x40)] {
            let tag_ok = read_u32(entry + tm_offset + 0x0c) == Some(TAG_FUNCTION);
            let callback = read_ptr(entry + fn_offset).unwrap_or(0);
            if tag_ok && callback >= low && callback < high {
                let _ = write_ptr(entry + fn_offset, 0);
            }
        }
    }
}

fn is_table_object(pointer: usize) -> bool {
    plausible_ptr(pointer) && read_u8(pointer + 1) == Some(TAG_TABLE as u8)
}

fn scan_string_fields(table: usize, mut visit: impl FnMut(&[u8], usize, u32)) {
    if !is_table_object(table) {
        return;
    }
    let Some(lsizenode) = read_u8(table + TABLE_LSIZENODE_OFFSET) else { return; };
    if lsizenode > 20 {
        return;
    }
    let node_count = 1usize << lsizenode;
    if node_count > MAX_NODE_SCAN {
        return;
    }
    let Some(nodes) = read_ptr(table + TABLE_NODE_OFFSET).filter(|&p| plausible_ptr(p)) else { return; };
    let mut bytes = [0u8; MAX_FIELD_KEY_LEN];
    for index in 0..node_count {
        let Some(entry) = index
            .checked_mul(TABLE_NODE_STRIDE)
            .and_then(|offset| nodes.checked_add(offset)) else { return; };
        let Some(key_tag) = read_u32(entry + NODE_KEY_TAG_OFFSET) else { continue; };
        if key_tag & 0x0f != TAG_STRING {
            continue;
        }
        let Some(string) = read_ptr(entry + NODE_KEY_PTR_OFFSET)
            .filter(|&p| plausible_ptr(p)) else { continue; };
        if read_u8(string + 1) != Some(TAG_STRING as u8) {
            continue;
        }
        let Some(length) = read_u32(string + TSTRING_LEN).map(|n| n as usize) else { continue; };
        if length == 0 || length > MAX_FIELD_KEY_LEN {
            continue;
        }
        if !read_raw(string + TSTRING_DATA, &mut bytes[..length]) {
            continue;
        }
        let Some(value_tag) = read_u32(entry + NODE_VALUE_TAG_OFFSET) else { continue; };
        visit(&bytes[..length], read_ptr(entry).unwrap_or(0), value_tag);
    }
}

fn lookup_string_field(table: usize, key: &str) -> Option<(usize, u32)> {
    let mut found = None;
    scan_string_fields(table, |name, value, tag| {
        if found.is_none() && name == key.as_bytes() {
            found = Some((value, tag));
        }
    });
    found
}

fn writable_library_tables(original: usize) -> Vec<usize> {
    let mut resolved = [false; WRITABLE_LIBRARIES.len()];
    let mut tables = Vec::new();
    let mut seen = [0usize; 8];
    let mut current = original;
    for depth in 0..seen.len() {
        if !is_table_object(current) || seen[..depth].contains(&current) {
            break;
        }
        seen[depth] = current;
        scan_string_fields(current, |name, value, tag| {
            if let Some(index) = WRITABLE_LIBRARIES
                .iter()
                .position(|candidate| candidate.as_bytes() == name)
            {
                if !resolved[index] {
                    resolved[index] = true;
                    if tag == TAG_TABLE && plausible_ptr(value) {
                        tables.push(value);
                    }
                }
            }
        });
        let Some(metatable) = read_ptr(current + TABLE_METATABLE_OFFSET)
            .filter(|&p| is_table_object(p)) else { break; };
        match lookup_string_field(metatable, "__index") {
            Some((next, TAG_TABLE)) if is_table_object(next) => current = next,
            _ => break,
        }
    }
    tables
}

pub fn prepare(lua_state: usize, image_base: usize) -> Result<(), String> {
    if lua_state == 0 || image_base == 0 {
        return Err("guest environment preparation has no VM state".into());
    }
    if PREPARED_STATE.load(Ordering::Acquire) == lua_state {
        return Ok(());
    }
    disable_direct_userdata_access(lua_state, image_base);
    let original = read_ptr(lua_state + LS_GLOBALS)
        .filter(|&ptr| plausible_ptr(ptr))
        .ok_or("guest global table is unreadable")?;
    let writable_libraries = writable_library_tables(original);
    let top_before = read_ptr(lua_state + LS_TOP)
        .filter(|&ptr| plausible_ptr(ptr))
        .ok_or("guest stack top is unreadable")?;
    let create: CreateTable = unsafe { core::mem::transmute(image_base + LUA_CREATETABLE_RVA) };
    let push: PushValue = unsafe { core::mem::transmute(image_base + LUA_PUSHVALUE_RVA) };
    let set_field: SetField = unsafe { core::mem::transmute(image_base + LUA_SETFIELD_RVA) };
    let set_metatable: SetMetatable = unsafe { core::mem::transmute(image_base + LUA_SETMETATABLE_RVA) };
    let set_readonly: unsafe extern "sysv64" fn(usize, usize, i32) =
        unsafe { core::mem::transmute(image_base + LUA_H_SETREADONLY_RVA) };
    let mut fault = 0;
    with_guest_fs(|| guard::guarded(
        || unsafe {
            // The VM sandbox freezes standard library tables. User scripts share
            // these tables through the executor environment chain, so thaw them
            // once before any script or bootstrap wrapper mutates a library.
            for &library in &writable_libraries {
                set_readonly(lua_state, library, 0);
            }

            // Shared executor globals (getgenv), falling through to game env.
            create(lua_state, 0, 16);
            create(lua_state, 0, 1);
            push(lua_state, LUA_GLOBALSINDEX);
            set_field(lua_state, -2, c"__index".as_ptr().cast());
            set_metatable(lua_state, -2);
            push(lua_state, -1);
            set_field(lua_state, -2, c"_G".as_ptr().cast());

            // Per-thread script environment view (getfenv), __index = executor.
            create(lua_state, 0, 1);
            create(lua_state, 0, 1);
            push(lua_state, -3);
            set_field(lua_state, -2, c"__index".as_ptr().cast());
            set_metatable(lua_state, -2);
            // The per-script environment is kept alive through the VM registry.
            push(lua_state, -1);
            set_field(lua_state, LUA_REGISTRYINDEX, c"__synx_script_environment".as_ptr().cast());

            // Executor shared table distinct from the game's shared table.
            create(lua_state, 0, 0);
            set_field(lua_state, -3, c"shared".as_ptr().cast());

        },
        |code| fault = code,
    ));
    if fault != 0 {
        let _ = write_ptr(lua_state + LS_TOP, top_before);
        return Err(format!("guest executor environment preparation faulted: 0x{fault:08x}"));
    }
    let top_after = read_ptr(lua_state + LS_TOP).unwrap_or(0);
    if top_after != top_before + 2 * TVALUE_STRIDE
        || read_u32(top_before + 12) != Some(TAG_TABLE)
        || read_u32(top_before + TVALUE_STRIDE + 12) != Some(TAG_TABLE) {
        let _ = write_ptr(lua_state + LS_TOP, top_before);
        return Err("guest executor environment returned an invalid table".into());
    }
    let executor = read_ptr(top_before)
        .filter(|&ptr| plausible_ptr(ptr))
        .ok_or("guest executor table is unreadable")?;
    let script_env = read_ptr(top_before + TVALUE_STRIDE)
        .filter(|&ptr| plausible_ptr(ptr))
        .ok_or("guest script environment table is unreadable")?;
    if !write_ptr(lua_state + LS_GLOBALS, executor) {
        let _ = write_ptr(lua_state + LS_TOP, top_before);
        return Err("could not assign executor global table".into());
    }
    // The executor table stays safe for bootstrap fast calls. User chunks run
    // against an ordinary script view so getfenv() mutations shadow imports.
    if !write_u8(executor + TABLE_SAFEENV_OFFSET, 1) {
        let _ = write_ptr(lua_state + LS_GLOBALS, original);
        let _ = write_ptr(lua_state + LS_TOP, top_before);
        return Err("could not mark executor environment safe".into());
    }
    GAME_ENV_ADDRESS.store(original, Ordering::Release);
    EXECUTOR_ENV_ADDRESS.store(executor, Ordering::Release);
    SCRIPT_ENV_ADDRESS.store(script_env, Ordering::Release);
    TRAMPOLINE_SHARED_ADDRESS.store(0, Ordering::Release);
    PREPARED_STATE.store(lua_state, Ordering::Release);
    let _ = write_ptr(lua_state + LS_TOP, top_before);
    Ok(())
}

                                                                          
pub fn restore(lua_state: usize) -> Result<(), String> {
    if PREPARED_STATE.load(Ordering::Acquire) != lua_state { return Ok(()); }
    let game = GAME_ENV_ADDRESS.load(Ordering::Acquire);
    let executor = EXECUTOR_ENV_ADDRESS.load(Ordering::Acquire);
    if read_ptr(lua_state + LS_GLOBALS) == Some(executor)
        && !write_ptr(lua_state + LS_GLOBALS, game) {
        return Err("could not restore game global table".into());
    }
    PREPARED_STATE.store(0, Ordering::Release);
    EXECUTOR_ENV_ADDRESS.store(0, Ordering::Release);
    SCRIPT_ENV_ADDRESS.store(0, Ordering::Release);
    GAME_ENV_ADDRESS.store(0, Ordering::Release);
    TRAMPOLINE_SHARED_ADDRESS.store(0, Ordering::Release);
    Ok(())
}

unsafe extern "sysv64" fn getgenv(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    push_environment(lua_state, EXECUTOR_ENV_ADDRESS.load(Ordering::Acquire))
}

unsafe extern "sysv64" fn getrenv(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    push_environment(lua_state, GAME_ENV_ADDRESS.load(Ordering::Acquire))
}

fn push_environment(lua_state: usize, environment: usize) -> i32 {
    let address = PUSH_VALUE_ADDRESS.load(Ordering::Acquire);
    if !plausible_ptr(environment) || address == 0 { return 0; }
    let push: PushValue = unsafe { core::mem::transmute(address) };
    push_saved_environment(lua_state, environment, push)
}

fn push_saved_environment(lua_state: usize, environment: usize, push: PushValue) -> i32 {
                                                                              
                                                                           
                                                               
    with_guest_fs(|| unsafe { push(lua_state, LUA_GLOBALSINDEX) });
    let Some(top) = read_ptr(lua_state + LS_TOP) else { return 0; };
    let Some(result) = top.checked_sub(TVALUE_STRIDE) else { return 0; };
    if read_u32(result + 12) != Some(TAG_TABLE) { return 0; }
    i32::from(write_ptr(result, environment))
}

fn environment_from_closure(closure: usize) -> Option<usize> {
    let env = read_ptr(closure.checked_add(CLOSURE_ENV_OFFSET)?)?;
    (plausible_ptr(env) && read_u8(env + 1) == Some(TAG_TABLE as u8)).then_some(env)
}

fn closure_is_c(closure: usize) -> bool {
    read_u8(closure + CLOSURE_IS_C_OFFSET) == Some(1)
}

fn table_string_field(table: usize, key: &str) -> Option<(usize, u32)> {
    if !is_table_object(table) { return None; }
    let (value, tag) = lookup_string_field(table, key)?;
    (tag != TAG_NIL).then_some((value, tag))
}

fn table_thread_field(table: usize, thread: usize) -> Option<(usize, u32)> {
    if !is_table_object(table) { return None; }
    let lsizenode = read_u8(table + TABLE_LSIZENODE_OFFSET)?;
    if lsizenode > 20 { return None; }
    let node_count = 1usize << lsizenode;
    if node_count > MAX_NODE_SCAN { return None; }
    let nodes = read_ptr(table + TABLE_NODE_OFFSET).filter(|&p| plausible_ptr(p))?;
    for index in 0..node_count {
        let entry = index
            .checked_mul(TABLE_NODE_STRIDE)
            .and_then(|offset| nodes.checked_add(offset))?;
        let Some(key_tag) = read_u32(entry + NODE_KEY_TAG_OFFSET) else { continue; };
        if key_tag & 0x0f != TAG_THREAD { continue; }
        if read_ptr(entry + NODE_KEY_PTR_OFFSET) != Some(thread) { continue; }
        let Some(value_tag) = read_u32(entry + NODE_VALUE_TAG_OFFSET) else { continue; };
        if value_tag == TAG_NIL { continue; }
        return Some((read_ptr(entry).unwrap_or(0), value_tag));
    }
    None
}

fn table_numeric_field(table: usize, index: usize) -> Option<(usize, u32)> {
    if index == 0 || !is_table_object(table) { return None; }
    let count = read_u32(table + TABLE_ARRAY_COUNT_OFFSET)? as usize;
    if index <= count {
        let array = read_ptr(table + TABLE_ARRAY_POINTER_OFFSET).filter(|&p| plausible_ptr(p))?;
        let cell = array.checked_add((index - 1).checked_mul(TVALUE_STRIDE)?)?;
        let tag = read_u32(cell + 12)?;
        if tag == TAG_NIL { return None; }
        return Some((read_ptr(cell).unwrap_or(0), tag));
    }
    let lsizenode = read_u8(table + TABLE_LSIZENODE_OFFSET)?;
    if lsizenode > 20 { return None; }
    let node_count = 1usize << lsizenode;
    if node_count > MAX_NODE_SCAN { return None; }
    let nodes = read_ptr(table + TABLE_NODE_OFFSET).filter(|&p| plausible_ptr(p))?;
    let wanted = (index as f64).to_bits();
    for node in 0..node_count {
        let entry = node
            .checked_mul(TABLE_NODE_STRIDE)
            .and_then(|offset| nodes.checked_add(offset))?;
        let Some(key_tag) = read_u32(entry + NODE_KEY_TAG_OFFSET) else { continue; };
        if key_tag & 0x0f != TAG_NUMBER { continue; }
        if read_ptr(entry + NODE_KEY_PTR_OFFSET).map(|value| value as u64) != Some(wanted) { continue; }
        let Some(value_tag) = read_u32(entry + NODE_VALUE_TAG_OFFSET) else { continue; };
        if value_tag == TAG_NIL { continue; }
        return Some((read_ptr(entry).unwrap_or(0), value_tag));
    }
    None
}

fn frame_closure(lua_state: usize, level: usize) -> Option<usize> {
    if level == 0 { return None; }
    let ci = read_ptr(lua_state + LS_CALL_INFO)?;
    let base_ci = read_ptr(lua_state + LS_BASE_CI)?;
    let ci_limit = read_ptr(lua_state + LS_CI_LIMIT)?;
    if !plausible_ptr(ci) || !plausible_ptr(base_ci) || !plausible_ptr(ci_limit)
        || ci < base_ci || ci > ci_limit || ci_limit < base_ci {
        return None;
    }
    let distance = ci - base_ci;
    let span = ci_limit - base_ci;
    if distance % CALL_INFO_STRIDE != 0 || span % CALL_INFO_STRIDE != 0
        || span > CALL_INFO_MAX_SPAN_BYTES {
        return None;
    }
    let depth = distance / CALL_INFO_STRIDE;
    if level >= depth { return None; }
    let frame = ci.checked_sub(level.checked_mul(CALL_INFO_STRIDE)?)?;
    if frame <= base_ci { return None; }
    let slot = read_ptr(frame + CALL_INFO_FUNCTION).filter(|&p| plausible_ptr(p))?;
    let closure = read_ptr(slot).filter(|&p| plausible_ptr(p))?;
    (read_u8(closure + 1) == Some(TAG_FUNCTION as u8)).then_some(closure)
}

fn active_trampoline(lua_state: usize) -> Option<usize> {
    let shared = TRAMPOLINE_SHARED_ADDRESS.load(Ordering::Acquire);
    if !is_table_object(shared) { return None; }
    let prepared = PREPARED_STATE.load(Ordering::Acquire);
    if prepared == 0 { return None; }
    let (value, tag) = if lua_state == prepared {
        table_string_field(shared, "active")?
    } else {
        let (threads, threads_tag) = table_string_field(shared, "threads")?;
        if threads_tag != TAG_TABLE { return None; }
        table_thread_field(threads, lua_state)?
    };
    (tag == TAG_TABLE && is_table_object(value)).then_some(value)
}

fn active_target(active: usize) -> Option<usize> {
    let (target, tag) = table_string_field(active, "target")?;
    (tag == TAG_FUNCTION && plausible_ptr(target)).then_some(target)
}

fn active_environment(active: usize, target: usize) -> Option<usize> {
    if active_target(active) != Some(target) { return None; }
    let (environment, tag) = table_string_field(active, "env")?;
    (tag == TAG_TABLE && is_table_object(environment)).then_some(environment)
}

fn active_callstack_environment(active: usize, index: usize) -> Option<usize> {
    let (callstack, callstack_tag) = table_string_field(active, "callstack")?;
    if callstack_tag != TAG_TABLE || !is_table_object(callstack) { return None; }
    let (entry, entry_tag) = table_numeric_field(callstack, index)?;
    if entry_tag != TAG_TABLE || !is_table_object(entry) { return None; }
    if let Some((environment, tag)) = table_string_field(entry, "env") {
        if tag == TAG_TABLE && is_table_object(environment) { return Some(environment); }
    }
    let (function, function_tag) = table_string_field(entry, "func")?;
    if function_tag != TAG_FUNCTION || !plausible_ptr(function) { return None; }
    if closure_is_c(function) { return Some(script_environment()); }
    environment_from_closure(function)
}

fn numeric_string_argument(cell: usize) -> Option<f64> {
    let string = read_ptr(cell).filter(|&p| plausible_ptr(p))?;
    if read_u8(string + 1)? != TAG_STRING as u8 { return None; }
    let length = read_u32(string + TSTRING_LEN)? as usize;
    if length == 0 || length > MAX_NUMERIC_STRING_BYTES { return None; }
    let mut bytes = vec![0u8; length];
    if !read_raw(string + TSTRING_DATA, &mut bytes) { return None; }
    if let Some(nul) = bytes.iter().position(|&byte| byte == 0) {
        bytes.truncate(nul);
    }
    if bytes.is_empty() { return None; }
    let mut buffer = Vec::with_capacity(bytes.len() + 1);
    buffer.extend_from_slice(&bytes);
    buffer.push(0);
    let start = buffer.as_ptr().cast::<c_char>();
    let mut end: *mut c_char = ptr::null_mut();
    let mut value = unsafe { strtod(start, &mut end) };
    let mut consumed = (end as usize).checked_sub(start as usize)?;
    if consumed == 0 || consumed > bytes.len() { return None; }
    if consumed < bytes.len() && matches!(bytes[consumed], b'x' | b'X') {
        let mut hex_end: *mut c_char = ptr::null_mut();
        value = unsafe { strtoull(start, &mut hex_end, 16) } as f64;
        consumed = (hex_end as usize).checked_sub(start as usize)?;
        if consumed == 0 || consumed > bytes.len() { return None; }
    }
    bytes[consumed..].iter().all(|byte| byte.is_ascii_whitespace()).then_some(value)
}

fn integer_argument(value: f64) -> i32 {
    if value.is_nan() || value >= 2_147_483_648.0 || value < -2_147_483_648.0 {
        i32::MIN
    } else if value >= 0.0 {
        value.floor() as i32
    } else {
        value.ceil() as i32
    }
}

fn type_name(tag: u32) -> &'static str {
    match tag {
        0 => "nil",
        1 => "boolean",
        2 => "userdata",
        3 => "number",
        4 => "vector",
        5 => "string",
        6 => "table",
        7 => "function",
        8 => "userdata",
        9 => "thread",
        10 => "buffer",
        11 => "class",
        12 => "object",
        13 => "vector",
        _ => "userdata",
    }
}

fn raise_argument_error(lua_state: usize, message: &str) -> i32 {
    let image = IMAGE_BASE_ADDRESS.load(Ordering::Acquire);
    if image == 0 { return 0; }
    let mut bytes = Vec::with_capacity(message.len() + 1);
    bytes.extend_from_slice(message.as_bytes());
    bytes.push(0);
    with_guest_fs(|| unsafe {
        let where_fn: unsafe extern "sysv64" fn(usize, i32) =
            core::mem::transmute(image + LUA_L_WHERE_RVA);
        where_fn(lua_state, 1);
        let push_string: unsafe extern "sysv64" fn(usize, *const c_char) =
            core::mem::transmute(image + LUA_PUSHSTRING_RVA);
        push_string(lua_state, bytes.as_ptr().cast());
        let concat: unsafe extern "sysv64" fn(usize, i32) =
            core::mem::transmute(image + LUA_CONCAT_RVA);
        concat(lua_state, 2);
    });
    LUA_CALLBACK_ERROR
}

fn level_argument(lua_state: usize, value: f64) -> Result<usize, i32> {
    let level = integer_argument(value);
    if level < 0 {
        return Err(raise_argument_error(lua_state,
            "invalid argument #1 to 'getfenv' (level must be non-negative)"));
    }
    if level > MAX_DEBUG_LEVEL {
        return Err(raise_argument_error(lua_state,
            "invalid argument #1 to 'getfenv' (invalid level)"));
    }
    Ok(level as usize)
}

unsafe extern "sysv64" fn getfenv_inner(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let Some(base) = read_ptr(lua_state + LS_BASE).filter(|&p| plausible_ptr(p)) else { return 0; };
    let Some(top) = read_ptr(lua_state + LS_TOP) else { return 0; };
    let has_argument = top >= base.saturating_add(TVALUE_STRIDE);
    let tag = if has_argument { read_u32(base + 12).unwrap_or(TAG_NIL) } else { TAG_NIL };
    if tag == TAG_FUNCTION {
        let Some(closure) = read_ptr(base).filter(|&p| plausible_ptr(p)) else { return 0; };
        if let Some(environment) = active_trampoline(lua_state)
            .and_then(|active| active_environment(active, closure)) {
            return push_table(lua_state, environment);
        }
        let environment = if closure_is_c(closure) {
            script_environment()
        } else {
            environment_from_closure(closure).unwrap_or_else(script_environment)
        };
        return if plausible_ptr(environment) { push_table(lua_state, environment) } else { 0 };
    }
    let level = match tag {
        TAG_NIL => 1usize,
        TAG_NUMBER => {
            let value = f64::from_bits(read_ptr(base).unwrap_or(0) as u64);
            match level_argument(lua_state, value) {
                Ok(level) => level,
                Err(code) => return code,
            }
        }
        TAG_STRING => {
            let Some(value) = numeric_string_argument(base) else {
                return raise_argument_error(lua_state,
                    "invalid argument #1 to 'getfenv' (number expected, got string)");
            };
            match level_argument(lua_state, value) {
                Ok(level) => level,
                Err(code) => return code,
            }
        }
        other => {
            return raise_argument_error(lua_state, &format!(
                "invalid argument #1 to 'getfenv' (number expected, got {})", type_name(other)));
        }
    };
    if level == 0 {
        let environment = script_environment();
        return if plausible_ptr(environment) { push_table(lua_state, environment) } else { 0 };
    }
    let active = active_trampoline(lua_state);
    if let Some(active) = active {
        if level >= 2 {
            let caller = frame_closure(lua_state, 1);
            if caller.is_some_and(|closure| active_target(active) == Some(closure)) {
                if let Some(environment) = active_callstack_environment(active, level - 1) {
                    return if plausible_ptr(environment) { push_table(lua_state, environment) } else { 0 };
                }
            }
        }
    }
    let Some(target) = frame_closure(lua_state, level) else {
        return raise_argument_error(lua_state,
            "invalid argument #1 to 'getfenv' (invalid level)");
    };
    let environment = if let Some(environment) = active
        .and_then(|active| active_environment(active, target)) {
        environment
    } else if closure_is_c(target) {
        script_environment()
    } else {
        environment_from_closure(target).unwrap_or_else(script_environment)
    };
    if !plausible_ptr(environment) { return 0; }
    push_table(lua_state, environment)
}

unsafe extern "sysv64" fn bind_trampoline(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let table = (|| -> Option<usize> {
        let base = read_ptr(lua_state + LS_BASE).filter(|&p| plausible_ptr(p))?;
        let top = read_ptr(lua_state + LS_TOP)?;
        if top < base.saturating_add(TVALUE_STRIDE) { return Some(0); }
        if read_u32(base + 12) != Some(TAG_TABLE) { return Some(0); }
        let table = read_ptr(base).filter(|&p| is_table_object(p))?;
        Some(table)
    })().unwrap_or(0);
    TRAMPOLINE_SHARED_ADDRESS.store(table, Ordering::Release);
    0
}

pub fn push_environment_cell(lua_state: usize, environment: usize) -> bool {
    push_table(lua_state, environment) == 1
}

fn push_table(lua_state: usize, table: usize) -> i32 {
    let Some(top) = read_ptr(lua_state + LS_TOP).filter(|&p| plausible_ptr(p)) else { return 0; };
    let mut cell = [0u8; TVALUE_STRIDE];
    cell[..8].copy_from_slice(&table.to_le_bytes());
    cell[12..16].copy_from_slice(&TAG_TABLE.to_le_bytes());
    if write_raw(top, &cell) && write_ptr(lua_state + LS_TOP, top + TVALUE_STRIDE) { 1 } else { 0 }
}

fn push_nil(lua_state: usize) -> i32 {
    let Some(top) = read_ptr(lua_state + LS_TOP).filter(|&p| plausible_ptr(p)) else { return 0; };
    if write_raw(top, &[0u8; TVALUE_STRIDE])
        && write_ptr(lua_state + LS_TOP, top + TVALUE_STRIDE) { 1 } else { 0 }
}

unsafe extern "sysv64" fn gettenv_raw(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let Some(base) = read_ptr(lua_state + LS_BASE).filter(|&p| plausible_ptr(p)) else {
        return push_nil(lua_state);
    };
    let Some(top) = read_ptr(lua_state + LS_TOP) else { return push_nil(lua_state); };
    let state = if top >= base.saturating_add(TVALUE_STRIDE)
        && read_u32(base + 12) != Some(TAG_NIL) {
        if read_u32(base + 12) != Some(TAG_THREAD) { return push_nil(lua_state); }
        let Some(thread) = read_ptr(base).filter(|&p| plausible_ptr(p)
            && read_u8(p + 1) == Some(TAG_THREAD as u8)) else { return push_nil(lua_state); };
        thread
    } else {
        lua_state
    };
    let Some(mut environment) = read_ptr(state + LS_GLOBALS).filter(|&p| plausible_ptr(p)
        && read_u8(p + 1) == Some(TAG_TABLE as u8)) else { return push_nil(lua_state); };
    if environment == EXECUTOR_ENV_ADDRESS.load(Ordering::Acquire) {
        let script = script_environment();
        if script != 0 { environment = script; }
    }
    push_table(lua_state, environment)
}

            
           
                 

                                                                               
                                            
                                                                                                   
                                                                                  
                                                               
                                                                      
                                                                                            
     

           
                                                                 
                                 
                             
                              
                                                 
                                    
                                               
                                                           
                                                                       
                                                                       
                                            
                                                                                                
                                                                     
                                                         
                                                                                            
                                                                                 
                                                                                     
                                                                         
     
 

                                                                  
   
                                                                         
                                                                 
pub fn register(lua_state: usize, image_base: usize) -> Result<(), String> {
    if lua_state == 0 || image_base == 0 {
        return Err("guest environment registration has no VM state".into());
    }
    for (rva, expected, label) in [
        (LUA_L_WHERE_RVA, LUA_L_WHERE_BYTES.as_slice(), "luaL_where"),
        (LUA_PUSHSTRING_RVA, LUA_PUSHSTRING_BYTES.as_slice(), "lua_pushstring"),
        (LUA_CONCAT_RVA, LUA_CONCAT_BYTES.as_slice(), "lua_concat"),
        (LUA_ERROR_RVA, LUA_ERROR_BYTES.as_slice(), "lua_error"),
    ] {
        let address = image_base.checked_add(rva)
            .ok_or_else(|| format!("guest {label} address overflowed"))?;
        if read_window(address, expected.len()).as_slice() != expected {
            return Err(format!("guest {label} does not match build 25104"));
        }
    }
    let mut thunk_page = crate::abi::ThunkPage::new()
        .ok_or("guest getfenv callback thunk is unavailable")?;
    let thunk = thunk_page.callback_with_error(
        getfenv_inner as *const () as usize,
        image_base + LUA_ERROR_RVA,
        LUA_CALLBACK_ERROR,
    ).ok_or("guest getfenv callback thunk could not be emitted")?;
    let getfenv_callback: unsafe extern "sysv64" fn(usize) -> i32 = unsafe { core::mem::transmute(thunk) };
    PUSH_VALUE_ADDRESS.store(image_base + LUA_PUSHVALUE_RVA, Ordering::Release);
    IMAGE_BASE_ADDRESS.store(image_base, Ordering::Release);
    let push_closure: PushClosure = unsafe { core::mem::transmute(image_base + LUA_PUSHCLOSUREK_RVA) };
    let set_field: SetField = unsafe { core::mem::transmute(image_base + LUA_SETFIELD_RVA) };
    let mut fault = 0;
    with_guest_fs(|| guard::guarded(
        || unsafe {
            let script_env = SCRIPT_ENV_ADDRESS.load(Ordering::Acquire);
            for (name, callback) in [
                (c"getgenv", getgenv as unsafe extern "sysv64" fn(usize) -> i32),
                (c"getrenv", getrenv as unsafe extern "sysv64" fn(usize) -> i32),
                (c"getfenv", getfenv_callback),
                (c"__synx_getrenv_raw", getrenv),
                (c"__synx_getfenv_raw", getfenv_callback),
                (c"__synx_gettenv_raw", gettenv_raw),
                (c"__synx_bind_getfenv_trampoline_raw", bind_trampoline),
            ] {
                push_closure(lua_state, callback, name.as_ptr().cast(), 0, 0);
                if script_env != 0 {
                    if let Some(top) = read_ptr(lua_state + LS_TOP) {
                        if let Some(closure) = read_ptr(top.wrapping_sub(TVALUE_STRIDE)) {
                            let _ = write_ptr(closure + CLOSURE_ENV_OFFSET, script_env);
                        }
                    }
                }
                set_field(lua_state, LUA_GLOBALSINDEX, name.as_ptr().cast());
            }
        },
        |code| fault = code,
    ));
    if fault != 0 {
        Err(format!("guest environment registration faulted: 0x{fault:08x}"))
    } else {
        Ok(())
    }
}
