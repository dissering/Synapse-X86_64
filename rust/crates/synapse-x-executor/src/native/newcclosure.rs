                                                                
   
                                                                                 
                                                                                  
                                                                              

use std::arch::{asm, global_asm};
use std::cell::Cell;
use std::ffi::c_char;
use std::sync::atomic::{AtomicUsize, Ordering};

use guest::layout::{LS_BASE, LS_TOP, TAG_FUNCTION, TAG_STRING, TSTRING_DATA, TSTRING_LEN, TVALUE_STRIDE};
pub(crate) const MAX_BRIDGE_RESULTS: usize = 65535;
use guest::memory::{plausible_ptr, read_ptr, read_raw, read_u32, read_u8, read_window, write_ptr, write_raw};

const PUSH_CCLOSURE_RVA: usize = 0x236_554f;
const SET_FIELD_RVA: usize = 0x236_4694;
const LUA_PCALLYIELDABLE_RVA: usize = 0x24C_876D;
const LUA_PCALLYIELDABLE_BYTES: [u8; 16] = [
    0x55, 0x48, 0x89, 0xe5, 0x41, 0x57, 0x41, 0x56, 0x53, 0x48, 0x83, 0xec, 0x18, 0x89, 0xc8, 0x48,
];
const LUA_MULTRET: i32 = -1;
const C_UPREFS_OFFSET: usize = 0x30;
const CLOSURE_IS_C: usize = 3;
                                                                      
                                                                           
                                                                             
const LUA_RUNTIME_ERROR_RVA: usize = 0x352_f119;
const LUA_RUNTIME_ERROR_BYTES: [u8; 14] = [
    0x55, 0x48, 0x89, 0xe5, 0xbe, 0x02, 0x00, 0x00, 0x00,
    0xe8, 0xe7, 0x8a, 0x31, 0xff,
];
const LUA_THROW_RVA: usize = 0x284_7c0e;
const LUA_THROW_BYTES: [u8; 17] = [
    0x55, 0x48, 0x89, 0xe5, 0x41, 0x56, 0x53, 0x89, 0xf3,
    0x49, 0x89, 0xfe, 0xbf, 0x18, 0x00, 0x00, 0x00,
];
const LUA_GLOBALSINDEX: i32 = -10002;
const MAX_ARGUMENTS: usize = 1024;
static IMAGE_BASE: AtomicUsize = AtomicUsize::new(0);
static DIRECT_PCALL: AtomicUsize = AtomicUsize::new(0);
static SYNCHRONOUS_CALL: AtomicUsize = AtomicUsize::new(0);
static GUEST_RUNTIME_ERROR: AtomicUsize = AtomicUsize::new(0);
static YIELDABLE_CONTINUATION: AtomicUsize = AtomicUsize::new(0);
thread_local! {
    static SYNC_CALL_DEPTH: Cell<u32> = const { Cell::new(0) };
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
    ".globl synapse_newcclosure_forward",
    "synapse_newcclosure_forward:",
    "push r12",
    "mov r12, rdi",
    "call {inner}",
    "mov rdi, r12",
    "pop r12",
    "cmp rax, -1",
    "je 3f",
    "cmp rax, {max_results}",
    "jbe 2f",
    "jmp rax",
    "2:",
    "ret",
    "3:",
    "mov rax, -1",
    "ret",
    inner = sym forward_inner,
    max_results = const MAX_ARGUMENTS,
);

unsafe extern "sysv64" {
    fn synapse_newcclosure_forward(lua_state: usize) -> i32;
}

fn arg_count(lua_state: usize) -> Option<usize> {
    let base = read_ptr(lua_state + LS_BASE)?;
    let top = read_ptr(lua_state + LS_TOP)?;
    let bytes = top.checked_sub(base)?;
    if !plausible_ptr(base) || bytes % TVALUE_STRIDE != 0 { return None; }
    Some(bytes / TVALUE_STRIDE)
}

pub(crate) fn yieldable_continuation() -> usize {
    YIELDABLE_CONTINUATION.load(Ordering::Acquire)
}

pub(crate) fn runtime_error_address() -> usize {
    GUEST_RUNTIME_ERROR.load(Ordering::Acquire)
}

pub(crate) fn synchronous_call_active() -> bool {
    SYNC_CALL_DEPTH.with(|depth| depth.get() > 0)
}

pub(crate) fn completed_result_count(lua_state: usize) -> i32 {
    arg_count(lua_state).filter(|&n| n <= MAX_BRIDGE_RESULTS)
        .map(|n| n as i32).unwrap_or(0)
}

unsafe extern "sysv64" fn yieldable_continue_inner(lua_state: usize, status: i32) -> i32 {
    let _fs = FsRestore::new();
    if status != 0 {
        return if synchronous_call_active() { -2 } else { -3 };
    }
    completed_result_count(lua_state)
}

pub(crate) fn yieldable_call(lua_state: usize, closure: usize) -> usize {
    let _fs = FsRestore::new();
    let Some(base) = read_ptr(lua_state + LS_BASE).filter(|&p| plausible_ptr(p)) else { return 0; };
    let Some(top) = read_ptr(lua_state + LS_TOP) else { return 0; };
    if top < base || (top - base) % TVALUE_STRIDE != 0 { return 0; }
    let arguments = (top - base) / TVALUE_STRIDE;
    if arguments > MAX_ARGUMENTS || !plausible_ptr(closure) { return 0; }
    let image = IMAGE_BASE.load(Ordering::Acquire);
    if image == 0 || YIELDABLE_CONTINUATION.load(Ordering::Acquire) == 0 { return 0; }
    let mut cell = [0u8; TVALUE_STRIDE];
    cell[..8].copy_from_slice(&closure.to_le_bytes());
    cell[12..16].copy_from_slice(&TAG_FUNCTION.to_le_bytes());
    if arguments != 0 {
        unsafe {
            std::ptr::copy(base as *const u8,
                base.checked_add(TVALUE_STRIDE).unwrap_or(0) as *mut u8,
                arguments * TVALUE_STRIDE);
        }
    }
    if !write_raw(base, &cell) { return 0; }
    if !write_ptr(lua_state + LS_TOP, base + (arguments + 1) * TVALUE_STRIDE) { return 0; }
    let call_yieldable: unsafe extern "sysv64" fn(usize, i32, i32, i32) -> i32 =
        unsafe { std::mem::transmute(image + LUA_PCALLYIELDABLE_RVA) };
    SYNC_CALL_DEPTH.with(|depth| depth.set(depth.get().saturating_add(1)));
    let result = guest::exec::with_guest_fs(|| elixir_win::guard::guarded(
        || unsafe { call_yieldable(lua_state, arguments as i32, LUA_MULTRET, 0) },
        |_| i32::MIN,
    ));
    SYNC_CALL_DEPTH.with(|depth| depth.set(depth.get().saturating_sub(1)));
    if result == i32::MIN { return 0; }
    if result == -2 { return runtime_error_address(); }
    if result == -1 { return usize::MAX; }
    if result < 0 { return 0; }
    result as usize
}

pub(crate) fn invoke_closure(lua_state: usize, closure: usize) -> usize {
    yieldable_call(lua_state, closure)
}

unsafe extern "sysv64" fn forward_inner(lua_state: usize) -> usize {
    let _fs = FsRestore::new();
    let Some(base) = read_ptr(lua_state + LS_BASE).filter(|&p| plausible_ptr(p)) else { return 0; };
    let Some(top) = read_ptr(lua_state + LS_TOP) else { return 0; };
    if top < base || (top - base) % TVALUE_STRIDE != 0 { return 0; }
    let arguments = (top - base) / TVALUE_STRIDE;
    if arguments > MAX_ARGUMENTS { return 0; }
    let Some(function_slot) = base.checked_sub(TVALUE_STRIDE) else { return 0; };
    let Some(closure) = read_ptr(function_slot).filter(|&p| plausible_ptr(p)) else { return 0; };
    if read_u8(closure + CLOSURE_IS_C) != Some(1) { return 0; }
    let upvalue = read_window(closure + C_UPREFS_OFFSET, TVALUE_STRIDE);
    if upvalue.len() != TVALUE_STRIDE
        || u32::from_le_bytes(upvalue[12..16].try_into().unwrap()) != TAG_FUNCTION {
        return 0;
    }
    let target = usize::from_le_bytes(upvalue[..8].try_into().unwrap());
    yieldable_call(lua_state, target)
}

unsafe extern "sysv64" fn newcclosure(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let arguments = arg_count(lua_state);
    if arguments != Some(1) && arguments != Some(2) { return 0; }
    let Some(base) = read_ptr(lua_state + LS_BASE) else { return 0; };
    if read_u32(base + 12) != Some(TAG_FUNCTION) { return 0; }
    let image = IMAGE_BASE.load(Ordering::Acquire);
    if image == 0 { return 0; }
    let continuation = YIELDABLE_CONTINUATION.load(Ordering::Acquire);
    if continuation == 0 { return 0; }
    let mut debug_name = None;
    if arguments == Some(2) {
        let cell = base.wrapping_add(TVALUE_STRIDE);
        if read_u32(cell + 12) == Some(TAG_STRING) {
            if let Some(string) = read_ptr(cell).filter(|&p| plausible_ptr(p)) {
                if let Some(length) = read_u32(string + TSTRING_LEN).map(|n| n as usize)
                    .filter(|&n| n <= 4096) {
                    let mut bytes = vec![0u8; length + 1];
                    if length == 0 || read_raw(string + TSTRING_DATA, &mut bytes[..length]) {
                        debug_name = Some(bytes);
                    }
                }
            }
        }
    }
    // Only the callback is consumed as the bridge upvalue; the optional name
    // stays outside the C closure stack frame.
    if !write_ptr(lua_state + LS_TOP, base + TVALUE_STRIDE) { return 0; }
    let name = debug_name.as_ref().map_or(c"newcclosure".as_ptr(), |bytes| bytes.as_ptr().cast());
    let push: unsafe extern "sysv64" fn(usize, unsafe extern "sysv64" fn(usize) -> i32, *const c_char, i32, usize) =
        unsafe { std::mem::transmute(image + PUSH_CCLOSURE_RVA) };
    unsafe { push(lua_state, synapse_newcclosure_forward, name, 1, continuation) };
    // isnewcclosure lives in debug.rs; mark the result here so the Lua wrapper
    // no longer has to.
    if let Some(result) = read_ptr(lua_state + LS_TOP)
        .and_then(|top| top.checked_sub(TVALUE_STRIDE))
        .and_then(crate::native::support::read_cell) {
        let _ = crate::native::debug::mark_new_cclosure(lua_state, &result);
    }
    1
}

pub fn register() -> Result<(), String> {
    let snapshot = guest::exec::ready_snapshot()?;
    let pcall_yieldable = snapshot.image_base.checked_add(LUA_PCALLYIELDABLE_RVA)
        .filter(|&address| read_window(address, LUA_PCALLYIELDABLE_BYTES.len()) == LUA_PCALLYIELDABLE_BYTES)
        .ok_or("guest lua_pcallyieldable does not match build 25104")?;
    let throw = snapshot.image_base.checked_add(LUA_RUNTIME_ERROR_RVA)
        .filter(|&address| read_window(address, LUA_RUNTIME_ERROR_BYTES.len()) == LUA_RUNTIME_ERROR_BYTES)
        .ok_or("guest runtime-error throw does not match build 25104")?;
    let direct_throw = snapshot.image_base.checked_add(LUA_THROW_RVA)
        .filter(|&address| read_window(address, LUA_THROW_BYTES.len()) == LUA_THROW_BYTES)
        .ok_or("guest luaD_throw does not match build 25104")?;
                                                                         
    if throw.checked_add(LUA_RUNTIME_ERROR_BYTES.len())
        .and_then(|next| next.checked_sub(0x00ce_7519)) != Some(direct_throw) {
        return Err("guest runtime-error throw call target changed".into());
    }
    let mut page = guest::abi::ThunkPage::new()
        .ok_or("yieldable continuation thunk is unavailable")?;
    let continuation = page.yieldable_continuation(
        yieldable_continue_inner as *const () as usize, throw)
        .ok_or("yieldable continuation thunk could not be emitted")?;
    let _ = pcall_yieldable;
    IMAGE_BASE.store(snapshot.image_base, Ordering::Release);
    DIRECT_PCALL.store(snapshot.direct_pcall, Ordering::Release);
    SYNCHRONOUS_CALL.store(snapshot.synchronous_call, Ordering::Release);
    GUEST_RUNTIME_ERROR.store(throw, Ordering::Release);
    YIELDABLE_CONTINUATION.store(continuation, Ordering::Release);
    guest::exec::with_guest_fs(|| unsafe {
        let push: unsafe extern "sysv64" fn(usize, unsafe extern "sysv64" fn(usize) -> i32, *const c_char, i32, usize) =
            std::mem::transmute(snapshot.image_base + PUSH_CCLOSURE_RVA);
        let set: unsafe extern "sysv64" fn(usize, i32, *const c_char) =
            std::mem::transmute(snapshot.image_base + SET_FIELD_RVA);
        push(snapshot.lua_state, newcclosure, c"newcclosure".as_ptr(), 0, 0);
        set(snapshot.lua_state, LUA_GLOBALSINDEX, c"newcclosure".as_ptr());
        push(snapshot.lua_state, newcclosure, c"__synx_newcclosure_raw".as_ptr(), 0, 0);
        set(snapshot.lua_state, LUA_GLOBALSINDEX, c"__synx_newcclosure_raw".as_ptr());
        Ok(())
    })
}
