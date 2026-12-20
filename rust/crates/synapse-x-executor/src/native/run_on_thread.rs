                                                                         
                                                                        
use std::{arch::asm, cell::Cell, ffi::c_char, sync::{Mutex, atomic::{AtomicUsize, Ordering}}};

use guest::{Guest, layout::{CLOSURE_ENV, LS_BASE, LS_BASE_CI, LS_CALL_INFO,
    LS_CI_LIMIT, LS_GLOBAL, LS_GLOBALS, LS_STACK, LS_STACK_LAST, LS_STATUS,
    LS_TOP, TAG_FUNCTION, TAG_STRING, TAG_TABLE, TAG_THREAD, TSTRING_DATA,
    TSTRING_LEN, TVALUE_STRIDE}, memory::{plausible_ptr, read_ptr, read_raw,
    read_u32, read_u8, write_ptr, write_raw}};

const PUSH_CCLOSURE_RVA: usize = 0x236_554f;
const SET_FIELD_RVA: usize = 0x236_4694;
const CALLHOOK_RVA: usize = 0x353_7dca;
const LUA_GLOBALSINDEX: i32 = -10002;
const CALLINFO_STRIDE: usize = 0x30;
const CALLINFO_FUNCTION: usize = 0x10;
const YIELDED_STATUS: u8 = 1;
const MAX_SOURCE: usize = 256 * 1024;
const MAX_ARGUMENTS: usize = 64;
const MAX_ERROR: usize = 4096;
const CALLHOOK_PREFIX: [u8; 24] = [
    0x55,0x48,0x89,0xe5,0x41,0x57,0x41,0x56,
    0x41,0x55,0x41,0x54,0x53,0x48,0x81,0xec,
    0x78,0x01,0x00,0x00,0x49,0x89,0xd1,0x49,
];

static IMAGE_BASE: AtomicUsize = AtomicUsize::new(0);
static DATA_MODEL: AtomicUsize = AtomicUsize::new(0);
static ROOT_STATE: AtomicUsize = AtomicUsize::new(0);
static GLOBAL_STATE: AtomicUsize = AtomicUsize::new(0);
static DIRECT_PCALL: AtomicUsize = AtomicUsize::new(0);
static SYNCHRONOUS_CALL: AtomicUsize = AtomicUsize::new(0);
static SNAPSHOT: Mutex<Option<guest::exec::Snapshot>> = Mutex::new(None);
thread_local! { static HOOK_CONTEXT: Cell<*mut HookContext> = const { Cell::new(std::ptr::null_mut()) }; }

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

#[repr(C)]
struct CallS { function: usize, results: i32, padding: i32 }

struct HookContext {
    target: usize,
    function_offset: usize,
    argument_count: usize,
    entered: bool,
    faulted: bool,
    status: i32,
    error: String,
}

struct RestoreTop { state: usize, offset: usize, active: bool }
impl Drop for RestoreTop {
    fn drop(&mut self) { if self.active { let _ = restore_top(self.state, self.offset); } }
}

fn restore_top(state: usize, offset: usize) -> bool {
    read_ptr(state + LS_STACK).filter(|&p| plausible_ptr(p))
        .and_then(|stack| stack.checked_add(offset))
        .is_some_and(|top| write_ptr(state + LS_TOP, top)
            && read_ptr(state + LS_TOP) == Some(top))
}

fn verified_code(image: usize) -> bool {
    let mut actual = [0u8; CALLHOOK_PREFIX.len()];
    image.checked_add(CALLHOOK_RVA).is_some_and(|address| read_raw(address, &mut actual))
        && actual == CALLHOOK_PREFIX
}

fn cell(state: usize, index: usize) -> Option<usize> {
    let base = read_ptr(state + LS_BASE).filter(|&p| plausible_ptr(p))?;
    let top = read_ptr(state + LS_TOP)?;
    let slot = base.checked_add(index.checked_mul(TVALUE_STRIDE)?)?;
    (top >= slot.checked_add(TVALUE_STRIDE)? && (top - base) % TVALUE_STRIDE == 0)
        .then_some(slot)
}

fn argument_count(state: usize) -> Option<usize> {
    let base = read_ptr(state + LS_BASE).filter(|&p| plausible_ptr(p))?;
    let top = read_ptr(state + LS_TOP).filter(|&p| p >= base)?;
    ((top - base) % TVALUE_STRIDE == 0).then_some((top - base) / TVALUE_STRIDE)
}

fn push_cell(state: usize, value: u64, tag: u32) -> i32 {
    let Some(top) = read_ptr(state + LS_TOP).filter(|&p| plausible_ptr(p)) else { return 0; };
    let mut cell = [0u8; TVALUE_STRIDE];
    cell[..8].copy_from_slice(&value.to_le_bytes());
    cell[12..16].copy_from_slice(&tag.to_le_bytes());
    if write_raw(top, &cell) && write_ptr(state + LS_TOP, top + TVALUE_STRIDE) { 1 } else { 0 }
}

fn push_error(state: usize, message: &str) -> i32 {
    if push_cell(state, 0, 0) == 0 { return 0; }
    if crate::native::fs::push_bytes(state, message.as_bytes()) == 1 { 2 } else { 1 }
}

fn caller_environment(caller: usize) -> Result<usize, String> {
    let base_ci = read_ptr(caller + LS_BASE_CI).filter(|&p| plausible_ptr(p))
        .ok_or("runonthread caller environment is unavailable")?;
    let ci = read_ptr(caller + LS_CALL_INFO).filter(|&p| plausible_ptr(p))
        .ok_or("runonthread caller environment is unavailable")?;
    let ci_limit = read_ptr(caller + LS_CI_LIMIT).filter(|&p| plausible_ptr(p))
        .ok_or("runonthread caller environment is unavailable")?;
    let distance = ci.checked_sub(base_ci)
        .filter(|&n| n > CALLINFO_STRIDE && n % CALLINFO_STRIDE == 0)
        .ok_or("runonthread caller environment is unavailable")?;
    if ci >= ci_limit || distance / CALLINFO_STRIDE > 512 {
        return Err("runonthread caller environment is unavailable".into());
    }
    let slot = read_ptr(ci - CALLINFO_STRIDE + CALLINFO_FUNCTION)
        .filter(|&p| plausible_ptr(p))
        .ok_or("runonthread caller environment is unavailable")?;
    let stack = read_ptr(caller + LS_STACK).filter(|&p| plausible_ptr(p))
        .ok_or("runonthread caller environment is unavailable")?;
    let top = read_ptr(caller + LS_TOP).ok_or("runonthread caller environment is unavailable")?;
    if slot < stack || slot >= top || (slot - stack) % TVALUE_STRIDE != 0
        || read_u32(slot + 12) != Some(TAG_FUNCTION) {
        return Err("runonthread caller environment is unavailable".into());
    }
    let closure = read_ptr(slot).filter(|&p| plausible_ptr(p))
        .ok_or("runonthread caller environment is unavailable")?;
    if read_u8(closure + 1) != Some(TAG_FUNCTION as u8) {
        return Err("runonthread caller environment is unavailable".into());
    }
    let is_c = read_u8(closure + 3).filter(|&v| v <= 1)
        .ok_or("runonthread caller environment is unavailable")?;
    let environment = (if is_c == 0 { read_ptr(closure + CLOSURE_ENV) }
        else { read_ptr(caller + LS_GLOBALS) })
        .filter(|&p| plausible_ptr(p))
        .ok_or("runonthread caller environment is unavailable")?;
    (read_u8(environment + 1) == Some(TAG_TABLE as u8))
        .then_some(environment)
        .ok_or_else(|| "runonthread caller environment is unavailable".into())
}

fn describe_error(slot: usize) -> String {
    if read_u32(slot + 12) != Some(TAG_STRING) {
        return "runonthread code raised a non-string error".into();
    }
    let Some(string) = read_ptr(slot).filter(|&p| plausible_ptr(p)) else {
        return "runonthread error object is unreadable".into();
    };
    let Some(length) = read_u32(string + TSTRING_LEN).map(|n| n as usize)
        .filter(|&n| n > 0 && n <= MAX_ERROR) else {
        return "runonthread error object is unreadable".into();
    };
    let mut bytes = vec![0; length];
    if !read_raw(string + TSTRING_DATA, &mut bytes) {
        return "runonthread error text is unreadable".into();
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

fn hook_call(context: &mut HookContext, target: usize) {
    let Some(stack) = read_ptr(target + LS_STACK).filter(|&p| plausible_ptr(p)) else {
        context.error = "runonthread target stack changed before execution".into(); return;
    };
    let Some(slot) = stack.checked_add(context.function_offset) else {
        context.error = "runonthread target stack changed before execution".into(); return;
    };
    let Some(expected_top) = slot.checked_add((context.argument_count + 1) * TVALUE_STRIDE) else {
        context.error = "runonthread target stack changed before execution".into(); return;
    };
    if read_ptr(target + LS_TOP) != Some(expected_top)
        || read_u32(slot + 12) != Some(TAG_FUNCTION) {
        context.error = "runonthread target function slot changed".into(); return;
    }
    let mut call = CallS { function: slot, results: 1, padding: 0 };
    let bridge = DIRECT_PCALL.load(Ordering::Acquire);
    let synchronous = SYNCHRONOUS_CALL.load(Ordering::Acquire);
    let mut fault = 0;
    let status = guest::exec::with_guest_fs(|| elixir_win::guard::guarded(|| unsafe {
        let call_pcall: unsafe extern "system" fn(usize, usize, usize, isize, isize) -> i32 =
            std::mem::transmute(bridge);
        call_pcall(target, synchronous, &mut call as *mut CallS as usize,
            context.function_offset as isize, 0)
    }, |code| { fault = code; i32::MIN }));
    if fault != 0 {
        context.faulted = true;
        context.error = "runonthread guest protected call faulted".into(); return;
    }
    context.status = status;
    let Some(after_stack) = read_ptr(target + LS_STACK).filter(|&p| plausible_ptr(p)) else {
        context.error = "runonthread protected call returned an unexpected stack".into(); return;
    };
    let Some(after_slot) = after_stack.checked_add(context.function_offset) else {
        context.error = "runonthread protected call returned an unexpected stack".into(); return;
    };
    if read_ptr(target + LS_TOP) != Some(after_slot + TVALUE_STRIDE) {
        context.error = "runonthread protected call returned an unexpected stack".into(); return;
    }
    if status != 0 { context.error = describe_error(after_slot); }
}

unsafe extern "sysv64" fn hook_entry(target: usize, _debug: usize) {
    let _fs = FsRestore::new();
    HOOK_CONTEXT.with(|slot| {
        let pointer = slot.replace(std::ptr::null_mut());
        if pointer.is_null() { return; }
        let context = unsafe { &mut *pointer };
        if context.target != target || context.entered { slot.set(pointer); return; }
        context.entered = true;
        hook_call(context, target);
        slot.set(pointer);
    });
}

fn invoke(caller: usize) -> Result<(), String> {
    let image = IMAGE_BASE.load(Ordering::Acquire);
    let root = ROOT_STATE.load(Ordering::Acquire);
    let global = GLOBAL_STATE.load(Ordering::Acquire);
    if image == 0 || root == 0 || global == 0 || !verified_code(image)
        || read_ptr(root + LS_GLOBAL) != Some(global)
        || read_ptr(caller + LS_GLOBAL) != Some(global) {
        return Err("runonthread belongs to a retired guest VM".into());
    }
    let mut game = Guest::new();
    if !game.attach_at(image) || game.data_model() != DATA_MODEL.load(Ordering::Acquire) {
        return Err("runonthread belongs to a retired guest VM".into());
    }
    let count = argument_count(caller)
        .filter(|&n| (2..=MAX_ARGUMENTS + 2).contains(&n))
        .ok_or("runonthread expects a thread, source and up to 64 arguments")?;
    let first = cell(caller, 0).ok_or("runonthread expects a thread as its first argument")?;
    if read_u32(first + 12) != Some(TAG_THREAD) {
        return Err("runonthread expects a thread as its first argument".into());
    }
    let target = read_ptr(first).filter(|&p| plausible_ptr(p))
        .ok_or("runonthread target is not a live thread")?;
    let target_ci = read_ptr(target + LS_CALL_INFO).filter(|&p| plausible_ptr(p));
    let base_ci = read_ptr(target + LS_BASE_CI).filter(|&p| plausible_ptr(p));
    let ci_limit = read_ptr(target + LS_CI_LIMIT).filter(|&p| plausible_ptr(p));
    if target == caller || read_u8(target + 1) != Some(TAG_THREAD as u8)
        || read_ptr(target + LS_GLOBAL) != Some(global)
        || read_u8(target + LS_STATUS) != Some(YIELDED_STATUS)
        || !matches!((target_ci, base_ci, ci_limit), (Some(c), Some(b), Some(l))
            if c > b && c < l && (c - b) % CALLINFO_STRIDE == 0) {
        return Err("runonthread requires a yielded thread in the current VM".into());
    }
    let frame = target_ci.unwrap();
    let suspended_stack = read_ptr(target + LS_STACK).filter(|&p| plausible_ptr(p))
        .ok_or("runonthread target frame is invalid")?;
    let suspended_top = read_ptr(target + LS_TOP).filter(|&p| plausible_ptr(p))
        .ok_or("runonthread target frame is invalid")?;
    let function = read_ptr(frame + CALLINFO_FUNCTION).filter(|&p| plausible_ptr(p))
        .ok_or("runonthread target frame is invalid")?;
    if function < suspended_stack || function >= suspended_top
        || (function - suspended_stack) % TVALUE_STRIDE != 0
        || read_u32(function + 12) != Some(TAG_FUNCTION) {
        return Err("runonthread target frame is invalid".into());
    }
    let source = crate::native::fs::bytes_arg(caller, 2)
        .filter(|bytes| bytes.len() <= MAX_SOURCE)
        .ok_or("runonthread source must be a string up to 256 KiB")?;
    let source = std::str::from_utf8(&source)
        .map_err(|_| "runonthread source is not valid UTF-8")?;
    let bytecode = crate::scripts::luau::compile_user(source)?;
    let environment = caller_environment(caller)?;
                                                                           
                                                                             
    let snapshot = SNAPSHOT.lock().unwrap_or_else(|poison| poison.into_inner())
        .as_ref().copied().filter(|s| s.lua_state == root && s.image_base == image)
        .ok_or("runonthread belongs to a retired guest VM")?;
    let stack = read_ptr(target + LS_STACK).filter(|&p| plausible_ptr(p))
        .ok_or("runonthread target stack is invalid")?;
    let top = read_ptr(target + LS_TOP).filter(|&p| plausible_ptr(p))
        .ok_or("runonthread target stack is invalid")?;
    let limit = read_ptr(target + LS_STACK_LAST).filter(|&p| plausible_ptr(p))
        .ok_or("runonthread target stack is invalid")?;
    let offset = top.checked_sub(stack).filter(|&n| n % TVALUE_STRIDE == 0)
        .ok_or("runonthread target stack is invalid")?;
    if top > limit { return Err("runonthread target stack is invalid".into()); }
    let mut restore = RestoreTop { state: target, offset, active: true };
    guest::exec::load_into_state_with_environment(&snapshot, target, &bytecode,
        "runonthread", environment)?;
    let loaded_stack = read_ptr(target + LS_STACK).filter(|&p| plausible_ptr(p))
        .ok_or("runonthread target has insufficient argument stack")?;
    let loaded_top = read_ptr(target + LS_TOP)
        .ok_or("runonthread target has insufficient argument stack")?;
    let loaded_limit = read_ptr(target + LS_STACK_LAST)
        .ok_or("runonthread target has insufficient argument stack")?;
    let args = count - 2;
    let function_slot = loaded_stack.checked_add(offset)
        .ok_or("runonthread target has insufficient argument stack")?;
    if loaded_top != function_slot + TVALUE_STRIDE || loaded_limit < loaded_top
        || args > (loaded_limit - loaded_top) / TVALUE_STRIDE {
        return Err("runonthread target has insufficient argument stack".into());
    }
    let current_base = read_ptr(caller + LS_BASE).filter(|&p| plausible_ptr(p))
        .ok_or("runonthread caller arguments changed")?;
    let current_top = read_ptr(caller + LS_TOP)
        .ok_or("runonthread caller arguments changed")?;
    if current_top < current_base + count * TVALUE_STRIDE {
        return Err("runonthread caller arguments changed".into());
    }
    for index in 0..args {
        let mut value = [0u8; TVALUE_STRIDE];
        if !read_raw(current_base + (index + 2) * TVALUE_STRIDE, &mut value)
            || !write_raw(loaded_top + index * TVALUE_STRIDE, &value) {
            return Err("runonthread could not copy an argument".into());
        }
    }
    if !write_ptr(target + LS_TOP, loaded_top + args * TVALUE_STRIDE) {
        return Err("runonthread could not set target arguments".into());
    }
    let mut context = HookContext { target, function_offset: offset,
        argument_count: args, entered: false, faulted: false, status: -1,
        error: String::new() };
    let previous = HOOK_CONTEXT.with(|slot| slot.replace(&mut context));
    let mut fault = 0;
    guest::exec::with_guest_fs(|| elixir_win::guard::guarded(|| unsafe {
        let callhook: unsafe extern "sysv64" fn(usize,
            unsafe extern "sysv64" fn(usize, usize), usize) =
            std::mem::transmute(image + CALLHOOK_RVA);
        callhook(target, hook_entry, 0);
    }, |code| { fault = code; }));
    HOOK_CONTEXT.with(|slot| slot.set(previous));
    let restored = restore_top(target, offset);
    restore.active = false;
    if fault != 0 || context.faulted || !restored
        || read_u8(target + LS_STATUS) != Some(YIELDED_STATUS) {
        return Err("runonthread target call faulted or could not restore its state".into());
    }
    if !context.entered { return Err("runonthread target hook did not execute".into()); }
    if !context.error.is_empty() { return Err(context.error); }
    if context.status != 0 { return Err("runonthread code did not finish".into()); }
    Ok(())
}

unsafe extern "sysv64" fn run_raw(caller: usize) -> i32 {
    let _fs = FsRestore::new();
    match invoke(caller) {
        Ok(()) => push_cell(caller, 1, 1),
        Err(message) => push_error(caller, &message),
    }
}

pub fn register() -> Result<(), String> {
    let snapshot = guest::exec::ready_snapshot()?;
    if !verified_code(snapshot.image_base) || snapshot.direct_pcall == 0
        || snapshot.synchronous_call == 0 || snapshot.load == 0 {
        return Err("build 25104 paused-thread hook changed".into());
    }
    let mut game = Guest::new();
    if !game.attach_at(snapshot.image_base) {
        return Err("runonthread game session is unavailable".into());
    }
    let global = read_ptr(snapshot.lua_state + LS_GLOBAL).filter(|&p| plausible_ptr(p))
        .ok_or("runonthread global state is unavailable")?;
    IMAGE_BASE.store(snapshot.image_base, Ordering::Release);
    DATA_MODEL.store(game.data_model(), Ordering::Release);
    ROOT_STATE.store(snapshot.lua_state, Ordering::Release);
    GLOBAL_STATE.store(global, Ordering::Release);
    DIRECT_PCALL.store(snapshot.direct_pcall, Ordering::Release);
    SYNCHRONOUS_CALL.store(snapshot.synchronous_call, Ordering::Release);
    *SNAPSHOT.lock().unwrap_or_else(|poison| poison.into_inner()) = Some(snapshot);
    guest::exec::with_guest_fs(|| unsafe {
        let push: unsafe extern "sysv64" fn(usize,
            unsafe extern "sysv64" fn(usize) -> i32, *const c_char, i32, usize) =
            std::mem::transmute(snapshot.image_base + PUSH_CCLOSURE_RVA);
        let set: unsafe extern "sysv64" fn(usize, i32, *const c_char) =
            std::mem::transmute(snapshot.image_base + SET_FIELD_RVA);
        push(snapshot.lua_state, run_raw, c"runonthread".as_ptr(), 0, 0);
        set(snapshot.lua_state, LUA_GLOBALSINDEX, c"runonthread".as_ptr());
    });
    Ok(())
}

            
           
                 
           
                                                    
                                                                 
                                                                              
         
                                         
                                         
                                        
                                          
                                      
                                                
                                                  
                                                
                                                    
                                            
                                                
                                                                        
                                                                       
                                             
                                                           
                                                                         
                                        
                                                                   
                                        
                                                
                                 
                                                               
                   
                                                        
                                 
                                                                    
                                                       
                                                                      
     
           
                                                 
                                                                         
                                                              
                                               
                                  
                                                   
                                           
                                                                     
                            
           
                                  
     
 
