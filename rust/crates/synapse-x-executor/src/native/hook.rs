use std::arch::{asm, global_asm};
use std::collections::HashMap;
use std::ffi::c_char;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::Mutex;

use guest::layout::{CLOSURE_ENV, CLOSURE_PROTO, LS_BASE, LS_BASE_CI, LS_CALL_INFO, LS_STACK,
    LS_TOP, TAG_FUNCTION, TAG_NUMBER, TAG_TABLE, TVALUE_STRIDE};
use guest::memory::{plausible_ptr, read_ptr, read_u8, read_u32, read_window, write_ptr, write_raw, write_u8};

const PUSH_CCLOSURE_RVA: usize = 0x236_554f;
const PUSH_VALUE_RVA: usize = 0x236_45cc;
const CREATE_TABLE_RVA: usize = 0x236_5184;
const SET_FIELD_RVA: usize = 0x236_4694;
const SET_TABLE_RVA: usize = 0x236_4756;
const NEW_LCLOSURE_RVA: usize = 0x245_6960;
const NEW_CCLOSURE_RVA: usize = 0x236_56aa;
const LUA_GLOBALSINDEX: i32 = -10002;
const CLOSURE_NUP: usize = 5;
const CLOSURE_IS_C: usize = 3;
const L_UPREFS: usize = 0x20;
const C_PAYLOAD: usize = 0x18;
const C_CONTINUATION: usize = 0x20;
const C_UPREFS: usize = 0x30;
const C_CALLBACK: usize = 0x28;
const MAX_UPVALUES: usize = 255;
const MAX_HOOKS: usize = 4096;
const CALL_INFO_STRIDE: usize = 0x30;
const CALL_INFO_FUNCTION: usize = 0x10;
const MAX_RESULTS_HANDOFF: usize = 65535;

static IMAGE_BASE: AtomicUsize = AtomicUsize::new(0);
static ROOTS_TABLE: AtomicUsize = AtomicUsize::new(0);
static ROOT_INDEX: AtomicU64 = AtomicU64::new(0);
static HOOKS: Mutex<Option<HashMap<usize, HookRecord>>> = Mutex::new(None);
// Permanent console hooks rewrite game print/warn closures in place. They are
// kept apart from the public hook layers so isfunctionhooked/restorefunction
// keep treating those functions as ordinary standard closures.
static CONSOLE_HOOKS: Mutex<Option<HashMap<usize, usize>>> = Mutex::new(None);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind { Lua, C }

#[derive(Clone, Copy)]
struct Closure { ptr: usize, kind: Kind, nup: usize }

#[derive(Clone, Copy)]
struct HookRecord {
    original: usize,
    replacement: usize,
    kind: Kind,
    original_root: f64,
    replacement_root: f64,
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

global_asm!(
    ".globl synapse_hook_bridge_forward",
    "synapse_hook_bridge_forward:",
    "push r12",
    "mov r12, rdi",
    "call {bridge}",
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
    ".globl synapse_hook_dispatch_forward",
    "synapse_hook_dispatch_forward:",
    "push r12",
    "mov r12, rdi",
    "call {dispatch}",
    "mov rdi, r12",
    "pop r12",
    "cmp rax, -1",
    "je 5f",
    "cmp rax, {max_results}",
    "jbe 3f",
    "jmp rax",
    "3:",
    "ret",
    "5:",
    "mov rax, -1",
    "ret",
    bridge = sym bridge_inner,
    dispatch = sym dispatch_inner,
    max_results = const MAX_RESULTS_HANDOFF,
);

unsafe extern "sysv64" {
    fn synapse_hook_bridge_forward(lua_state: usize) -> i32;
    fn synapse_hook_dispatch_forward(lua_state: usize) -> i32;
}

fn closure_at(lua_state: usize, index: usize) -> Option<Closure> {
    let base = read_ptr(lua_state + LS_BASE)?;
    let top = read_ptr(lua_state + LS_TOP)?;
    let cell = base.checked_add(index.checked_sub(1)?.checked_mul(TVALUE_STRIDE)?)?;
    if cell >= top || read_u32(cell + 12)? != TAG_FUNCTION { return None; }
    let ptr = read_ptr(cell)?;
    if !plausible_ptr(ptr) || read_u8(ptr + 1)? != TAG_FUNCTION as u8 { return None; }
    let nup = read_u8(ptr + CLOSURE_NUP)? as usize;
    if nup > MAX_UPVALUES { return None; }
    let kind = match read_u8(ptr + CLOSURE_IS_C)? { 0 => Kind::Lua, 1 => Kind::C, _ => return None };
    Some(Closure { ptr, kind, nup })
}

fn closure_from_ptr(ptr: usize) -> Option<Closure> {
    if !plausible_ptr(ptr) || read_u8(ptr + 1)? != TAG_FUNCTION as u8 { return None; }
    let nup = read_u8(ptr + CLOSURE_NUP)? as usize;
    if nup > MAX_UPVALUES { return None; }
    let kind = match read_u8(ptr + CLOSURE_IS_C)? { 0 => Kind::Lua, 1 => Kind::C, _ => return None };
    Some(Closure { ptr, kind, nup })
}

fn restore_top(lua_state: usize, offset: usize) {
    if let Some(stack) = read_ptr(lua_state + LS_STACK) {
        if let Some(top) = stack.checked_add(offset) {
            let _ = write_ptr(lua_state + LS_TOP, top);
        }
    }
}

fn push_clone(lua_state: usize, source: Closure) -> Option<usize> {
    let image = IMAGE_BASE.load(Ordering::Acquire);
    let stack = read_ptr(lua_state + LS_STACK)?;
    let top = read_ptr(lua_state + LS_TOP)?;
    let offset = top.checked_sub(stack)?;
    let push: unsafe extern "sysv64" fn(usize, i32) =
        unsafe { std::mem::transmute(image + PUSH_VALUE_RVA) };
    guest::exec::with_guest_fs(|| unsafe { push(lua_state, 1) });
    let result = (|| {
        let top = read_ptr(lua_state + LS_TOP)?;
        let result_slot = top.checked_sub(TVALUE_STRIDE)?;
        let env = read_ptr(source.ptr + CLOSURE_ENV)?;
        let clone = match source.kind {
            Kind::Lua => {
                let proto = read_ptr(source.ptr + CLOSURE_PROTO)?;
                if !plausible_ptr(proto) { return None; }
                let allocate: unsafe extern "sysv64" fn(usize, i32, usize, usize) -> usize =
                    unsafe { std::mem::transmute(image + NEW_LCLOSURE_RVA) };
                let clone = guest::exec::with_guest_fs(|| unsafe {
                    allocate(lua_state, source.nup as i32, env, proto)
                });
                if !plausible_ptr(clone) { return None; }
                if source.nup != 0 {
                    let bytes = read_window(source.ptr + L_UPREFS, source.nup * TVALUE_STRIDE);
                    if bytes.len() != source.nup * TVALUE_STRIDE
                        || !write_raw(clone + L_UPREFS, &bytes) { return None; }
                }
                clone
            }
            Kind::C => {
                let allocate: unsafe extern "sysv64" fn(usize, i32, usize) -> usize =
                    unsafe { std::mem::transmute(image + NEW_CCLOSURE_RVA) };
                let clone = guest::exec::with_guest_fs(|| unsafe {
                    allocate(lua_state, source.nup as i32, env)
                });
                if !plausible_ptr(clone) { return None; }
                let length = C_UPREFS + source.nup * TVALUE_STRIDE - C_PAYLOAD;
                let bytes = read_window(source.ptr + C_PAYLOAD, length);
                if bytes.len() != length || !write_raw(clone + C_PAYLOAD, &bytes) { return None; }
                clone
            }
        };
        let header = read_window(source.ptr + 3, 3);
        if header.len() != 3 || !write_raw(clone + 3, &header) { return None; }
        let preload = read_u8(source.ptr + 6)?;
        if !write_u8(clone + 6, preload) { return None; }
        if !write_ptr(result_slot, clone) { return None; }
        Some(clone)
    })();
    if result.is_none() { restore_top(lua_state, offset); }
    result
}

fn copy_execution(source: Closure, target: Closure, capacity: usize) -> bool {
    if source.kind != target.kind || source.nup > capacity { return false; }
    let header = read_window(source.ptr + 3, 3);
    if header.len() != 3 { return false; }
    let Some(env) = read_ptr(source.ptr + CLOSURE_ENV).filter(|&ptr| plausible_ptr(ptr)) else {
        return false;
    };
    let (start, length) = match source.kind {
        Kind::Lua => (CLOSURE_PROTO, 8 + source.nup * TVALUE_STRIDE),
        Kind::C => (C_PAYLOAD, C_UPREFS + source.nup * TVALUE_STRIDE - C_PAYLOAD),
    };
    let body = read_window(source.ptr + start, length);
    if body.len() != length { return false; }
    write_raw(target.ptr + start, &body)
        && write_ptr(target.ptr + CLOSURE_ENV, env)
        && write_raw(target.ptr + 3, &header)
}

fn root_closure(lua_state: usize, closure: usize) -> Option<f64> {
    let image = IMAGE_BASE.load(Ordering::Acquire);
    let table = ROOTS_TABLE.load(Ordering::Acquire);
    if image == 0 || !plausible_ptr(table) || !plausible_ptr(closure) { return None; }
    let index = ROOT_INDEX.fetch_add(1, Ordering::AcqRel).wrapping_add(1);
    let index = (index & 0x001f_ffff_ffff_ffff) as f64;
    let mut key = [0u8; TVALUE_STRIDE];
    key[..8].copy_from_slice(&index.to_bits().to_le_bytes());
    key[12..16].copy_from_slice(&TAG_NUMBER.to_le_bytes());
    let mut value = [0u8; TVALUE_STRIDE];
    value[..8].copy_from_slice(&closure.to_le_bytes());
    value[12..16].copy_from_slice(&TAG_FUNCTION.to_le_bytes());
    let mut table_cell = [0u8; TVALUE_STRIDE];
    table_cell[..8].copy_from_slice(&table.to_le_bytes());
    table_cell[12..16].copy_from_slice(&TAG_TABLE.to_le_bytes());
    let set: unsafe extern "sysv64" fn(usize, *const u8, *const u8, *const u8) =
        unsafe { std::mem::transmute(image + SET_TABLE_RVA) };
    guest::exec::with_guest_fs(|| unsafe {
        set(lua_state, table_cell.as_ptr(), key.as_ptr(), value.as_ptr());
    });
    Some(index)
}

fn unroot_closure(lua_state: usize, index: f64) {
    let image = IMAGE_BASE.load(Ordering::Acquire);
    let table = ROOTS_TABLE.load(Ordering::Acquire);
    if image == 0 || !plausible_ptr(table) || !index.is_finite() { return; }
    let mut key = [0u8; TVALUE_STRIDE];
    key[..8].copy_from_slice(&index.to_bits().to_le_bytes());
    key[12..16].copy_from_slice(&TAG_NUMBER.to_le_bytes());
    let value = [0u8; TVALUE_STRIDE];
    let mut table_cell = [0u8; TVALUE_STRIDE];
    table_cell[..8].copy_from_slice(&table.to_le_bytes());
    table_cell[12..16].copy_from_slice(&TAG_TABLE.to_le_bytes());
    let set: unsafe extern "sysv64" fn(usize, *const u8, *const u8, *const u8) =
        unsafe { std::mem::transmute(image + SET_TABLE_RVA) };
    guest::exec::with_guest_fs(|| unsafe {
        set(lua_state, table_cell.as_ptr(), key.as_ptr(), value.as_ptr());
    });
}

fn frame_function_closure(lua_state: usize, frame: usize) -> Option<usize> {
    let slot = read_ptr(frame + CALL_INFO_FUNCTION).filter(|&p| plausible_ptr(p))?;
    let stack = read_ptr(lua_state + LS_STACK)?;
    let top = read_ptr(lua_state + LS_TOP)?;
    if slot < stack || slot >= top || (slot - stack) % TVALUE_STRIDE != 0 { return None; }
    if read_u32(slot + 12)? != TAG_FUNCTION { return None; }
    let closure = read_ptr(slot)?;
    (plausible_ptr(closure) && read_u8(closure + 1) == Some(TAG_FUNCTION as u8)).then_some(closure)
}

fn find_hooked(lua_state: usize, kind: Kind) -> Option<HookRecord> {
    let ci = read_ptr(lua_state + LS_CALL_INFO)?;
    let base_ci = read_ptr(lua_state + LS_BASE_CI)?;
    if !plausible_ptr(ci) || !plausible_ptr(base_ci) || ci < base_ci { return None; }
    let distance = ci - base_ci;
    if distance % CALL_INFO_STRIDE != 0 || distance / CALL_INFO_STRIDE > 528 { return None; }
    let hooks = HOOKS.lock().unwrap_or_else(|poison| poison.into_inner());
    let entries = hooks.as_ref()?;
    let mut frame = ci;
    loop {
        if let Some(closure) = frame_function_closure(lua_state, frame) {
            if let Some(record) = entries.get(&closure) {
                if record.kind == kind { return Some(*record); }
            }
        }
        if frame <= base_ci { break; }
        match frame.checked_sub(CALL_INFO_STRIDE) {
            Some(previous) => frame = previous,
            None => break,
        }
    }
    None
}

fn find_console_hooked(lua_state: usize) -> Option<usize> {
    let ci = read_ptr(lua_state + LS_CALL_INFO)?;
    let base_ci = read_ptr(lua_state + LS_BASE_CI)?;
    if !plausible_ptr(ci) || !plausible_ptr(base_ci) || ci < base_ci { return None; }
    let distance = ci - base_ci;
    if distance % CALL_INFO_STRIDE != 0 || distance / CALL_INFO_STRIDE > 528 { return None; }
    let guard = CONSOLE_HOOKS.lock().unwrap_or_else(|poison| poison.into_inner());
    let entries = guard.as_ref()?;
    if entries.is_empty() { return None; }
    let mut frame = ci;
    loop {
        if let Some(closure) = frame_function_closure(lua_state, frame) {
            if let Some(&replacement) = entries.get(&closure) { return Some(replacement); }
        }
        if frame <= base_ci { break; }
        match frame.checked_sub(CALL_INFO_STRIDE) {
            Some(previous) => frame = previous,
            None => break,
        }
    }
    None
}

pub(crate) fn is_console_hooked(closure: usize) -> bool {
    CONSOLE_HOOKS.lock().unwrap_or_else(|poison| poison.into_inner())
        .as_ref().is_some_and(|entries| entries.contains_key(&closure))
}

unsafe extern "sysv64" fn bridge_inner(lua_state: usize) -> usize {
    let _fs = FsRestore::new();
    if let Some(record) = find_hooked(lua_state, Kind::C) {
        return crate::native::newcclosure::invoke_closure(lua_state, record.replacement);
    }
    if let Some(replacement) = find_console_hooked(lua_state) {
        return crate::native::newcclosure::invoke_closure(lua_state, replacement);
    }
    0
}

unsafe extern "sysv64" fn install_console_hook(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let (Some(target), Some(replacement)) = (closure_at(lua_state, 1), closure_at(lua_state, 2))
        else { return 0; };
    if target.kind != Kind::C || target.ptr == replacement.ptr { return 0; }
    let continuation = crate::native::newcclosure::yieldable_continuation();
    if continuation == 0 { return 0; }
    let Some(old_top) = read_ptr(lua_state + LS_TOP) else { return 0; };
    if push_clone(lua_state, target).is_none() { return 0; }
    {
        let mut guard = CONSOLE_HOOKS.lock().unwrap_or_else(|poison| poison.into_inner());
        guard.get_or_insert_with(HashMap::new).insert(target.ptr, replacement.ptr);
    }
    let installed = write_ptr(target.ptr + C_CALLBACK,
            synapse_hook_bridge_forward as *const () as usize)
        && write_ptr(target.ptr + C_CONTINUATION, continuation);
    if !installed {
        CONSOLE_HOOKS.lock().unwrap_or_else(|poison| poison.into_inner())
            .as_mut().map(|entries| entries.remove(&target.ptr));
        restore_top(lua_state, old_top.saturating_sub(read_ptr(lua_state + LS_STACK).unwrap_or(0)));
        return 0;
    }
    1
}

unsafe extern "sysv64" fn dispatch_inner(lua_state: usize) -> usize {
    let _fs = FsRestore::new();
    let Some(record) = find_hooked(lua_state, Kind::Lua) else { return 0; };
    crate::native::newcclosure::invoke_closure(lua_state, record.replacement)
}

unsafe extern "sysv64" fn clonefunction(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let Some(source) = closure_at(lua_state, 1) else { return 0; };
    let source = {
        let hooks = HOOKS.lock().unwrap_or_else(|poison| poison.into_inner());
        if let Some(record) = hooks.as_ref().and_then(|entries| entries.get(&source.ptr)).copied() {
            match closure_from_ptr(record.replacement) {
                Some(closure) => closure,
                None => return 0,
            }
        } else { source }
    };
    i32::from(push_clone(lua_state, source).is_some())
}

unsafe extern "sysv64" fn hookfunction_raw(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let (Some(target), Some(replacement)) = (closure_at(lua_state, 1), closure_at(lua_state, 2))
        else { return 0; };
    if target.ptr == replacement.ptr { return 0; }
    let dispatcher = closure_at(lua_state, 3)
        .filter(|closure| closure.kind == Kind::Lua && closure.nup == 0);
    let existing = {
        let hooks = HOOKS.lock().unwrap_or_else(|poison| poison.into_inner());
        if hooks.as_ref().is_some_and(|entries| entries.len() >= MAX_HOOKS && !entries.contains_key(&target.ptr)) {
            return 0;
        }
        hooks.as_ref().and_then(|entries| entries.get(&target.ptr)).copied()
    };
    let capacity = existing.and_then(|record| closure_from_ptr(record.original))
        .map(|closure| closure.nup).unwrap_or(target.nup);
    let direct_lua = target.kind == Kind::Lua && replacement.kind == Kind::Lua
        && replacement.nup <= capacity;
    if target.kind == Kind::Lua && !direct_lua && dispatcher.is_none() {
        return 0;
    }
    // The returned handle behaves like a fresh function with the previous implementation.
    let previous_source = if let Some(record) = existing {
        match closure_from_ptr(record.replacement) {
            Some(closure) => closure,
            None => return 0,
        }
    } else { target };
    let Some(original) = push_clone(lua_state, previous_source) else { return 0; };
    let Some(replacement_root) = root_closure(lua_state, replacement.ptr) else {
        return 0;
    };
    if let Some(record) = existing {
        if target.kind == Kind::Lua {
            let applied = if direct_lua {
                copy_execution(replacement, target, capacity)
            } else if let Some(dispatcher) = dispatcher {
                copy_execution(dispatcher, target, capacity)
            } else { false };
            if !applied {
                unroot_closure(lua_state, replacement_root);
                return 0;
            }
        }
        let mut hooks = HOOKS.lock().unwrap_or_else(|poison| poison.into_inner());
        if let Some(record_new) = hooks.as_mut().and_then(|entries| entries.get_mut(&target.ptr)) {
            let old_root = record_new.replacement_root;
            record_new.replacement = replacement.ptr;
            record_new.replacement_root = replacement_root;
            unroot_closure(lua_state, old_root);
            return 1;
        }
        unroot_closure(lua_state, record.replacement_root);
        return 0;
    }
    let Some(record) = closure_from_ptr(target.ptr) else { unroot_closure(lua_state, replacement_root); return 0; };
    let Some(original_root) = root_closure(lua_state, original) else {
        unroot_closure(lua_state, replacement_root);
        return 0;
    };
    let applied = match target.kind {
        Kind::Lua => {
            if direct_lua {
                copy_execution(replacement, record, capacity)
            } else if let Some(dispatcher) = dispatcher {
                copy_execution(dispatcher, record, capacity)
            } else { false }
        }
        Kind::C => {
            let bridge = synapse_hook_bridge_forward as *const () as usize;
            let continuation = crate::native::newcclosure::yieldable_continuation();
            continuation != 0
                && write_ptr(record.ptr + C_CALLBACK, bridge)
                && write_ptr(record.ptr + C_CONTINUATION, continuation)
        }
    };
    if !applied {
        unroot_closure(lua_state, replacement_root);
        unroot_closure(lua_state, original_root);
        return 0;
    }
    let mut hooks = HOOKS.lock().unwrap_or_else(|poison| poison.into_inner());
    hooks.get_or_insert_with(HashMap::new).insert(target.ptr, HookRecord {
        original, replacement: replacement.ptr, kind: target.kind,
        original_root, replacement_root,
    });
    1
}

unsafe extern "sysv64" fn restorefunction_raw(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let restored = (|| {
        let target = closure_at(lua_state, 1)?;
        let record = {
            let hooks = HOOKS.lock().unwrap_or_else(|poison| poison.into_inner());
            hooks.as_ref()?.get(&target.ptr).copied()?
        };
        let original = closure_from_ptr(record.original)?;
        if !copy_execution(original, target, original.nup) { return None; }
        {
            let mut hooks = HOOKS.lock().unwrap_or_else(|poison| poison.into_inner());
            hooks.as_mut()?.remove(&target.ptr);
        }
        unroot_closure(lua_state, record.replacement_root);
        unroot_closure(lua_state, record.original_root);
        Some(())
    })().is_some();
    let Some(top) = read_ptr(lua_state + LS_TOP) else { return 0; };
    let mut cell = [0u8; TVALUE_STRIDE];
    cell[..8].copy_from_slice(&(restored as u64).to_le_bytes());
    cell[12..].copy_from_slice(&1u32.to_le_bytes());
    if write_raw(top, &cell) && write_ptr(lua_state + LS_TOP, top + TVALUE_STRIDE) { 1 } else { 0 }
}

unsafe extern "sysv64" fn isfunctionhooked(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let hooked = closure_at(lua_state, 1).is_some_and(|target| {
        HOOKS.lock().unwrap_or_else(|poison| poison.into_inner()).as_ref()
            .is_some_and(|entries| entries.contains_key(&target.ptr))
    });
    let Some(top) = read_ptr(lua_state + LS_TOP) else { return 0; };
    let mut cell = [0u8; TVALUE_STRIDE];
    cell[..8].copy_from_slice(&u64::from(hooked).to_le_bytes());
    cell[12..16].copy_from_slice(&1u32.to_le_bytes());
    if write_raw(top, &cell) && write_ptr(lua_state + LS_TOP, top + TVALUE_STRIDE) { 1 } else { 0 }
}

pub fn register() -> Result<(), String> {
    let snapshot = guest::exec::ready_snapshot()?;
    let top_before = read_ptr(snapshot.lua_state + LS_TOP)
        .filter(|&p| plausible_ptr(p)).ok_or("hook root table stack is unavailable")?;
    let create: unsafe extern "sysv64" fn(usize, i32, i32) =
        unsafe { std::mem::transmute(snapshot.image_base + CREATE_TABLE_RVA) };
    let set_field: unsafe extern "sysv64" fn(usize, i32, *const c_char) =
        unsafe { std::mem::transmute(snapshot.image_base + SET_FIELD_RVA) };
    let push: unsafe extern "sysv64" fn(usize, unsafe extern "sysv64" fn(usize) -> i32, *const c_char, i32, usize) =
        unsafe { std::mem::transmute(snapshot.image_base + PUSH_CCLOSURE_RVA) };
    let roots = guest::exec::with_guest_fs(|| unsafe {
        create(snapshot.lua_state, 0, 0);
        let top = read_ptr(snapshot.lua_state + LS_TOP)?;
        let slot = top.checked_sub(TVALUE_STRIDE)?;
        if read_u32(slot + 12) != Some(TAG_TABLE) { return None; }
        let table = read_ptr(slot).filter(|&p| plausible_ptr(p))?;
        set_field(snapshot.lua_state, LUA_GLOBALSINDEX, c"__synx_hook_roots".as_ptr());
        Some(table)
    }).ok_or("could not create hook root table")?;
    let _ = write_ptr(snapshot.lua_state + LS_TOP, top_before);
    IMAGE_BASE.store(snapshot.image_base, Ordering::Release);
    ROOTS_TABLE.store(roots, Ordering::Release);
    ROOT_INDEX.store(0, Ordering::Release);
    *HOOKS.lock().unwrap_or_else(|poison| poison.into_inner()) = Some(HashMap::new());
    *CONSOLE_HOOKS.lock().unwrap_or_else(|poison| poison.into_inner()) = Some(HashMap::new());
    let continuation = crate::native::newcclosure::yieldable_continuation();
    if continuation == 0 { return Err("yieldable continuation is unavailable for hooks".into()); }
    guest::exec::with_guest_fs(|| unsafe {
        for (name, callback, cont) in [
            (c"clonefunction", clonefunction as unsafe extern "sysv64" fn(usize) -> i32, 0usize),
            (c"__synx_hookfunction_raw", hookfunction_raw as unsafe extern "sysv64" fn(usize) -> i32, 0usize),
            (c"__synx_restorefunction_raw", restorefunction_raw as unsafe extern "sysv64" fn(usize) -> i32, 0usize),
            (c"__synx_console_hook_raw", install_console_hook as unsafe extern "sysv64" fn(usize) -> i32, 0usize),
            (c"__synx_lua_dispatch", synapse_hook_dispatch_forward, continuation),
            (c"isfunctionhooked", isfunctionhooked as unsafe extern "sysv64" fn(usize) -> i32, 0usize),
        ] {
            push(snapshot.lua_state, callback, name.as_ptr(), 0, cont);
            set_field(snapshot.lua_state, LUA_GLOBALSINDEX, name.as_ptr());
        }
        // Root both bridge entry points through the executor globals.
        let _ = synapse_hook_bridge_forward as *const () as usize;
    });
    Ok(())
}
