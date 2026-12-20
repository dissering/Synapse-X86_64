                                                          
   
                                                                          
                                                                              

use core::{arch::asm, sync::atomic::{AtomicUsize, Ordering}};

use elixir_win::guard;

use crate::exec::with_guest_fs;
use crate::layout::{LS_BASE, LS_BASE_CI, LS_CALL_INFO, LS_GLOBAL, LS_GLOBALS, LS_TOP, TAG_FUNCTION, TAG_NIL, TAG_NUMBER,
    TAG_STRING, TAG_TABLE, TAG_THREAD, TSTRING_DATA, TSTRING_LEN, TVALUE_STRIDE};
use crate::memory::{plausible_ptr, read_ptr, read_u8, read_u32, write_ptr, write_raw, write_u8};

const LUA_GLOBALSINDEX: i32 = -10002;
const LUA_REGISTRYINDEX: i32 = -10000;
const CALL_INFO_STRIDE: usize = 0x30;
const CALL_INFO_PROTO: usize = 8;
const CALL_INFO_FUNCTION: usize = 0x10;
const CLOSURE_ENV_OFFSET: usize = 0x10;
const LUA_PUSHVALUE_RVA: usize = 0x236_45cc;
const LUA_PUSHCLOSUREK_RVA: usize = 0x236_554f;
const LUA_SETFIELD_RVA: usize = 0x236_4694;
const LUA_CREATETABLE_RVA: usize = 0x236_5184;
const LUA_SETMETATABLE_RVA: usize = 0x236_5e24;
const TABLE_SAFEENV_OFFSET: usize = 5;
                                                                            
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

static PUSH_VALUE_ADDRESS: AtomicUsize = AtomicUsize::new(0);
static GAME_ENV_ADDRESS: AtomicUsize = AtomicUsize::new(0);
static EXECUTOR_ENV_ADDRESS: AtomicUsize = AtomicUsize::new(0);
static SCRIPT_ENV_ADDRESS: AtomicUsize = AtomicUsize::new(0);
static PREPARED_STATE: AtomicUsize = AtomicUsize::new(0);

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
    let top_before = read_ptr(lua_state + LS_TOP)
        .filter(|&ptr| plausible_ptr(ptr))
        .ok_or("guest stack top is unreadable")?;
    let create: CreateTable = unsafe { core::mem::transmute(image_base + LUA_CREATETABLE_RVA) };
    let push: PushValue = unsafe { core::mem::transmute(image_base + LUA_PUSHVALUE_RVA) };
    let set_field: SetField = unsafe { core::mem::transmute(image_base + LUA_SETFIELD_RVA) };
    let set_metatable: SetMetatable = unsafe { core::mem::transmute(image_base + LUA_SETMETATABLE_RVA) };
    let mut fault = 0;
    with_guest_fs(|| guard::guarded(
        || unsafe {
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
            set_field(lua_state, LUA_REGISTRYINDEX, c"__elixir_script_environment".as_ptr().cast());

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

fn frame_environment(lua_state: usize, mut level: usize) -> Option<usize> {
    if level == 0 { return Some(script_environment()); }
    let ci = read_ptr(lua_state + LS_CALL_INFO)?;
    let base_ci = read_ptr(lua_state + LS_BASE_CI)?;
    let distance = ci.checked_sub(base_ci)?;
    if distance % CALL_INFO_STRIDE != 0 || distance / CALL_INFO_STRIDE > 528 { return None; }
    let mut frame = ci;
    while frame > base_ci {
        frame = frame.checked_sub(CALL_INFO_STRIDE)?;
        if read_ptr(frame + CALL_INFO_PROTO)? == 0 { continue; }
        level -= 1;
        if level == 0 {
            let slot = read_ptr(frame + CALL_INFO_FUNCTION)?;
            let closure = read_ptr(slot)?;
            if !plausible_ptr(closure) { return None; }
            return environment_from_closure(closure);
        }
    }
    None
}

fn numeric_string_argument(lua_state: usize, cell: usize) -> Option<f64> {
    let string = read_ptr(cell).filter(|&p| plausible_ptr(p))?;
    if read_u8(string + 1)? != TAG_STRING as u8 { return None; }
    let length = read_u32(string + TSTRING_LEN)? as usize;
    if length == 0 || length > 32 { return None; }
    let mut bytes = vec![0u8; length];
    if !crate::memory::read_raw(string + TSTRING_DATA, &mut bytes) { return None; }
    std::str::from_utf8(&bytes).ok()?.trim().parse::<f64>().ok()
}

unsafe extern "sysv64" fn getfenv(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let Some(base) = read_ptr(lua_state + LS_BASE).filter(|&p| plausible_ptr(p)) else { return 0; };
    let Some(top) = read_ptr(lua_state + LS_TOP) else { return 0; };
    let has_argument = top >= base + TVALUE_STRIDE;
    let tag = if has_argument { read_u32(base + 12) } else { Some(TAG_NIL) };
    let mut explicit_function_env = None;
    let level = match tag {
        Some(TAG_NIL) | None => 1usize,
        Some(TAG_FUNCTION) => {
            let Some(closure) = read_ptr(base).filter(|&p| plausible_ptr(p)) else { return 0; };
            match environment_from_closure(closure) {
                Some(env) => { explicit_function_env = Some(env); 0 }
                None => return 0,
            }
        }
        Some(TAG_NUMBER) => {
            let value = f64::from_bits(read_ptr(base).unwrap_or(0) as u64);
            if !(value.is_finite() && value >= 0.0 && value.fract() == 0.0 && value <= 128.0) {
                return 0;
            }
            value as usize
        }
        Some(TAG_STRING) => {
            let Some(value) = numeric_string_argument(lua_state, base) else { return 0; };
            if !(value.is_finite() && value >= 0.0 && value.fract() == 0.0 && value <= 128.0) {
                return 0;
            }
            value as usize
        }
        _ => return 0,
    };
    let environment = explicit_function_env
        .or_else(|| if level == 0 { Some(script_environment()) } else { frame_environment(lua_state, level) })
        .unwrap_or_else(script_environment);
    if !plausible_ptr(environment) { return 0; }
    push_table(lua_state, environment)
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
    let state = if top >= base.checked_add(TVALUE_STRIDE).unwrap_or(usize::MAX)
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
    PUSH_VALUE_ADDRESS.store(image_base + LUA_PUSHVALUE_RVA, Ordering::Release);
    let push_closure: PushClosure = unsafe { core::mem::transmute(image_base + LUA_PUSHCLOSUREK_RVA) };
    let set_field: SetField = unsafe { core::mem::transmute(image_base + LUA_SETFIELD_RVA) };
    let mut fault = 0;
    with_guest_fs(|| guard::guarded(
        || unsafe {
            let script_env = SCRIPT_ENV_ADDRESS.load(Ordering::Acquire);
            for (name, callback) in [
                (c"getgenv", getgenv as unsafe extern "sysv64" fn(usize) -> i32),
                (c"getrenv", getrenv as unsafe extern "sysv64" fn(usize) -> i32),
                (c"getfenv", getfenv as unsafe extern "sysv64" fn(usize) -> i32),
                (c"__elixir_getrenv_raw", getrenv),
                (c"__elixir_getfenv_raw", getfenv),
                (c"__elixir_gettenv_raw", gettenv_raw),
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
