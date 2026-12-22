//! Layered hook bookkeeping moved out of `hook.WRAPPER`.
//!
//! The public functions keep their names and error strings; this module owns
//! the layer/handle state machine. VM-facing callbacks are added on top of the
//! pure transitions below, which are unit-tested without a guest.

// The VM-facing callbacks land on top of these transitions; until then the
// state machine is exercised by its unit tests only.
#![allow(dead_code)]

use std::collections::HashMap;
use std::arch::{asm, global_asm};
use std::ffi::c_char;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::Mutex;
use guest::layout::{LS_BASE, LS_CALL_INFO, LS_STACK, LS_TOP, TAG_BOOLEAN, TAG_FUNCTION, TAG_NIL, TAG_NUMBER, TAG_STRING,
    TAG_TABLE, TSTRING_DATA, TSTRING_LEN, TVALUE_STRIDE};
use guest::memory::{plausible_ptr, read_ptr, read_raw, read_u32, read_u8, write_ptr, write_raw};

const TAG_USERDATA: u32 = 8;

const C_CALLBACK: usize = 0x28;
const C_UPREFS: usize = 0x30;
const CLOSURE_IS_C: usize = 3;
const PUSH_CCLOSURE_RVA: usize = 0x236_554f;
const SET_FIELD_RVA: usize = 0x236_4694;
const CREATE_TABLE_RVA: usize = 0x236_5184;
const SET_TABLE_RVA: usize = 0x236_4756;
const LUA_GLOBALSINDEX: i32 = -10002;
const MAX_RESULTS_HANDOFF: usize = 65535;
const LAYER_DISPATCH_BASE: u64 = 1 << 32;
const META_DISPATCH_BASE: u64 = 1 << 33;

const API_HOOKFUNCTION: u64 = 1;
const API_RESTOREFUNCTION: u64 = 2;
const API_ISFUNCTIONHOOKED: u64 = 3;
const API_HOOKMETAMETHOD: u64 = 4;
const API_CALLORIGINAL: u64 = 5;
const API_INIT: u64 = 6;

static HOOKS: Mutex<Option<HookTable>> = Mutex::new(None);
static IMAGE_BASE: AtomicUsize = AtomicUsize::new(0);
static BACKENDS: Mutex<Option<Backends>> = Mutex::new(None);
static KEEPALIVE: AtomicUsize = AtomicUsize::new(0);
static KEEPALIVE_KEY: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Copy)]
struct Backends {
    proxy_factory: usize,
    meta_factory: usize,
    lua_dispatcher: usize,
    raw_hook: usize,
    raw_restore: usize,
    preserve_info: usize,
    is_protected: usize,
    original_aliases: usize,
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

// The layer dispatcher hands control back to the VM through this forwarder so
// a failed replacement call can re-raise at assembly level, after every Rust
// frame has returned. Same contract as the hook bridge in hook.rs.
global_asm!(
    ".globl synapse_hook_layers_forward",
    "synapse_hook_layers_forward:",
    "push r12",
    "mov r12, rdi",
    "call {dispatch}",
    "mov rdi, r12",
    "pop r12",
    "cmp rax, -1",
    "je 4f",
    "cmp rax, {max_results}",
    "jbe 2f",
    "jmp rax",
    "2:",
    "ret",
    "4:",
    "mov rax, -1",
    "ret",
    dispatch = sym hook_layer_forward_inner,
    max_results = const MAX_RESULTS_HANDOFF,
);

unsafe extern "sysv64" {
    fn synapse_hook_layers_forward(lua_state: usize) -> i32;
}

fn number_at(lua_state: usize, index: usize) -> Option<f64> {
    let base = read_ptr(lua_state + LS_BASE).filter(|&p| plausible_ptr(p))?;
    let top = read_ptr(lua_state + LS_TOP)?;
    let cell = base.checked_add(index.checked_sub(1)?.checked_mul(TVALUE_STRIDE)?)?;
    if top < cell + TVALUE_STRIDE || read_u32(cell + 12)? != TAG_NUMBER { return None; }
    Some(f64::from_bits(read_ptr(cell)? as u64))
}

fn string_at(lua_state: usize, index: usize) -> Option<String> {
    let base = read_ptr(lua_state + LS_BASE).filter(|&p| plausible_ptr(p))?;
    let top = read_ptr(lua_state + LS_TOP)?;
    let cell = base.checked_add(index.checked_sub(1)?.checked_mul(TVALUE_STRIDE)?)?;
    if top < cell + TVALUE_STRIDE || read_u32(cell + 12)? != TAG_STRING { return None; }
    let string = read_ptr(cell).filter(|&p| plausible_ptr(p))?;
    let length = read_u32(string + TSTRING_LEN)? as usize;
    if length > 1024 * 1024 { return None; }
    let mut bytes = vec![0u8; length];
    if length > 0 && !read_raw(string + TSTRING_DATA, &mut bytes) { return None; }
    String::from_utf8(bytes).ok()
}

fn argument_tags(lua_state: usize) -> Vec<u32> {
    let mut tags = Vec::new();
    let (Some(base), Some(top)) = (read_ptr(lua_state + LS_BASE), read_ptr(lua_state + LS_TOP))
        else { return tags; };
    if !plausible_ptr(base) || top < base || (top - base) % TVALUE_STRIDE != 0 { return tags; }
    let count = (top - base) / TVALUE_STRIDE;
    for index in 0..count {
        match read_u32(base + index * TVALUE_STRIDE + 12) {
            Some(tag) => tags.push(tag),
            None => break,
        }
    }
    tags
}

/// Drops the first `count` arguments so the callee sees only the real ones.
fn shift_arguments(lua_state: usize, count: usize) -> bool {
    let (Some(base), Some(top)) = (read_ptr(lua_state + LS_BASE), read_ptr(lua_state + LS_TOP))
        else { return false; };
    let Some(dropped) = count.checked_mul(TVALUE_STRIDE) else { return false; };
    if !plausible_ptr(base) || top < base + dropped { return false; }
    let length = top - base - dropped;
    if length > 0 {
        let mut window = vec![0u8; length];
        if !read_raw(base + dropped, &mut window) || !write_raw(base, &window) { return false; }
    }
    write_ptr(lua_state + LS_TOP, top - dropped)
}

/// The Lua wrapper's metamethod call filter, kept pure for testing.
pub(crate) fn metamethod_accepts(method: &str, arguments: &[u32], namecall: Option<&str>) -> bool {
    if method == "__index" {
        let Some(&self_tag) = arguments.first() else { return false; };
        if arguments.len() < 2 { return false; }
        if self_tag != TAG_USERDATA && self_tag != TAG_TABLE { return false; }
        if self_tag == TAG_USERDATA && arguments[1] != TAG_STRING { return false; }
        return true;
    }
    if method == "__namecall" {
        let Some(&self_tag) = arguments.first() else { return false; };
        if self_tag != TAG_USERDATA && self_tag != TAG_TABLE { return false; }
        return namecall.is_some_and(|name| !name.is_empty());
    }
    true
}

fn current_namecall(lua_state: usize) -> Option<String> {
    let method = crate::native::namecall::current_method(lua_state)?;
    let length = read_u32(method + TSTRING_LEN)? as usize;
    if length == 0 || length > 1024 * 1024 { return None; }
    let mut bytes = vec![0u8; length];
    if !read_raw(method + TSTRING_DATA, &mut bytes) { return None; }
    String::from_utf8(bytes).ok()
}

fn dispatch_layer(lua_state: usize, id: u64) -> usize {
    let target = {
        let guard = HOOKS.lock().unwrap_or_else(|poison| poison.into_inner());
        guard.as_ref().and_then(|table| table.dispatch_target(id - LAYER_DISPATCH_BASE))
    };
    let Some(target) = target else { return 0; };
    if !shift_arguments(lua_state, 1) { return 0; }
    crate::native::newcclosure::yieldable_call(lua_state, target)
}

fn dispatch_meta(lua_state: usize, id: u64) -> usize {
    let method = string_at(lua_state, 2).unwrap_or_default();
    let targets = {
        let guard = HOOKS.lock().unwrap_or_else(|poison| poison.into_inner());
        guard.as_ref().and_then(|table| table.metamethod_target(id - META_DISPATCH_BASE))
    };
    let Some((replacement, base_original)) = targets else { return 0; };
    if !shift_arguments(lua_state, 2) { return 0; }
    let namecall = current_namecall(lua_state);
    let tags = argument_tags(lua_state);
    let target = if metamethod_accepts(&method, &tags, namecall.as_deref()) {
        replacement
    } else {
        base_original
    };
    crate::native::newcclosure::yieldable_call(lua_state, target)
}

fn function_at(lua_state: usize, index: usize) -> Option<usize> {
    let base = read_ptr(lua_state + LS_BASE).filter(|&p| plausible_ptr(p))?;
    let top = read_ptr(lua_state + LS_TOP)?;
    let cell = base.checked_add(index.checked_sub(1)?.checked_mul(TVALUE_STRIDE)?)?;
    if top < cell + TVALUE_STRIDE || read_u32(cell + 12)? != TAG_FUNCTION { return None; }
    read_ptr(cell).filter(|&p| plausible_ptr(p))
}

fn cell_number(value: f64) -> [u8; TVALUE_STRIDE] {
    let mut cell = [0u8; TVALUE_STRIDE];
    cell[..8].copy_from_slice(&value.to_bits().to_le_bytes());
    cell[12..16].copy_from_slice(&TAG_NUMBER.to_le_bytes());
    cell
}

fn cell_function(value: usize) -> [u8; TVALUE_STRIDE] {
    let mut cell = [0u8; TVALUE_STRIDE];
    cell[..8].copy_from_slice(&value.to_le_bytes());
    cell[12..16].copy_from_slice(&TAG_FUNCTION.to_le_bytes());
    cell
}

fn cell_boolean(value: bool) -> [u8; TVALUE_STRIDE] {
    let mut cell = [0u8; TVALUE_STRIDE];
    cell[0] = value as u8;
    cell[12..16].copy_from_slice(&TAG_BOOLEAN.to_le_bytes());
    cell
}

fn push_cell(lua_state: usize, cell: &[u8; TVALUE_STRIDE]) -> bool {
    let Some(top) = read_ptr(lua_state + LS_TOP).filter(|&p| plausible_ptr(p)) else { return false; };
    write_raw(top, cell) && write_ptr(lua_state + LS_TOP, top + TVALUE_STRIDE)
}

fn push_function(lua_state: usize, value: usize) -> usize {
    if push_cell(lua_state, &cell_function(value)) { 1 } else { 0 }
}

fn push_boolean(lua_state: usize, value: bool) -> usize {
    if push_cell(lua_state, &cell_boolean(value)) { 1 } else { 0 }
}

fn push_number(lua_state: usize, value: f64) -> usize {
    if push_cell(lua_state, &cell_number(value)) { 1 } else { 0 }
}

fn push_text(lua_state: usize, text: &str) -> usize {
    if crate::native::fs::push_bytes(lua_state, text.as_bytes()) == 1 { 1 } else { 0 }
}

/// Pushes an error message and hands the throw address back to the forwarder.
fn raise(lua_state: usize, message: &str) -> usize {
    let _ = push_text(lua_state, message);
    crate::native::newcclosure::runtime_error_address()
}

fn read_result(lua_state: usize, index: usize) -> Option<[u8; TVALUE_STRIDE]> {
    let base = read_ptr(lua_state + LS_BASE)?;
    let mut cell = [0u8; TVALUE_STRIDE];
    read_raw(base + index * TVALUE_STRIDE, &mut cell).then_some(cell)
}

fn result_function(lua_state: usize, index: usize) -> Option<usize> {
    let cell = read_result(lua_state, index)?;
    if u32::from_le_bytes(cell[12..16].try_into().ok()?) != TAG_FUNCTION { return None; }
    let pointer = usize::from_le_bytes(cell[..8].try_into().ok()?);
    plausible_ptr(pointer).then_some(pointer)
}

fn result_boolean(lua_state: usize, index: usize) -> bool {
    read_result(lua_state, index)
        .filter(|cell| u32::from_le_bytes(cell[12..16].try_into().unwrap()) == TAG_BOOLEAN)
        .is_some_and(|cell| cell[0] != 0)
}

/// Calls a Lua helper with an explicit argument list, replacing this frame's
/// arguments. Returns the result count or the address to re-raise/yield.
fn call_backend(lua_state: usize, closure: usize, args: &[[u8; TVALUE_STRIDE]]) -> Result<usize, usize> {
    let Some(base) = read_ptr(lua_state + LS_BASE).filter(|&p| plausible_ptr(p)) else {
        return Err(raise(lua_state, "hook layer backend is unavailable"));
    };
    for (index, cell) in args.iter().enumerate() {
        if !write_raw(base + index * TVALUE_STRIDE, cell) {
            return Err(raise(lua_state, "hook layer backend arguments are unreadable"));
        }
    }
    if !write_ptr(lua_state + LS_TOP, base + args.len() * TVALUE_STRIDE) {
        return Err(raise(lua_state, "hook layer backend stack is unavailable"));
    }
    let count = crate::native::newcclosure::yieldable_call(lua_state, closure);
    if count == usize::MAX { return Err(usize::MAX); }
    if count == crate::native::newcclosure::runtime_error_address() { return Err(count); }
    Ok(count)
}

fn backends() -> Option<Backends> {
    *BACKENDS.lock().unwrap_or_else(|poison| poison.into_inner())
}

fn hooks() -> std::sync::MutexGuard<'static, Option<HookTable>> {
    HOOKS.lock().unwrap_or_else(|poison| poison.into_inner())
}

/// Keeps a closure alive for the rest of the session. The Lua version never
/// released handle records either, so every hooked function stayed reachable.
fn keep(lua_state: usize, closure: usize) {
    let table = KEEPALIVE.load(Ordering::Relaxed);
    let image = IMAGE_BASE.load(Ordering::Relaxed);
    if table == 0 || image == 0 { return; }
    let key = cell_number(KEEPALIVE_KEY.fetch_add(1, Ordering::Relaxed) as f64);
    let value = cell_function(closure);
    let mut table_cell = [0u8; TVALUE_STRIDE];
    table_cell[..8].copy_from_slice(&table.to_le_bytes());
    table_cell[12..16].copy_from_slice(&TAG_TABLE.to_le_bytes());
    type Set = unsafe extern "sysv64" fn(usize, *const u8, *const u8, *const u8);
    let set: Set = unsafe { std::mem::transmute(image + SET_TABLE_RVA) };
    guest::exec::with_guest_fs(|| unsafe {
        set(lua_state, table_cell.as_ptr(), key.as_ptr(), value.as_ptr());
    });
}

fn current_closure(lua_state: usize) -> Option<usize> {
    let ci = read_ptr(lua_state + LS_CALL_INFO)?;
    let slot = read_ptr(ci + 0x10).filter(|&p| plausible_ptr(p))?;
    let stack = read_ptr(lua_state + LS_STACK)?;
    let top = read_ptr(lua_state + LS_TOP)?;
    if slot < stack || slot >= top || (slot - stack) % TVALUE_STRIDE != 0 { return None; }
    if read_u32(slot + 12)? != TAG_FUNCTION { return None; }
    let closure = read_ptr(slot)?;
    (plausible_ptr(closure) && read_u8(closure + 1) == Some(TAG_FUNCTION as u8))
        .then_some(closure)
}

fn upvalue_id(closure: usize) -> Option<u64> {
    let mut cell = [0u8; TVALUE_STRIDE];
    if !read_raw(closure + C_UPREFS, &mut cell) { return None; }
    if u32::from_le_bytes(cell[12..16].try_into().ok()?) != TAG_NUMBER { return None; }
    let value = f64::from_bits(u64::from_le_bytes(cell[..8].try_into().ok()?));
    (value >= 0.0 && value <= u64::MAX as f64).then_some(value as u64)
}

fn api_init(lua_state: usize) -> usize {
    let mut values = [0usize; 8];
    for (index, slot) in values.iter_mut().enumerate() {
        let Some(arg) = argument_slot(lua_state, index + 1) else {
            return raise(lua_state, "__synx_hook_layers_init_raw expects eight arguments");
        };
        *slot = read_ptr(arg).unwrap_or(0);
    }
    let [proxy_factory, meta_factory, lua_dispatcher, raw_hook, raw_restore, preserve_info,
        is_protected, original_aliases] = values;
    let Some(alias_cell) = argument_slot(lua_state, 8) else { return 0; };
    if read_u32(alias_cell + 12) != Some(TAG_TABLE) {
        return raise(lua_state, "__synx_hook_layers_init_raw expects an alias table");
    }
    *BACKENDS.lock().unwrap_or_else(|poison| poison.into_inner()) = Some(Backends {
        proxy_factory, meta_factory, lua_dispatcher, raw_hook, raw_restore, preserve_info,
        is_protected, original_aliases,
    });
    for value in values { keep(lua_state, value); }
    0
}

fn argument_slot(lua_state: usize, index: usize) -> Option<usize> {
    let base = read_ptr(lua_state + LS_BASE).filter(|&p| plausible_ptr(p))?;
    let top = read_ptr(lua_state + LS_TOP)?;
    let cell = base.checked_add(index.checked_sub(1)?.checked_mul(TVALUE_STRIDE)?)?;
    (top >= cell + TVALUE_STRIDE).then_some(cell)
}

fn api_isfunctionhooked(lua_state: usize) -> usize {
    let Some(target) = function_at(lua_state, 1) else {
        return raise(lua_state, "isfunctionhooked expects a function");
    };
    let hooked = hooks().as_ref().is_some_and(|table| table.is_hooked(target));
    push_boolean(lua_state, hooked)
}

fn api_call_original(lua_state: usize) -> usize {
    let Some(cell) = argument_slot(lua_state, 1) else { return push_boolean(lua_state, false) };
    let tag = read_u32(cell + 12).unwrap_or(0);
    if tag == TAG_FUNCTION {
        let value = read_ptr(cell).unwrap_or(0);
        let original = hooks().as_ref().and_then(|table| table.base_original(value));
        if let Some(original) = original { return push_function(lua_state, original); }
        return push_function(lua_state, value);
    }
    let mut raw = [0u8; TVALUE_STRIDE];
    if read_raw(cell, &mut raw) { usize::from(push_cell(lua_state, &raw)) } else { 0 }
}

fn is_lclosure(closure: usize) -> bool {
    read_u8(closure + CLOSURE_IS_C) == Some(0)
}

fn closure_environment(closure: usize) -> Option<usize> {
    let mut cell = [0u8; TVALUE_STRIDE];
    if !read_raw(closure + guest::layout::CLOSURE_ENV, &mut cell) { return None; }
    if u32::from_le_bytes(cell[12..16].try_into().ok()?) != TAG_TABLE { return None; }
    let pointer = usize::from_le_bytes(cell[..8].try_into().ok()?);
    plausible_ptr(pointer).then_some(pointer)
}

fn cell_table(value: usize) -> [u8; TVALUE_STRIDE] {
    let mut cell = [0u8; TVALUE_STRIDE];
    cell[..8].copy_from_slice(&value.to_le_bytes());
    cell[12..16].copy_from_slice(&TAG_TABLE.to_le_bytes());
    cell
}

fn tag_of(cell: &[u8; TVALUE_STRIDE]) -> u32 {
    u32::from_le_bytes(cell[12..16].try_into().unwrap())
}

fn raw_at(lua_state: usize, index: usize) -> Option<[u8; TVALUE_STRIDE]> {
    let cell = argument_slot(lua_state, index)?;
    let mut raw = [0u8; TVALUE_STRIDE];
    read_raw(cell, &mut raw).then_some(raw)
}

fn with_hooks<R>(operation: impl FnOnce(&mut HookTable) -> R) -> Option<R> {
    hooks().as_mut().map(operation)
}

fn install_target(lua_state: usize, target: usize, replacement: usize,
    backends: Backends) -> Result<usize, usize> {
    let mut args = vec![cell_function(target), cell_function(replacement)];
    if is_lclosure(target) { args.push(cell_function(backends.lua_dispatcher)); }
    call_backend(lua_state, backends.raw_hook, &args)?;
    result_function(lua_state, 0)
        .ok_or_else(|| raise(lua_state, "hookfunction could not install the closure dispatcher"))
}

fn restore_target(lua_state: usize, target: usize, backends: Backends) -> Result<bool, usize> {
    call_backend(lua_state, backends.raw_restore, &[cell_function(target)])?;
    Ok(result_boolean(lua_state, 0))
}

fn create_proxy(lua_state: usize, backends: Backends, dispatch: u64,
    environment: Option<usize>) -> Result<usize, usize> {
    let mut args = vec![cell_number(dispatch as f64)];
    if let Some(environment) = environment { args.push(cell_table(environment)); }
    call_backend(lua_state, backends.proxy_factory, &args)?;
    result_function(lua_state, 0)
        .ok_or_else(|| raise(lua_state, "hookfunction could not create the proxy closure"))
}

fn create_metamethod(lua_state: usize, backends: Backends, dispatch: u64,
    method: &[u8; TVALUE_STRIDE]) -> Result<usize, usize> {
    call_backend(lua_state, backends.meta_factory, &[cell_number(dispatch as f64), *method])?;
    result_function(lua_state, 0)
        .ok_or_else(|| raise(lua_state, "hookfunction could not create the metamethod wrapper"))
}

fn write_alias(lua_state: usize, table: usize, original: usize, target: usize) {
    let image = IMAGE_BASE.load(Ordering::Relaxed);
    if image == 0 || !plausible_ptr(table) { return; }
    let key = cell_function(original);
    let value = cell_function(target);
    type Set = unsafe extern "sysv64" fn(usize, *const u8, *const u8, *const u8);
    let set: Set = unsafe { std::mem::transmute(image + SET_TABLE_RVA) };
    guest::exec::with_guest_fs(|| unsafe {
        set(lua_state, cell_table(table).as_ptr(), key.as_ptr(), value.as_ptr());
    });
}

/// Deterministic entropy for handle text; the handle is opaque, only unique.
struct SplitMix(u64);
impl SplitMix {
    fn new(seed: u64) -> Self { Self(seed) }
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut value = self.0;
        value = (value ^ (value >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        value = (value ^ (value >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        value ^ (value >> 31)
    }
    fn next_u16(&mut self) -> u16 { (self.next() >> 32) as u16 }
}

fn finish_remove(lua_state: usize, target: usize, order: u64, backends: Backends) -> usize {
    let transition = with_hooks(|table| table.remove_layer(target, order))
        .unwrap_or(Transition::Inactive);
    match transition {
        Transition::Detached { .. } => match restore_target(lua_state, target, backends) {
            Ok(restored) => push_boolean(lua_state, restored),
            Err(address) => address,
        },
        Transition::Install { replacement, .. } => {
            match install_target(lua_state, target, replacement, backends) {
                Ok(_) => push_boolean(lua_state, true),
                Err(address) => address,
            }
        },
        Transition::Inactive => push_boolean(lua_state, false),
    }
}

fn layer_is_active(target: usize, order: u64) -> bool {
    hooks().as_ref().and_then(|table| table.layer(target, order)).is_some_and(|layer| layer.active)
}

fn api_hookfunction(lua_state: usize, metamethod: bool) -> usize {
    let target = function_at(lua_state, 1);
    let replacement = function_at(lua_state, 2);
    let method = raw_at(lua_state, 3).filter(|cell| tag_of(cell) != TAG_NIL);
    let (Some(target), Some(replacement)) = (target, replacement) else {
        return if target.is_none() {
            raise(lua_state, "hookfunction expects a function to hook")
        } else {
            raise(lua_state, "hookfunction expects a replacement function")
        };
    };
    let Some(backends) = backends() else {
        return raise(lua_state, "hook layers are not configured");
    };
    match call_backend(lua_state, backends.is_protected, &[cell_function(target)]) {
        Ok(_) => if result_boolean(lua_state, 0) {
            return raise(lua_state, "hookfunction: this function cannot be hooked");
        },
        Err(address) => return address,
    }
    // Root both closures before any helper call clobbers the argument slots.
    keep(lua_state, target);
    keep(lua_state, replacement);
    if let Some(layer) = hooks().as_ref().and_then(|table| table.find_proxy(target, replacement)) {
        let transition = with_hooks(|table| table.deactivate_from(target, layer.order))
            .unwrap_or(Transition::Inactive);
        return match transition {
            Transition::Detached { .. } => match restore_target(lua_state, target, backends) {
                Ok(restored) => {
                    let mut count = push_function(lua_state, replacement);
                    count += push_text(lua_state, &layer.handle);
                    count + push_boolean(lua_state, restored)
                },
                Err(address) => address,
            },
            Transition::Install { replacement: installed, .. } => {
                match install_target(lua_state, target, installed, backends) {
                    Ok(_) => {
                        let count = push_function(lua_state, replacement);
                        count + push_text(lua_state, &layer.handle)
                    },
                    Err(address) => address,
                }
            },
            Transition::Inactive =>
                raise(lua_state, "hookfunction could not restore the closure dispatcher"),
        };
    }
    let state_exists = hooks().as_ref().is_some_and(|table| table.state(target).is_some());
    let target_environment = if state_exists {
        hooks().as_ref().and_then(|table| table.state(target))
            .and_then(|state| state.target_environment)
    } else if is_lclosure(target) {
        closure_environment(target)
    } else {
        None
    };
    let dispatch = with_hooks(HookTable::reserve_dispatch).unwrap_or(0);
    let installed = match (metamethod, method) {
        (true, Some(method)) if read_u8(target + CLOSURE_IS_C) == Some(1) => {
            match create_metamethod(lua_state, backends, dispatch, &method) {
                Ok(wrapper) => wrapper,
                Err(address) => return address,
            }
        },
        _ => replacement,
    };
    let native_original = match install_target(lua_state, target, installed, backends) {
        Ok(original) => original,
        Err(address) => return address,
    };
    if !state_exists {
        write_alias(lua_state, backends.original_aliases, native_original, target);
    }
    let counter = with_hooks(HookTable::next_counter).unwrap_or(0);
    let mut entropy = SplitMix::new(counter ^ (target as u64).rotate_left(17));
    let handle = format_handle(counter, &mut || entropy.next_u16());
    let proxy = match create_proxy(lua_state, backends, dispatch, target_environment) {
        Ok(proxy) => proxy,
        Err(address) => return address,
    };
    with_hooks(|table| {
        table.push_layer(target, native_original, target_environment, replacement,
            installed, proxy, handle.clone(), dispatch)
    });
    for value in [installed, proxy, native_original] {
        keep(lua_state, value);
    }
    let _ = call_backend(lua_state, backends.preserve_info, &[cell_function(target)]);
    let count = push_function(lua_state, proxy);
    count + push_text(lua_state, &handle)
}

fn api_restorefunction(lua_state: usize) -> usize {
    let Some(backends) = backends() else {
        return raise(lua_state, "hook layers are not configured");
    };
    let handle_argument = raw_at(lua_state, 2).filter(|cell| tag_of(cell) != TAG_NIL);
    if handle_argument.is_some() {
        let Some(target) = function_at(lua_state, 1) else {
            return raise(lua_state, "restorefunction expects a function and a hook handle");
        };
        let Some(handle) = string_at(lua_state, 2) else {
            return raise(lua_state, "restorefunction hook handle must be a string");
        };
        let record = hooks().as_ref().and_then(|table| table.handle_record(&handle)).cloned();
        let Some(record) = record.filter(|record| record.target == target
            && layer_is_active(target, record.order)) else {
            return raise(lua_state, "restorefunction: hook handle does not belong to that function");
        };
        return finish_remove(lua_state, target, record.order, backends);
    }
    if let Some(handle) = string_at(lua_state, 1) {
        let record = hooks().as_ref().and_then(|table| table.handle_record(&handle)).cloned();
        let Some(record) = record else { return push_boolean(lua_state, false); };
        if !layer_is_active(record.target, record.order) { return push_boolean(lua_state, false); }
        return finish_remove(lua_state, record.target, record.order, backends);
    }
    let Some(target) = function_at(lua_state, 1) else {
        return raise(lua_state, "restorefunction expects a function or hook handle");
    };
    if hooks().as_ref().and_then(|table| table.state(target)).is_none() {
        return raise(lua_state, "restorefunction: function is not hooked");
    }
    with_hooks(|table| table.drop_target(target));
    match restore_target(lua_state, target, backends) {
        Ok(restored) => push_boolean(lua_state, restored),
        Err(address) => address,
    }
}

fn dispatch_api(lua_state: usize, id: u64) -> usize {
    match id {
        API_HOOKFUNCTION => api_hookfunction(lua_state, false),
        API_RESTOREFUNCTION => api_restorefunction(lua_state),
        API_ISFUNCTIONHOOKED => api_isfunctionhooked(lua_state),
        API_HOOKMETAMETHOD => api_hookfunction(lua_state, true),
        API_CALLORIGINAL => api_call_original(lua_state),
        API_INIT => api_init(lua_state),
        _ => 0,
    }
}

unsafe extern "sysv64" fn hook_layer_forward_inner(lua_state: usize) -> usize {
    let _fs = FsRestore::new();
    if let Some(id) = current_closure(lua_state).and_then(upvalue_id) {
        return dispatch_api(lua_state, id);
    }
    let Some(id) = number_at(lua_state, 1) else { return 0; };
    if id < 0.0 { return 0; }
    let id = id as u64;
    if id >= META_DISPATCH_BASE {
        dispatch_meta(lua_state, id)
    } else if id >= LAYER_DISPATCH_BASE {
        dispatch_layer(lua_state, id)
    } else {
        0
    }
}



/// A single replacement installed over one target function.
#[derive(Clone, Debug)]
pub(crate) struct Layer {
    pub replacement: usize,
    pub installed: usize,
    pub order: u64,
    pub handle: String,
    pub active: bool,
    pub proxy: usize,
    pub dispatch_id: u64,
}

/// Everything remembered about one hooked target.
#[derive(Clone, Debug)]
pub(crate) struct HookState {
    pub target: usize,
    pub base_original: usize,
    pub layers: Vec<Layer>,
    pub order: u64,
    pub current_top: Option<u64>,
    pub target_environment: Option<usize>,
}

/// What the VM layer must do after a state transition.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Transition {
    /// Nothing to install; the state was dropped.
    Detached { restored: bool },
    /// Install this replacement over the target.
    Install { replacement: usize, environment: Option<usize> },
    /// The layer was already inactive.
    Inactive,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct HandleRecord {
    pub target: usize,
    pub order: u64,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct HookTable {
    states: HashMap<usize, HookState>,
    handles: HashMap<String, HandleRecord>,
    /// dispatch id -> (target, layer order)
    dispatches: HashMap<u64, (usize, u64)>,
    counter: u64,
    next_dispatch: u64,
}

impl HookTable {
    pub(crate) fn new() -> Self { Self::default() }

    pub(crate) fn state(&self, target: usize) -> Option<&HookState> { self.states.get(&target) }

    pub(crate) fn is_hooked(&self, target: usize) -> bool {
        self.states.get(&target).is_some_and(|state| state.layers.iter().any(|layer| layer.active))
    }

    pub(crate) fn handle_record(&self, handle: &str) -> Option<&HandleRecord> {
        self.handles.get(handle)
    }

    pub(crate) fn layer(&self, target: usize, order: u64) -> Option<&Layer> {
        self.states.get(&target)?.layers.iter().find(|layer| layer.order == order)
    }

    pub(crate) fn find_proxy(&self, target: usize, replacement: usize) -> Option<Layer> {
        self.states.get(&target)?.layers.iter().rev()
            .find(|layer| layer.proxy == replacement).cloned()
    }

    pub(crate) fn top_active(&self, target: usize) -> Option<Layer> {
        self.states.get(&target)?.layers.iter().rev()
            .find(|layer| layer.active).cloned()
    }

    /// The replacement a layer's proxy should call: the highest active layer
    /// installed below it, or the base original when there is none.
    pub(crate) fn dispatch_target(&self, dispatch_id: u64) -> Option<usize> {
        let (target, order) = *self.dispatches.get(&dispatch_id)?;
        let state = self.states.get(&target)?;
        let layer = state.layers.iter().find(|layer| layer.order == order)?;
        let lower = state.layers.iter().rev()
            .find(|candidate| candidate.active && candidate.order < layer.order);
        Some(lower.map_or(state.base_original, |candidate| candidate.replacement))
    }

    /// Metamethod dispatch resolves the layer's own replacement and original.
    pub(crate) fn metamethod_target(&self, dispatch_id: u64) -> Option<(usize, usize)> {
        let (target, order) = *self.dispatches.get(&dispatch_id)?;
        let state = self.states.get(&target)?;
        let layer = state.layers.iter().find(|layer| layer.order == order)?;
        Some((layer.replacement, state.base_original))
    }

    pub(crate) fn base_original(&self, target: usize) -> Option<usize> {
        self.states.get(&target).map(|state| state.base_original)
    }

    /// Reserves the dispatch id a proxy will carry before the layer exists.
    pub(crate) fn reserve_dispatch(&mut self) -> u64 {
        self.next_dispatch += 1;
        self.next_dispatch
    }

    /// First layer for a target. Returns the dispatch id assigned to it.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn push_layer(&mut self, target: usize, base_original: usize,
        target_environment: Option<usize>, replacement: usize, installed: usize,
        proxy: usize, handle: String, dispatch_id: u64) -> u64 {
        let state = self.states.entry(target).or_insert_with(|| HookState {
            target, base_original, layers: Vec::new(), order: 0,
            current_top: None, target_environment,
        });
        state.order += 1;
        let order = state.order;
        state.layers.push(Layer { replacement, installed, order, handle: handle.clone(),
            active: true, proxy, dispatch_id });
        state.current_top = Some(order);
        self.handles.insert(handle, HandleRecord { target, order });
        self.dispatches.insert(dispatch_id, (target, order));
        dispatch_id
    }

    pub(crate) fn next_counter(&mut self) -> u64 {
        self.counter += 1;
        self.counter
    }

    /// Deactivate every layer at or above `order`; returns the transition for
    /// the layer that is now on top.
    pub(crate) fn deactivate_from(&mut self, target: usize, order: u64) -> Transition {
        let Some(state) = self.states.get_mut(&target) else { return Transition::Inactive; };
        for layer in state.layers.iter_mut() {
            if layer.active && layer.order >= order { layer.active = false; }
        }
        let top = state.layers.iter().rev().find(|layer| layer.active).cloned();
        match top {
            None => {
                self.states.remove(&target);
                Transition::Detached { restored: true }
            },
            Some(top) => {
                if state.current_top == Some(top.order) { return Transition::Inactive; }
                state.current_top = Some(top.order);
                Transition::Install { replacement: top.installed,
                    environment: state.target_environment }
            },
        }
    }

    /// Remove one layer; the VM layer restores or reinstalls according to the
    /// returned transition.
    pub(crate) fn remove_layer(&mut self, target: usize, order: u64) -> Transition {
        let Some(state) = self.states.get_mut(&target) else { return Transition::Inactive; };
        let Some(layer) = state.layers.iter_mut().find(|layer| layer.order == order) else {
            return Transition::Inactive;
        };
        if !layer.active { return Transition::Inactive; }
        layer.active = false;
        let top = state.layers.iter().rev().find(|layer| layer.active).cloned();
        match top {
            None => {
                self.states.remove(&target);
                Transition::Detached { restored: true }
            },
            Some(top) => {
                if state.current_top == Some(top.order) { return Transition::Inactive; }
                state.current_top = Some(top.order);
                Transition::Install { replacement: top.installed,
                    environment: state.target_environment }
            },
        }
    }

    /// Mark every layer inactive and drop the state; the VM layer restores the
    /// original function afterwards.
    pub(crate) fn drop_target(&mut self, target: usize) -> bool {
        self.states.remove(&target).is_some()
    }

    pub(crate) fn adopt_original(&mut self, target: usize, native_original: usize) {
        if let Some(state) = self.states.get_mut(&target) {
            state.base_original = native_original.min(state.base_original);
        }
    }
}

/// Handle text: eight hex groups like the UUID shape the Lua version made.
/// `random` supplies the five middle groups so the caller owns the entropy.
pub(crate) fn format_handle(counter: u64, random: &mut impl FnMut() -> u16) -> String {
    let a = (counter / 65536) % 65536;
    let b = counter % 65536;
    format!("{a:04x}{b:04x}-{:04x}-{:04x}-{:04x}-{:04x}{:04x}{:04x}",
        random(), random(), random(), random(), random(), random())
}

/// Installs the dispatch closures and the native API surface. The proxy and
/// metamethod factories are supplied later by the environment wiring.
pub(crate) fn register() -> Result<(), String> {
    let snapshot = guest::exec::ready_snapshot()?;
    IMAGE_BASE.store(snapshot.image_base, Ordering::Release);
    *HOOKS.lock().unwrap_or_else(|poison| poison.into_inner()) = Some(HookTable::new());
    let continuation = crate::native::newcclosure::yieldable_continuation();
    if continuation == 0 { return Err("yieldable continuation is unavailable for hook layers".into()); }
    guest::exec::with_guest_fs(|| unsafe {
        let push: unsafe extern "sysv64" fn(usize, unsafe extern "sysv64" fn(usize) -> i32,
            *const c_char, i32, usize) = std::mem::transmute(snapshot.image_base + PUSH_CCLOSURE_RVA);
        let set_field: unsafe extern "sysv64" fn(usize, i32, *const c_char) =
            std::mem::transmute(snapshot.image_base + SET_FIELD_RVA);
        let create: unsafe extern "sysv64" fn(usize, i32, i32) =
            std::mem::transmute(snapshot.image_base + CREATE_TABLE_RVA);
        let forward: unsafe extern "sysv64" fn(usize) -> i32 =
            std::mem::transmute(synapse_hook_layers_forward as *const () as usize);

        create(snapshot.lua_state, 0, 0);
        set_field(snapshot.lua_state, LUA_GLOBALSINDEX, c"__synx_hook_layers_keepalive".as_ptr());
        let top = read_ptr(snapshot.lua_state + LS_TOP)
            .ok_or("hook keepalive stack is unavailable")?;
        let slot = top.checked_sub(TVALUE_STRIDE)
            .ok_or("hook keepalive stack is unavailable")?;
        if read_u32(slot + 12) != Some(TAG_TABLE) {
            return Err("hook keepalive table was not created".to_string());
        }
        let table = read_ptr(slot).filter(|&p| plausible_ptr(p))
            .ok_or("hook keepalive table is unreadable")?;
        KEEPALIVE.store(table, Ordering::Release);

        for (name, id) in [
            (c"__synx_hookfunction_layered_raw", API_HOOKFUNCTION),
            (c"__synx_restorefunction_layered_raw", API_RESTOREFUNCTION),
            (c"__synx_isfunctionhooked_layered_raw", API_ISFUNCTIONHOOKED),
            (c"__synx_hookfunction_metamethod_raw", API_HOOKMETAMETHOD),
            (c"__synx_call_original_function_raw", API_CALLORIGINAL),
            (c"__synx_hook_layers_init_raw", API_INIT),
        ] {
            let top = read_ptr(snapshot.lua_state + LS_TOP)
                .ok_or("hook API stack is unavailable")?;
            if !write_raw(top, &cell_number(id as f64))
                || !write_ptr(snapshot.lua_state + LS_TOP, top + TVALUE_STRIDE) {
                return Err("hook API upvalue could not be pushed".to_string());
            }
            push(snapshot.lua_state, forward, name.as_ptr(), 1, continuation);
            set_field(snapshot.lua_state, LUA_GLOBALSINDEX, name.as_ptr());
        }
        for name in [c"__synx_hook_layer_call", c"__synx_hook_meta_call"] {
            push(snapshot.lua_state, forward, name.as_ptr(), 0, continuation);
            set_field(snapshot.lua_state, LUA_GLOBALSINDEX, name.as_ptr());
        }
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table() -> HookTable { HookTable::new() }

    fn push(table: &mut HookTable, target: usize, replacement: usize, proxy: usize) -> u64 {
        let counter = table.next_counter();
        let handle = format_handle(counter, &mut || 0xabcd);
        let dispatch = table.reserve_dispatch();
        table.push_layer(target, 0x1000 + target, None, replacement, replacement, proxy, handle, dispatch)
    }

    #[test]
    fn metamethod_validation_matches_the_lua_filter() {
        assert!(metamethod_accepts("__index", &[TAG_USERDATA, TAG_STRING], None));
        assert!(metamethod_accepts("__index", &[TAG_TABLE, TAG_NUMBER], None));
        assert!(!metamethod_accepts("__index", &[TAG_USERDATA, TAG_NUMBER], None));
        assert!(!metamethod_accepts("__index", &[TAG_NUMBER, TAG_STRING], None));
        assert!(!metamethod_accepts("__index", &[TAG_TABLE], None));
        assert!(!metamethod_accepts("__index", &[], None));
        assert!(metamethod_accepts("__namecall", &[TAG_USERDATA], Some("Fire")));
        assert!(metamethod_accepts("__namecall", &[TAG_TABLE], Some("GetChildren")));
        assert!(!metamethod_accepts("__namecall", &[TAG_USERDATA], None));
        assert!(!metamethod_accepts("__namecall", &[TAG_USERDATA], Some("")));
        assert!(!metamethod_accepts("__namecall", &[TAG_NUMBER], Some("Fire")));
        assert!(!metamethod_accepts("__namecall", &[], Some("Fire")));
        assert!(metamethod_accepts("__add", &[], None));
        assert!(metamethod_accepts("__newindex", &[TAG_TABLE], None));
    }

    #[test]
    fn dispatch_ids_stay_inside_their_ranges() {
        assert!(LAYER_DISPATCH_BASE > u64::from(u32::MAX));
        assert!(META_DISPATCH_BASE > LAYER_DISPATCH_BASE);
        assert!((META_DISPATCH_BASE - LAYER_DISPATCH_BASE) >= (1u64 << 32));
    }
    #[test]
    fn handles_keep_the_uuid_shape() {
        let mut counter = 1;
        let mut next = 0u16;
        let handle = format_handle(counter, &mut || { next += 1; next });
        assert_eq!(handle.len(), 36);
        assert_eq!(handle, "00000001-0001-0002-0003-000400050006");
        assert_eq!(handle.as_bytes()[8], b'-');
        assert_eq!(handle.as_bytes()[13], b'-');
        assert_eq!(handle.as_bytes()[18], b'-');
        assert_eq!(handle.as_bytes()[23], b'-');
        counter = 0x1_0001;
        let mut fixed = || 0;
        assert_eq!(&format_handle(counter, &mut fixed)[..8], "00010001");
    }

    #[test]
    fn layers_dispatch_to_the_next_lower_replacement() {
        let mut table = table();
        let first = push(&mut table, 10, 100, 1000);
        let second = push(&mut table, 10, 200, 2000);
        let third = push(&mut table, 10, 300, 3000);
        assert_eq!(table.dispatch_target(first), Some(0x1000 + 10));
        assert_eq!(table.dispatch_target(second), Some(100));
        assert_eq!(table.dispatch_target(third), Some(200));
        assert!(table.is_hooked(10));
    }

    #[test]
    fn deactivating_a_layer_reinstalls_the_new_top() {
        let mut table = table();
        push(&mut table, 10, 100, 1000);
        let second = push(&mut table, 10, 200, 2000);
        let third = push(&mut table, 10, 300, 3000);
        assert_eq!(table.find_proxy(10, 2000).map(|layer| layer.order), Some(2));
        let transition = table.deactivate_from(10, 2);
        assert_eq!(transition, Transition::Install { replacement: 100, environment: None });
        assert_eq!(table.dispatch_target(second), Some(100));
        assert_eq!(table.top_active(10).map(|layer| layer.order), Some(1));
        assert_eq!(table.deactivate_from(10, 3), Transition::Inactive);
        let _ = third;
    }

    #[test]
    fn removing_the_last_layer_detaches_the_target() {
        let mut table = table();
        let first = push(&mut table, 10, 100, 1000);
        assert_eq!(table.remove_layer(10, 1), Transition::Detached { restored: true });
        assert!(!table.is_hooked(10));
        assert_eq!(table.dispatch_target(first), None);
        assert_eq!(table.remove_layer(10, 1), Transition::Inactive);
    }

    #[test]
    fn handles_resolve_back_to_their_target_and_layer() {
        let mut table = table();
        let counter = table.next_counter();
        let handle = format_handle(counter, &mut || 0);
        let dispatch = table.reserve_dispatch();
        table.push_layer(10, 0x1000 + 10, Some(77), 100, 100, 1000, handle.clone(), dispatch);
        let record = table.handle_record(&handle).cloned().expect("handle");
        assert_eq!(record.target, 10);
        assert_eq!(record.order, 1);
        assert_eq!(table.layer(10, record.order).map(|layer| layer.proxy), Some(1000));
        assert_eq!(table.layer(10, 99).map(|layer| layer.proxy), None);
        assert_eq!(table.handle_record("missing"), None);
    }

    #[test]
    fn restoring_all_layers_drops_the_state() {
        let mut table = table();
        push(&mut table, 10, 100, 1000);
        push(&mut table, 10, 200, 2000);
        assert!(table.drop_target(10));
        assert!(!table.drop_target(10));
        assert!(!table.is_hooked(10));
        assert_eq!(table.base_original(10), None);
    }

    #[test]
    fn metamethod_layers_expose_replacement_and_original() {
        let mut table = table();
        let id = push(&mut table, 10, 100, 1000);
        assert_eq!(table.metamethod_target(id), Some((100, 0x1000 + 10)));
        assert_eq!(table.metamethod_target(id + 100), None);
    }

    #[test]
    fn removing_a_layer_reinstalls_the_layer_below() {
        let mut table = table();
        push(&mut table, 10, 100, 1000);
        push(&mut table, 10, 200, 2000);
        assert_eq!(table.remove_layer(10, 2),
            Transition::Install { replacement: 100, environment: None });
        assert!(table.is_hooked(10));
        assert_eq!(table.remove_layer(10, 1), Transition::Detached { restored: true });
        assert!(!table.is_hooked(10));
    }
}
