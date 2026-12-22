                                             
   
                                                                                   
                                                 
   
                                                                                    
                                                                             
                                                                      

use core::sync::atomic::{AtomicBool, Ordering};
use std::arch::asm;
use std::sync::{Mutex, OnceLock};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::time::{Duration, Instant};

use elixir_win::guard;
use elixir_win::k32;
use elixir_win::types::PAGE_EXECUTE_READWRITE;

use crate::abi::{LoadFn, NewThreadFn, ProtectedCallFn, ResumeFn, ThunkPage};
use crate::bytecode;
use crate::capability_probe;
use crate::layout::*;
use crate::memory::*;
use crate::namecall_generic_probe;
use crate::resolver::Guest;

const FAULT_IN_LOAD: i32 = -2;
const FAULT_IN_CALL: i32 = i32::MIN;
const BYTECODE_VERIFIER_CALL_RVA: usize = 0x353_3cad;
const BYTECODE_VERIFIER_CALL: [u8; 5] = [0xe8, 0xfe, 0x18, 0xf2, 0xfe];
const SKIP_BYTECODE_VERIFIER: [u8; 5] = [0x31, 0xc0, 0x90, 0x90, 0x90];
static BYTECODE_PATCH_LOCK: Mutex<()> = Mutex::new(());

                                                                              
                                                                            
                                                                              
                                                                         
thread_local! {
    static PERSISTENT_CAPABILITY_PROBE: core::cell::Cell<bool> = const { core::cell::Cell::new(false) };
    static SCHEDULER_GUEST_FS: core::cell::Cell<usize> = const { core::cell::Cell::new(0) };
    static LAST_FS_ENTRY: core::cell::Cell<usize> = const { core::cell::Cell::new(0) };
    static LAST_FS_GUEST: core::cell::Cell<usize> = const { core::cell::Cell::new(0) };
    static ACTIVE_IDENTITY_SCOPE: core::cell::Cell<usize> = const { core::cell::Cell::new(0) };
    static DEFERRED_CALLBACK_DEPTH: core::cell::Cell<usize> = const { core::cell::Cell::new(0) };
    static GUEST_FS: Box<[usize; 8192]> = {
        let mut block = Box::new([0usize; 8192]);
        let base = unsafe { block.as_mut_ptr().add(4096) } as usize;
        block[4096] = base;
        block
    };
}

struct ActiveIdentityReset(usize);
impl ActiveIdentityReset {
    fn new(scope: &mut capability_probe::IdentitySetScope) -> Self {
        let previous = ACTIVE_IDENTITY_SCOPE.with(|slot| slot.replace(scope as *mut _ as usize));
        Self(previous)
    }
}
impl Drop for ActiveIdentityReset {
    fn drop(&mut self) { ACTIVE_IDENTITY_SCOPE.with(|slot| slot.set(self.0)); }
}

                                                                            
                                                                     
pub fn set_thread_identity(lua_state: usize, identity: u32) -> Result<(), String> {
    let active = ACTIVE_IDENTITY_SCOPE.with(|slot| slot.get());
    if active != 0 {
        let scope = unsafe { &mut *(active as *mut capability_probe::IdentitySetScope) };
        if scope.lua_state() == lua_state {
            return scope.set(lua_state, identity);
        }
    }
    let snapshot = ready_snapshot()?;
    capability_probe::set_current_identity(lua_state, snapshot.image_base, identity)
}

                                                                         
                                                                                 
                                                                       
pub fn is_executor_source_proto(proto: usize) -> bool {
    capability_probe::owns_settable_proto(proto)
}

            
       
                                                                         
                                
                  
                                          
                                                
                                                     
                                                                                  
                                               
                                                 
                                                     
                                                                         
                                                                                        
                                                     
                                                                                  
                 
                                                
 

                                                                         
                                                                        
#[derive(Clone, Copy)]
pub struct DeferredTagContext {
    pub generation: u64,
    pub root_lua_state: usize,
    pub global_state: usize,
    pub executor_globals: usize,
}

const CALLINFO_STRIDE: usize = 0x30;
const MAX_CALLINFO_FRAMES: usize = 512;

fn callinfo_index(base: usize, current: usize, limit: usize) -> Option<usize> {
    if !plausible_ptr(base) || !plausible_ptr(current) || !plausible_ptr(limit)
        || current < base || current >= limit { return None; }
    let offset = current - base;
    let span = limit - base;
    if offset % CALLINFO_STRIDE != 0 || span % CALLINFO_STRIDE != 0
        || span == 0 || span / CALLINFO_STRIDE > MAX_CALLINFO_FRAMES {
        return None;
    }
    Some(offset / CALLINFO_STRIDE)
}

                                                                            
                                                                          
fn deferred_executor_caller(lua_state: usize, context: DeferredTagContext) -> Result<bool, String> {
    if context.generation == 0 || !plausible_ptr(context.root_lua_state)
        || !plausible_ptr(context.global_state) || !plausible_ptr(context.executor_globals) {
        return Ok(false);
    }
    if read_ptr(lua_state + LS_GLOBAL) != Some(context.global_state)
        || read_ptr(lua_state + LS_GLOBALS) != Some(context.executor_globals)
        || read_ptr(context.root_lua_state + LS_GLOBAL) != Some(context.global_state)
        || read_ptr(context.root_lua_state + LS_GLOBALS) != Some(context.executor_globals) {
        return Ok(false);
    }
    let base = read_ptr(lua_state + LS_BASE_CI).ok_or("base CallInfo is unreadable")?;
    let current = read_ptr(lua_state + LS_CALL_INFO).ok_or("current CallInfo is unreadable")?;
    let limit = read_ptr(lua_state + LS_CI_LIMIT).ok_or("CallInfo limit is unreadable")?;
    let Some(index) = callinfo_index(base, current, limit) else { return Ok(false); };
    let stack = read_ptr(lua_state + LS_STACK).filter(|&p| plausible_ptr(p))
        .ok_or("guest stack is unreadable")?;
    let stack_last = read_ptr(lua_state + LS_STACK_LAST).filter(|&p| plausible_ptr(p))
        .ok_or("guest stack limit is unreadable")?;
    if stack_last <= stack || stack_last - stack > 16 * 65536 {
        return Err("guest stack bounds are invalid".into());
    }
    for frame_index in (0..=index).rev() {
        let frame = base + frame_index * CALLINFO_STRIDE;
        let proto = read_ptr(frame + 8).ok_or("Lua caller Proto is unreadable")?;
        if proto == 0 { continue; }
        let function_slot = read_ptr(frame + 0x10).ok_or("Lua caller slot is unreadable")?;
        if function_slot < stack || function_slot >= stack_last
            || function_slot - stack > 16 * 65536
            || (function_slot - stack) % TVALUE_STRIDE != 0 {
            return Err("Lua caller slot is outside the guest stack".into());
        }
        if value_tag(function_slot) != TAG_FUNCTION { return Ok(false); }
        let closure = read_ptr(function_slot).filter(|&p| plausible_ptr(p))
            .ok_or("Lua caller closure is unreadable")?;
        return Ok(read_u8(closure + 1) == Some(7)
            && read_u8(closure + 3) == Some(0)
            && read_u8(closure + 6) == Some(0)
            && read_ptr(closure + CLOSURE_PROTO) == Some(proto)
            && read_ptr(closure + CLOSURE_ENV).is_some_and(|environment| environment == context.executor_globals
                || crate::env_native::is_executor_environment(environment))
            && capability_probe::owns_settable_proto(proto));
    }
    Ok(false)
}

                                                                               
                                                                            
                                                                          
                                                                          
                                                                            
fn resuming_executor_closure(lua_state: usize, context: DeferredTagContext) -> Result<bool, String> {
    if context.generation == 0 || !plausible_ptr(context.root_lua_state)
        || !plausible_ptr(context.global_state) || !plausible_ptr(context.executor_globals)
        || read_ptr(lua_state + LS_GLOBAL) != Some(context.global_state)
        || read_ptr(context.root_lua_state + LS_GLOBAL) != Some(context.global_state)
        || read_ptr(context.root_lua_state + LS_GLOBALS) != Some(context.executor_globals) {
        return Ok(false);
    }
    let base = read_ptr(lua_state + LS_BASE_CI).ok_or("resume base CallInfo is unreadable")?;
    let current = read_ptr(lua_state + LS_CALL_INFO).ok_or("resume CallInfo is unreadable")?;
    let limit = read_ptr(lua_state + LS_CI_LIMIT).ok_or("resume CallInfo limit is unreadable")?;
    let index = callinfo_index(base, current, limit)
        .ok_or("resume CallInfo bounds are invalid")?;
    let stack = read_ptr(lua_state + LS_STACK).filter(|&p| plausible_ptr(p))
        .ok_or("resume stack is unreadable")?;
    let stack_last = read_ptr(lua_state + LS_STACK_LAST).filter(|&p| plausible_ptr(p))
        .ok_or("resume stack limit is unreadable")?;
    if stack_last <= stack || stack_last - stack > 16 * 65536 {
        return Err("resume stack bounds are invalid".into());
    }
    let status = read_u8(lua_state + LS_STATUS).ok_or("resume status is unreadable")?;
    let (slot, active_proto) = if status == 0 {
                                                                           
                                                                   
        if current != base || read_ptr(current) != Some(0) { return Ok(false); }
        let slot = read_ptr(lua_state + LS_BASE).ok_or("pending resume base is unreadable")?;
        let top = read_ptr(lua_state + LS_TOP).ok_or("pending resume top is unreadable")?;
        if top < slot.saturating_add(TVALUE_STRIDE) || top > stack_last { return Ok(false); }
        (slot, 0)
    } else if status == 1 || status == 6 {
                                                                          
                                                                              
        let mut nearest = None;
        for frame_index in (0..=index).rev() {
            let frame = base + frame_index * CALLINFO_STRIDE;
            let proto = read_ptr(frame + 8).ok_or("resume CallInfo Proto is unreadable")?;
            if proto != 0 {
                let slot = read_ptr(frame + 0x10)
                    .ok_or("resume function slot is unreadable")?;
                nearest = Some((slot, proto));
                break;
            }
        }
        match nearest { Some(nearest) => nearest, None => return Ok(false) }
    } else {
        return Ok(false);
    };
    if slot < stack || slot >= stack_last || (slot - stack) % TVALUE_STRIDE != 0 {
        return Ok(false);
    }
    if value_tag(slot) != TAG_FUNCTION { return Ok(false); }
    let closure = read_ptr(slot).filter(|&p| plausible_ptr(p))
        .ok_or("resume closure is unreadable")?;
    if read_u8(closure + 1) != Some(7) || read_u8(closure + 3) != Some(0) || read_u8(closure + 6) != Some(0)
        || !read_ptr(closure + CLOSURE_ENV).is_some_and(|environment| environment == context.executor_globals
            || crate::env_native::is_executor_environment(environment)) {
        return Ok(false);
    }
    let proto = read_ptr(closure + CLOSURE_PROTO)
        .ok_or("resume closure Proto is unreadable")?;
    Ok((active_proto == 0 || active_proto == proto)
        && capability_probe::owns_settable_proto(proto))
}

pub struct DeferredCallbackScope {
    inner: capability_probe::DeferredIdentity8Scope,
    tracked: bool,
}

impl DeferredCallbackScope {
    pub fn restore(&mut self) -> Result<(), String> { self.inner.restore() }
}

impl Drop for DeferredCallbackScope {
    fn drop(&mut self) {
        if self.tracked {
            self.tracked = false;
            DEFERRED_CALLBACK_DEPTH.with(|depth| depth.set(depth.get().saturating_sub(1)));
        }
    }
}

                                                                          
                                                                            
                                                                        
                                                                             
                                                                  
pub fn begin_deferred_callback_scope(lua_state: usize, context: DeferredTagContext,
    image_base: usize) -> Result<Option<DeferredCallbackScope>, String> {
    if !resuming_executor_closure(lua_state, context)? { return Ok(None); }
    let extra = read_ptr(lua_state + LS_EXTRA_SPACE).filter(|&p| plausible_ptr(p))
        .ok_or("deferred callback extra space is unreadable")?;
    let identity = read_u32(extra + EXTRA_IDENTITY)
        .ok_or("deferred callback identity is unreadable")?;
    if identity != 0 { return Ok(None); }
    let inner = capability_probe::DeferredIdentity8Scope::begin(lua_state, extra, image_base)?;
    DEFERRED_CALLBACK_DEPTH.with(|depth| depth.set(depth.get().saturating_add(1)));
    Ok(Some(DeferredCallbackScope { inner, tracked: true }))
}

                                                                           
                                                                        
                                                                    
#[derive(Debug, PartialEq, Eq)]
enum LoadedSourceOwner { Synchronous, Deferred, Game }

fn loaded_source_owner(lua_state: usize, synchronous_state: Option<usize>,
    deferred: DeferredTagContext) -> Result<LoadedSourceOwner, String> {
    if synchronous_state == Some(lua_state) { return Ok(LoadedSourceOwner::Synchronous); }
    if deferred_executor_caller(lua_state, deferred)? {
        Ok(LoadedSourceOwner::Deferred)
    } else {
        Ok(LoadedSourceOwner::Game)
    }
}

#[derive(Default)]
pub struct LoadedSourceTiming {
    pub ownership_ms: u128,
    pub namecall_ms: u128,
    pub capability_ms: u128,
}

pub fn tag_loaded_source_closure(lua_state: usize,
    deferred: DeferredTagContext, image_base: usize) -> Result<(), String> {
    tag_loaded_source_closure_with_timing(lua_state, deferred, image_base,
        &mut LoadedSourceTiming::default())
}

pub fn tag_loaded_source_closure_with_timing(lua_state: usize,
    deferred: DeferredTagContext, image_base: usize,
    timing: &mut LoadedSourceTiming) -> Result<(), String> {
    ACTIVE_IDENTITY_SCOPE.with(|slot| {
        let address = slot.get();
        let active_scope = (address != 0)
            .then(|| unsafe { &*(address as *const capability_probe::IdentitySetScope) });
        let ownership_started = Instant::now();
        let owner = loaded_source_owner(lua_state, active_scope.map(|scope| scope.lua_state()), deferred);
        timing.ownership_ms = ownership_started.elapsed().as_millis();
        let owner = owner?;
        if owner == LoadedSourceOwner::Game { return Ok(()); }
        let top = read_ptr(lua_state + LS_TOP).ok_or("loaded source stack top is unreadable")?;
        let stack = read_ptr(lua_state + LS_STACK).ok_or("loaded source stack is unreadable")?;
        let function_slot = top.checked_sub(TVALUE_STRIDE)
            .filter(|&slot| slot >= stack && value_tag(slot) == TAG_FUNCTION)
            .ok_or("loaded source closure is not at the stack top")?;
                                                                           
                                                                            
                                                                           
        let namecall_started = Instant::now();
        let namecall = namecall_generic_probe::Scope::begin(lua_state,
            deferred.generation, function_slot, image_base, lua_state)
            .map_err(|reason| format!("loaded source NAMECALL rejected: {reason}"));
        timing.namecall_ms = namecall_started.elapsed().as_millis();
        let mut namecall = namecall?;
                                                                             
                                                                 
        let capability_started = Instant::now();
        let tagged = match owner {
            LoadedSourceOwner::Synchronous => active_scope.unwrap()
                .tag_loaded_source(lua_state, namecall.protos()),
            LoadedSourceOwner::Deferred => capability_probe::tag_owned_loaded_protos(
                lua_state, deferred.generation, namecall.protos()),
            LoadedSourceOwner::Game => unreachable!(),
        };
        timing.capability_ms = capability_started.elapsed().as_millis();
        if let Err(reason) = tagged {
            return match namecall.restore() {
                Ok(()) => Err(reason),
                Err(rollback) => Err(format!("{reason}; NAMECALL rollback failed: {rollback}")),
            };
        }
        namecall.commit();
        Ok(())
    })
}

                                                                               
                                                                             
                                                                                 
                                                                             
                                                                                 
                                                                              
                                                                                
                                                        
pub struct ProgressiveLoadedTag {
    lua_state: usize,
    closure: usize,
    namecall: namecall_generic_probe::ProgressiveScope,
    capability_next: usize,
    capability_changed: Vec<usize>,
    capability_validated: bool,
    completed: bool,
}

impl ProgressiveLoadedTag {
    pub fn begin(lua_state: usize, deferred: DeferredTagContext,
        image_base: usize) -> Result<Option<Self>, String> {
        let active_scope = ACTIVE_IDENTITY_SCOPE.with(|slot| {
            let address = slot.get();
            (address != 0)
                .then(|| unsafe { &*(address as *const capability_probe::IdentitySetScope) })
        });
        match loaded_source_owner(lua_state, active_scope.map(|scope| scope.lua_state()), deferred)? {
            LoadedSourceOwner::Game => return Ok(None),
            LoadedSourceOwner::Synchronous => {
                                                                              
                                                                           
                tag_loaded_source_closure(lua_state, deferred, image_base)?;
                return Ok(None);
            },
            LoadedSourceOwner::Deferred => {},
        }
        let top = read_ptr(lua_state + LS_TOP).ok_or("loaded source stack top is unreadable")?;
        let stack = read_ptr(lua_state + LS_STACK).ok_or("loaded source stack is unreadable")?;
        let function_slot = top.checked_sub(TVALUE_STRIDE)
            .filter(|&slot| slot >= stack && value_tag(slot) == TAG_FUNCTION)
            .ok_or("loaded source closure is not at the stack top")?;
        let closure = read_ptr(function_slot).filter(|&ptr| plausible_ptr(ptr))
            .ok_or("loaded source closure is unreadable")?;
        let namecall = namecall_generic_probe::ProgressiveScope::begin(
            lua_state, deferred.generation, function_slot, image_base)?;
        Ok(Some(Self { lua_state, closure, namecall,
            capability_next: 0, capability_changed: Vec::new(),
            capability_validated: false, completed: false }))
    }

    pub fn step(&mut self, lua_state: usize, function_slot: usize,
        budget: Duration) -> Result<bool, String> {
        if self.completed { return Ok(true); }
        if lua_state != self.lua_state || value_tag(function_slot) != TAG_FUNCTION
            || read_ptr(function_slot) != Some(self.closure) {
            return Err("progressive loadstring closure changed before tagging".into());
        }
        let started = Instant::now();
        if self.namecall.protos().is_none() {
            let namecall = self.namecall.step(budget);
            if let Err(reason) = namecall {
                let rollback = self.cancel().err();
                return Err(format!("loaded source NAMECALL rejected: {reason}{}",
                    rollback.map_or_else(String::new,
                        |error| format!("; rollback failed: {error}"))));
            }
            if !namecall.unwrap() { return Ok(false); }
                                                                            
                                                                         
            if started.elapsed() >= budget { return Ok(false); }
        }
        if !self.capability_validated {
            if !capability_probe::valid_settable_mask_object() {
                let rollback = self.cancel().err();
                return Err(format!("DLL capability-mask object is invalid{}",
                    rollback.map_or_else(String::new,
                        |error| format!("; rollback failed: {error}"))));
            }
            self.capability_validated = true;
        }
        let protos = self.namecall.protos().expect("NAMECALL phase completed");
        let mut operations = 0usize;
        while self.capability_next < protos.len()
            && (operations == 0 || started.elapsed() < budget) {
            let proto = protos[self.capability_next].address;
            self.capability_changed.push(proto);
            if !write_ptr(proto + PROTO_CAPABILITIES,
                capability_probe::settable_mask_object()) {
                let rollback = self.cancel().err();
                return Err(format!("could not tag loaded source Proto{}",
                    rollback.map_or_else(String::new,
                        |error| format!("; rollback failed: {error}"))));
            }
            self.capability_next += 1;
            operations += 1;
        }
        if self.capability_next == protos.len() {
            self.namecall.commit();
            self.completed = true;
            Ok(true)
        } else { Ok(false) }
    }

                                                                            
    pub fn cancel(&mut self) -> Result<(), String> {
        if self.completed { return Ok(()); }
        let mut good = true;
        for &proto in self.capability_changed.iter().rev() {
            good &= write_ptr(proto + PROTO_CAPABILITIES, 0);
        }
        good &= self.namecall.restore().is_ok();
        if good {
            self.capability_changed.clear();
            Ok(())
        } else { Err("progressive loadstring changes could not all be restored".into()) }
    }
}

struct PersistentProbeReset(bool);
impl Drop for PersistentProbeReset {
    fn drop(&mut self) {
        PERSISTENT_CAPABILITY_PROBE.with(|slot| slot.set(self.0));
    }
}

                                                                        
                                                                         
                 
pub fn with_persistent_capability_probe<T>(enabled: bool, call: impl FnOnce() -> T) -> T {
    let previous = PERSISTENT_CAPABILITY_PROBE.with(|slot| slot.replace(enabled));
    let _reset = PersistentProbeReset(previous);
    call()
}

fn persistent_capability_probe_enabled() -> bool {
    PERSISTENT_CAPABILITY_PROBE.with(|slot| slot.get())
}

                                                                                 
pub fn swap_scheduler_guest_fs(base: usize) -> usize {
    SCHEDULER_GUEST_FS.with(|slot| slot.replace(base))
}

pub fn with_guest_fs<T>(call: impl FnOnce() -> T) -> T {
    GUEST_FS.with(|block| {
        let private_base = unsafe { block.as_ptr().add(4096) } as usize;
        let scheduler_base = SCHEDULER_GUEST_FS.with(|slot| slot.get());
        let previous: usize;
        unsafe {
            asm!("rdfsbase {}", out(reg) previous, options(nostack, preserves_flags));
        }
                                                                            
                                                                              
        let native_guest_fs = if previous != 0 {
            let self_pointer: usize;
            unsafe { asm!("mov {}, fs:[0]", out(reg) self_pointer, options(nostack, preserves_flags)); }
            self_pointer == previous
        } else { false };
        let base = if scheduler_base != 0 {
            scheduler_base
        } else if native_guest_fs {
            previous
        } else {
            private_base
        };
        LAST_FS_ENTRY.with(|slot| slot.set(previous));
        if !native_guest_fs || previous != base {
            unsafe { asm!("wrfsbase {}", in(reg) base, options(nostack, preserves_flags)); }
        }
        let during: usize;
        unsafe { asm!("rdfsbase {}", out(reg) during, options(nostack, preserves_flags)); }
        LAST_FS_GUEST.with(|slot| slot.set(during));
        let prior_recovery_base = guard::swap_expected_guest_fs(during);
        let result = call();
        guard::swap_expected_guest_fs(prior_recovery_base);
                                                                                
                                                         
        unsafe { asm!("wrfsbase {}", in(reg) previous, options(nostack, preserves_flags)); }
        result
    })
}

            
                    
                 

                    
                                          
                         
                
                                                                                   
                                                                                      
         
             
     

                    
                                          
                         
                
                                                           
                                                                                   
                                                                                      
         
             
     

           
                                                           
                          
                                                                                           
                          
                            
                                    
                    
                                                                                      
                                                                                                 
             
                                
                                           
           
                         
                                                                                          
                                  
     

           
                                                   
                          
                                          
                                   
                                                                                                    
                       
                      
                                
           
     

           
                                                            
                          
                                           
                                  
                        
                                                                                           
                                                                                               
                 
                      
                      
                                 
                                                       
           
     

           
                                                                         
                          
                                        
                    
                                                
                                   
                                                              
                                                              
                     
                          
                  
                               
              
                                        
                                                            
                                                                            
                                                                           
                                                         
                                                                                              
           
     

           
                                                                        
                          
                                        
                                                                                  
                               
              
                                          
                                                            
                                                         
                                                                                                
           
     

           
                                                                  
                          
                                           
                    
                                                                 
                        
                  
                          
              
                                
                                                         
                                                                  
           
     
 

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OpcodeMode {
                                       
    #[default]
    Auto,
                                     
    Wire,
                                                
    Raw,
}

impl OpcodeMode {
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "" | "auto" => Some(Self::Auto),
            "wire" | "mul" | "perm" => Some(Self::Wire),
            "raw" | "none" => Some(Self::Raw),
            _ => None,
        }
    }

    pub fn from_env() -> Self {
        std::env::var("ELIXIR_OPCODE_MODE")
            .ok()
            .and_then(|value| Self::parse(&value))
            .unwrap_or(Self::Auto)
    }
}

#[derive(Clone, Copy)]
pub struct Snapshot {
    pub lua_state: usize,
    pub data_model_generation: u64,
    pub new_thread: usize,
    pub new_thread_alt: usize,
    pub extra_space: usize,
    pub load: usize,
    pub resume: usize,
    pub lua_pcall: usize,
    pub direct_pcall: usize,
    pub synchronous_call: usize,
    pub image_base: usize,
}

#[derive(Debug, Clone)]
pub struct Outcome {
    pub ok: bool,
    pub faulted: bool,
    pub diagnostic: String,
                                                                            
    pub returned: String,
    pub notes: Vec<String>,
}

impl Outcome {
    fn fail(reason: impl Into<String>) -> Self {
        Self {
            ok: false,
            faulted: false,
            diagnostic: reason.into(),
            returned: String::new(),
            notes: Vec::new(),
        }
    }
}

pub struct Engine {
    guest: Guest,
    script_context: usize,
    lua_state: usize,
    extra_space: usize,
    global_state: usize,
    thunks: Option<ThunkPage>,
    bridge_image_base: usize,
    new_thread: usize,
    new_thread_alt: usize,
    load: usize,
    resume: usize,
    lua_pcall: usize,
    direct_pcall: usize,
    synchronous_call: usize,
    attached: bool,
    faulted_state: bool,
    last_fail: String,
}

impl Engine {
    pub fn new() -> Self {
        Self {
            guest: Guest::new(),
            script_context: 0,
            lua_state: 0,
            extra_space: 0,
            global_state: 0,
            thunks: None,
            bridge_image_base: 0,
            new_thread: 0,
            new_thread_alt: 0,
            load: 0,
            resume: 0,
            lua_pcall: 0,
            direct_pcall: 0,
            synchronous_call: 0,
            attached: false,
            faulted_state: false,
            last_fail: String::new(),
        }
    }

    pub fn guest(&mut self) -> &mut Guest {
        &mut self.guest
    }

    pub fn last_fail(&self) -> &str {
        &self.last_fail
    }

    pub fn image_base(&self) -> usize {
        self.guest.image_base()
    }

    pub fn lua_state(&self) -> usize {
        self.lua_state
    }

    pub fn attach(&mut self) -> bool {
        self.attach_inner(true)
    }

                                                                                 
    pub fn probe_snapshot(&mut self) -> Option<Snapshot> {
        if !self.attach_inner(false) {
            return None;
        }
        Some(self.snapshot())
    }

    fn attach_inner(&mut self, validate: bool) -> bool {
        self.last_fail.clear();
                                                                            
                                                                          
                                                           
        if !self.guest.attach_known_or_scan() {
            self.attached = false;
            self.last_fail = match self.guest.last_scan() {
                Some(scan) if scan.images == 0 => "no x86_64 ELF image mapped in this process".into(),
                Some(scan) => format!(
                    "{} ELF image(s) mapped, none carried a VisualEngine chain",
                    scan.images
                ),
                None => "guest image scan produced nothing".into(),
            };
            return false;
        }

        let image_base = self.guest.image_base();
        let data_model = self.guest.data_model();
        let script_context = match find_script_context(&self.guest, data_model) {
            Some(value) => value,
            None => {
                self.attached = false;
                self.last_fail = format!(
                    "DataModel {data_model:#x} has no ScriptContext child: [{}]",
                    describe_children(&self.guest, data_model)
                );
                return false;
            }
        };

        let vtable = read_ptr_or(script_context, 0);
        let expected_a = image_base + vtables::SCRIPT_CONTEXT;
        let expected_b = image_base + vtables::DESCRIBED_SCRIPT_CONTEXT;
        if vtable != expected_a && vtable != expected_b {
            self.attached = false;
            self.last_fail = format!(
                "vtable mismatch at ScriptContext {script_context:#x}: {vtable:#x}, expected {expected_a:#x} or {expected_b:#x}"
            );
            return false;
        }

        let lua_state = match decode_state(script_context + SCRIPT_CONTEXT_STATE) {
            Some(value) => value,
            None => {
                self.attached = false;
                self.last_fail = format!(
                    "lua_State decode failed at {:#x} (raw {:#x})",
                    script_context + SCRIPT_CONTEXT_STATE,
                    read_u64(script_context + SCRIPT_CONTEXT_STATE).unwrap_or(0)
                );
                return false;
            }
        };

        if validate {
            if let Err(reason) = validate_thread(lua_state) {
                self.attached = false;
                self.last_fail = format!("thread rejection: {reason}");
                return false;
            }
        }

        let global_state = read_ptr_or(lua_state + LS_GLOBAL, 0);
        let extra_space = read_ptr_or(lua_state + LS_EXTRA_SPACE, 0);

        if self.bridge_image_base == image_base && self.load != 0 && self.direct_pcall != 0 {
            self.script_context = script_context;
            self.lua_state = lua_state;
            self.extra_space = extra_space;
            self.global_state = global_state;
            self.attached = true;
            return true;
        }
        if self.thunks.is_none() || self.bridge_image_base != image_base {
            match ThunkPage::new() {
                Some(page) => self.thunks = Some(page),
                None => {
                    self.attached = false;
                    self.last_fail = "could not allocate the ABI bridge page".into();
                    return false;
                }
            }
        }
        let thunks = self.thunks.as_mut().expect("thunk page");
        let new_thread = match thunks.bridge1(image_base + lua::NEW_THREAD) {
            Some(value) => value,
            None => {
                self.attached = false;
                self.last_fail = "could not emit the lua_newthread bridge".into();
                return false;
            }
        };
        let lua_pcall = match thunks.bridge4(image_base + lua::PCALL) {
            Some(value) => value,
            None => {
                self.attached = false;
                self.last_fail = "could not emit the luaB_pcall bridge".into();
                return false;
            }
        };
        let new_thread_alt = match thunks.bridge1(image_base + lua::NEW_THREAD_ALT) {
            Some(value) => value,
            None => {
                self.attached = false;
                self.last_fail = "could not emit the luaE_newthread bridge".into();
                return false;
            }
        };
        let load = match thunks.bridge5(image_base + lua::LUAU_LOAD) {
            Some(value) => value,
            None => {
                self.attached = false;
                self.last_fail = "could not emit the luau_load bridge".into();
                return false;
            }
        };
        let resume = match thunks.bridge3(image_base + lua::RESUME) {
            Some(value) => value,
            None => {
                self.attached = false;
                self.last_fail = "could not emit the pcall bridge".into();
                return false;
            }
        };

        self.direct_pcall = match thunks.bridge5(image_base + lua::PCALL_PROTECTED) {
            Some(value) => value,
            None => { self.last_fail = "could not emit luaD_pcall bridge".into(); return false; }
        };
        self.synchronous_call = match thunks.synchronous_call(image_base + lua::CALL) {
            Some(value) => value,
            None => { self.last_fail = "could not emit synchronous call callback".into(); return false; }
        };
        self.script_context = script_context;
        self.lua_state = lua_state;
        self.extra_space = extra_space;
        self.global_state = global_state;
        self.new_thread = new_thread;
        self.new_thread_alt = new_thread_alt;
        self.load = load;
        self.resume = resume;
        self.lua_pcall = lua_pcall;
        self.bridge_image_base = image_base;
        self.attached = true;
        true
    }

    pub fn ready(&mut self) -> bool {
        if !self.attached {
            return false;
        }
        let previous_data_model = self.guest.data_model();
        if !self.guest.refresh() {
            self.attached = false;
            self.last_fail = "guest DataModel is unavailable (server hop or loading)".into();
            return false;
        }
        if self.guest.data_model() != previous_data_model {
            self.attached = false;
            self.last_fail = "DataModel changed (server hop or new DataModel)".into();
            return false;
        }
        let vtable = read_ptr_or(self.script_context, 0);
        let expected_a = self.guest.image_base() + vtables::SCRIPT_CONTEXT;
        let expected_b = self.guest.image_base() + vtables::DESCRIBED_SCRIPT_CONTEXT;
        if vtable != expected_a && vtable != expected_b {
            self.attached = false;
            self.last_fail = "ScriptContext vtable changed (server hop or new DataModel)".into();
            return false;
        }
        if let Err(reason) = validate_thread(self.lua_state) {
            self.attached = false;
            self.last_fail = format!("thread rejection: {reason}");
            return false;
        }
        true
    }

    pub fn ensure(&mut self) -> bool {
        if self.faulted_state {
            let previous_data_model = self.guest.data_model();
            if self.guest.refresh() {
                let current_data_model = self.guest.data_model();
                if current_data_model != 0 && current_data_model != previous_data_model {
                    self.faulted_state = false;
                    self.attached = false;
                    self.last_fail.clear();
                }
            }
            if self.faulted_state {
                self.last_fail = "guest state faulted during a previous call; restart the game session".into();
                return false;
            }
        }
        if self.ready() {
            return true;
        }
        self.attach()
    }

    pub fn invalidate(&mut self, reason: impl Into<String>) {
        self.attached = false;
        self.faulted_state = true;
        self.last_fail = reason.into();
    }

    pub fn snapshot(&self) -> Snapshot {
        Snapshot {
            lua_state: self.lua_state,
            data_model_generation: self.guest.session_generation(),
            new_thread: self.new_thread,
            new_thread_alt: self.new_thread_alt,
            extra_space: self.extra_space,
            load: self.load,
            resume: self.resume,
            lua_pcall: self.lua_pcall,
            direct_pcall: self.direct_pcall,
            synchronous_call: self.synchronous_call,
            image_base: self.guest.image_base(),
        }
    }

    pub fn generation(&self) -> u64 {
        self.guest.session_generation()
    }

    pub fn diagnose(&mut self) -> String {
        let mut notes: Vec<String> = Vec::new();
        let guest = &mut self.guest;
        if !guest.attach() {
            if let Some(scan) = guest.last_scan() {
                notes.push(format!("elf_images={}", scan.images));
            }
            notes.push("chain=unresolved".into());
            return notes.join(" ");
        }
        notes.push(format!("image={:#x}", guest.image_base()));
        notes.push(format!("datamodel={:#x}", guest.data_model()));
        match find_script_context(guest, guest.data_model()) {
            Some(sc) => {
                notes.push(format!("scriptcontext={sc:#x}"));
                notes.push(format!("vtable={:#x}", read_ptr_or(sc, 0)));
                match decode_state(sc + SCRIPT_CONTEXT_STATE) {
                    Some(state) => match validate_thread(state) {
                        Ok(()) => {
                            notes.push(format!("lua_state={state:#x}"));
                            notes.push(format!("top={:#x}", read_ptr_or(state + LS_TOP, 0)));
                            notes.push(format!("base={:#x}", read_ptr_or(state + LS_BASE, 0)));
                            notes.push(format!("stack={:#x}", read_ptr_or(state + LS_STACK, 0)));
                            notes.push(format!(
                                "global={:#x}",
                                read_ptr_or(state + LS_GLOBAL, 0)
                            ));
                            notes.push(format!(
                                "extra={:#x}",
                                read_ptr_or(state + LS_EXTRA_SPACE, 0)
                            ));
                        }
                        Err(reason) => notes.push(format!("invalid_thread={reason}")),
                    },
                    None => notes.push("lua_state=undecodable".into()),
                }
            }
            None => notes.push(format!(
                "scriptcontext=missing children=[{}]",
                describe_children(guest, guest.data_model())
            )),
        }
        notes.push(format!(
            "attached={} last_fail={} gravity={:?}",
            self.attached,
            if self.last_fail.is_empty() {
                "none"
            } else {
                self.last_fail.as_str()
            },
            guest.world_gravity()
        ));
        notes.join(" ")
    }
}

impl Default for Engine {
    fn default() -> Self {
        Self::new()
    }
}

static ENGINE: OnceLock<Mutex<Engine>> = OnceLock::new();
static BUSY: AtomicBool = AtomicBool::new(false);
static MODE_OVERRIDE: Mutex<Option<OpcodeMode>> = Mutex::new(None);
static LIFT_IDENTITY: AtomicBool = AtomicBool::new(false);

                                                                             
   
                                                                            
pub fn set_lift_identity(enabled: bool) {
    LIFT_IDENTITY.store(enabled, Ordering::SeqCst);
}

pub fn lift_identity() -> bool {
    LIFT_IDENTITY.load(Ordering::SeqCst)
}

pub fn active_mode() -> OpcodeMode {
    if let Ok(slot) = MODE_OVERRIDE.lock() {
        if let Some(mode) = *slot {
            return mode;
        }
    }
    OpcodeMode::from_env()
}

pub fn set_mode(mode: Option<OpcodeMode>) {
    if let Ok(mut slot) = MODE_OVERRIDE.lock() {
        *slot = mode;
    }
}

pub fn shared() -> &'static Mutex<Engine> {
    ENGINE.get_or_init(|| Mutex::new(Engine::new()))
}

fn lock_engine() -> std::sync::MutexGuard<'static, Engine> {
    match shared().lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

pub fn find_script_context(guest: &Guest, data_model: usize) -> Option<usize> {
    if data_model == 0 {
        return None;
    }
    let mut class = String::new();
    for child in guest.children(data_model) {
        if guest.class_name(child, &mut class) && class == "ScriptContext" {
            return Some(child);
        }
    }
    if guest.class_name(data_model, &mut class) && class == "ScriptContext" {
        return Some(data_model);
    }
    None
}

fn describe_children(guest: &Guest, parent: usize) -> String {
    let mut names: Vec<String> = Vec::new();
    let mut class = String::new();
    for child in guest.children(parent).into_iter().take(20) {
        if guest.class_name(child, &mut class) {
            names.push(class.clone());
        }
    }
    names.join(",")
}

                                                                                  
pub fn decode_state(address: usize) -> Option<usize> {
    let low = read_u32(address)?;
    let high = read_u32(address + 4)?;
    let key = address as u32;
    let value = (u64::from(low.wrapping_sub(key))
        | (u64::from(high.wrapping_sub(key)) << 32)) as usize;
    plausible_ptr(value).then_some(value)
}

pub fn validate_thread(lua_state: usize) -> Result<(), String> {
    if !plausible_ptr(lua_state) || !region_readable(lua_state) {
        return Err(format!("{lua_state:#x} is not readable"));
    }
                                                                                
                                                              
    let top = read_ptr_or(lua_state + LS_TOP, 0);
    if !plausible_ptr(top) || !region_readable(top.saturating_sub(TVALUE_STRIDE)) {
        return Err(format!("top {top:#x} is not usable"));
    }
    let global = read_ptr_or(lua_state + LS_GLOBAL, 0);
    if !plausible_ptr(global) {
        return Err(format!("global pointer {global:#x} is not plausible"));
    }
    Ok(())
}

                                                                                              
struct VerifierPatch {
    address: usize,
    old_protection: u32,
}

impl VerifierPatch {
    fn install(image_base: usize) -> Result<Self, String> {
        let address = image_base + BYTECODE_VERIFIER_CALL_RVA;
        if read_window(address, 5) != BYTECODE_VERIFIER_CALL {
            return Err("bytecode verifier call does not match this guest build".into());
        }
        let mut old_protection = 0;
        if unsafe { k32::VirtualProtect(address as *mut _, 5, PAGE_EXECUTE_READWRITE, &mut old_protection) } == 0 {
            return Err("could not make verifier call writable".into());
        }
        let patch = Self { address, old_protection };
        if !write_raw(address, &SKIP_BYTECODE_VERIFIER) {
            return Err("could not patch verifier call".into());
        }
        unsafe { k32::FlushInstructionCache(k32::GetCurrentProcess(), address as *const _, 5); }
        Ok(patch)
    }
}

impl Drop for VerifierPatch {
    fn drop(&mut self) {
        let _ = write_raw(self.address, &BYTECODE_VERIFIER_CALL);
        unsafe {
            k32::FlushInstructionCache(k32::GetCurrentProcess(), self.address as *const _, 5);
            let mut ignored = 0;
            k32::VirtualProtect(self.address as *mut _, 5, self.old_protection, &mut ignored);
        }
    }
}

fn call_load(
    thunk: usize,
    image_base: usize,
    lua_state: usize,
    chunkname: usize,
    bytecode: usize,
    size: usize,
) -> (i32, u32, usize, usize) {
    call_load_with_environment(thunk, image_base, lua_state, chunkname, bytecode, size, 0)
}

fn call_load_with_environment(
    thunk: usize,
    image_base: usize,
    lua_state: usize,
    chunkname: usize,
    bytecode: usize,
    size: usize,
    environment_index: i32,
) -> (i32, u32, usize, usize) {
                                                                            
                                                                             
                                                                         
    let _patch_lock = if size >= 280 {
        Some(BYTECODE_PATCH_LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner()))
    } else { None };
    let _verifier_patch = if size >= 280 {
        VerifierPatch::install(image_base).ok()
    } else { None };
    let mut fault: u32 = 0;
    let status = with_guest_fs(|| guard::guarded(
        || unsafe {
            let function: LoadFn = core::mem::transmute(thunk);
            function(lua_state, chunkname, bytecode, size, environment_index)
        },
        |code| {
            fault = code;
            FAULT_IN_LOAD
        },
    ));
    let (_, address, instruction) = if fault != 0 { guard::last_fault_detail() } else { (0, 0, 0) };
    (status, fault, address, instruction)
}

                                                                              
                                                                           
pub fn load_into_state(snapshot: &Snapshot, lua_state: usize, bytecode: &[u8], chunk: &str) -> Result<(), String> {
    load_into_state_format(snapshot, lua_state, bytecode, chunk, true, false)
}

                                                                            
                                                                              
                                                                               
pub fn load_into_state_with_environment(snapshot: &Snapshot, lua_state: usize,
    bytecode: &[u8], chunk: &str, environment: usize) -> Result<(), String> {
    const PUSH_VALUE_RVA: usize = 0x236_45cc;                                       
    const LUA_GLOBALSINDEX: i32 = -10002;
    if bytecode.is_empty() || chunk.as_bytes().contains(&0) {
        return Err("invalid chunk".into());
    }
    if !plausible_ptr(environment) || read_u8(environment + 1) != Some(TAG_TABLE as u8) {
        return Err("guest loader environment is not a valid table".into());
    }
    validate_thread(lua_state)?;
    let stack = read_ptr(lua_state + LS_STACK).filter(|&p| plausible_ptr(p))
        .ok_or("invalid guest stack bounds")?;
    let top = read_ptr(lua_state + LS_TOP).filter(|&p| plausible_ptr(p))
        .ok_or("invalid guest stack bounds")?;
    let offset = top.checked_sub(stack).filter(|n| n % TVALUE_STRIDE == 0)
        .ok_or("invalid guest stack bounds")?;
    struct Restore { state: usize, offset: usize, active: bool }
    impl Drop for Restore {
        fn drop(&mut self) { if self.active { let _ = restore_top(self.state, self.offset); } }
    }
    let mut restore = Restore { state: lua_state, offset, active: true };
    let mut fault = 0;
    with_guest_fs(|| guard::guarded(|| unsafe {
        let push: unsafe extern "sysv64" fn(usize, i32) =
            core::mem::transmute(snapshot.image_base + PUSH_VALUE_RVA);
        push(lua_state, LUA_GLOBALSINDEX);
    }, |code| { fault = code; }));
    if fault != 0 { return Err(format!("could not root the caller environment ({fault:#x})")); }
    let loaded_stack = read_ptr(lua_state + LS_STACK).filter(|&p| plausible_ptr(p))
        .ok_or("could not root the caller environment for loading")?;
    let loaded_top = read_ptr(lua_state + LS_TOP)
        .ok_or("could not root the caller environment for loading")?;
    let base = read_ptr(lua_state + LS_BASE)
        .ok_or("could not root the caller environment for loading")?;
    let slot = loaded_stack.checked_add(offset)
        .ok_or("could not root the caller environment for loading")?;
    if slot < base || (slot - base) % TVALUE_STRIDE != 0
        || (slot - base) / TVALUE_STRIDE >= i32::MAX as usize
        || loaded_top != slot + TVALUE_STRIDE || value_tag(slot) != TAG_TABLE
        || !write_ptr(slot, environment) || read_ptr(slot) != Some(environment) {
        return Err("could not root the caller environment for loading".into());
    }
    let environment_index = ((slot - base) / TVALUE_STRIDE + 1) as i32;
    let mut buffer = bytecode.to_vec();
    bytecode::remap_opcodes(&mut buffer)?;
    let mut name = Vec::with_capacity(chunk.len() + 2);
    name.push(b'=');
    name.extend_from_slice(chunk.as_bytes());
    name.push(0);
    let (status, fault, address, ip) = call_load_with_environment(
        snapshot.load, snapshot.image_base, lua_state, name.as_ptr() as usize,
        buffer.as_mut_ptr() as usize, buffer.len(), environment_index);
    if status == FAULT_IN_LOAD {
        return Err(format!("guest loader faulted ({fault:#x}, {address:#x}, {})",
            describe_ip(ip, snapshot.image_base)));
    }
    let after_stack = read_ptr(lua_state + LS_STACK).filter(|&p| plausible_ptr(p))
        .ok_or("guest stack changed unexpectedly after load")?;
    let first_slot = after_stack.checked_add(offset)
        .ok_or("guest stack changed unexpectedly after load")?;
    let function_slot = first_slot.checked_add(TVALUE_STRIDE)
        .ok_or("guest stack changed unexpectedly after load")?;
    let after_top = read_ptr(lua_state + LS_TOP)
        .ok_or("guest stack changed unexpectedly after load")?;
    let closure = read_ptr(function_slot).filter(|&p| plausible_ptr(p))
        .ok_or("loaded closure does not use the selected caller environment")?;
    if status != 0 || after_top != function_slot + TVALUE_STRIDE
        || value_tag(function_slot) != TAG_FUNCTION
        || read_u8(closure + 1) != Some(TAG_FUNCTION as u8)
        || read_u8(closure + 3) != Some(0)
        || read_u8(closure + 6) != Some(0)
        || read_ptr(closure + CLOSURE_ENV) != Some(environment) {
        return Err(if status == 0 {
            "loaded closure does not use the selected caller environment".into()
        } else { describe_value(function_slot) });
    }
    let mut cell = [0u8; TVALUE_STRIDE];
    if !read_raw(function_slot, &mut cell) || !write_raw(first_slot, &cell)
        || !restore_top(lua_state, offset + TVALUE_STRIDE) {
        return Err("could not release the loader environment stack slot".into());
    }
    restore.active = false;
    Ok(())
}

                                                                               
                                                                            
                                                                              
                                                                           
pub fn execute_user_on_state<F>(snapshot: &Snapshot, lua_state: usize,
    bytecode: &[u8], chunk: &str, environment: usize, argument_count: usize, write_args: F)
    -> Result<(), String>
where F: FnOnce(usize) -> Result<(), String> {
    if argument_count > 64 || snapshot.direct_pcall == 0
        || snapshot.synchronous_call == 0 || snapshot.image_base == 0 {
        return Err("invalid guest argument writer or VM call".into());
    }
    validate_thread(lua_state)?;
    let stack = read_ptr(lua_state + LS_STACK).filter(|&p| plausible_ptr(p))
        .ok_or("invalid guest stack before execute")?;
    let top = read_ptr(lua_state + LS_TOP).filter(|&p| p >= stack)
        .ok_or("invalid guest stack before execute")?;
    let offset = top.checked_sub(stack).filter(|n| n % TVALUE_STRIDE == 0)
        .ok_or("invalid guest stack before execute")?;
    struct Restore { state: usize, offset: usize, active: bool }
    impl Drop for Restore {
        fn drop(&mut self) { if self.active { let _ = restore_top(self.state, self.offset); } }
    }
    let mut restore = Restore { state: lua_state, offset, active: true };
    if environment != 0 {
        load_into_state_with_environment(snapshot, lua_state, bytecode, chunk, environment)?;
    } else {
        load_into_state(snapshot, lua_state, bytecode, chunk)?;
    }
    write_args(lua_state)?;
    let loaded_stack = read_ptr(lua_state + LS_STACK).filter(|&p| plausible_ptr(p))
        .ok_or("guest stack changed after load")?;
    let function_slot = loaded_stack.checked_add(offset)
        .ok_or("guest stack changed after load")?;
    let expected_top = function_slot.checked_add((argument_count + 1) * TVALUE_STRIDE)
        .ok_or("guest argument writer returned an unexpected stack")?;
    if read_ptr(lua_state + LS_TOP) != Some(expected_top)
        || value_tag(function_slot) != TAG_FUNCTION {
        return Err("guest argument writer returned an unexpected stack".into());
    }
    let mut namecall = namecall_generic_probe::Scope::begin(lua_state,
        snapshot.data_model_generation, function_slot, snapshot.image_base,
        snapshot.lua_state)
        .map_err(|e| format!("generic NAMECALL rejected: {e}"))?;
    let extra = read_ptr(lua_state + LS_EXTRA_SPACE).filter(|&p| plausible_ptr(p))
        .ok_or("foreign VM extra space is unavailable")?;
    let mut capability = capability_probe::Scope::begin(lua_state, extra,
        snapshot.data_model_generation, function_slot,
        capability_probe::Kind::PersistentUser, snapshot.lua_state)
        .map_err(|e| format!("foreign VM capability context rejected: {e}"))?;
    let mut target_snapshot = *snapshot;
    target_snapshot.lua_state = lua_state;
    target_snapshot.extra_space = extra;
    let mut identity = capability_probe::IdentitySetScope::new(lua_state, extra,
        snapshot.image_base, snapshot.data_model_generation);
    let (status, fault, address, ip) = {
        let _active = ActiveIdentityReset::new(&mut identity);
        call_direct_pcall(&target_snapshot, function_slot)
    };
                                                                          
    identity.restore()?;
    if fault != 0 || status == FAULT_IN_CALL {
        return Err(format!("foreign VM protected call faulted ({fault:#x}, {address:#x}, {})",
            describe_ip(ip, snapshot.image_base)));
    }
    capability.commit_protos()?;
    namecall.commit();
    let after_stack = read_ptr(lua_state + LS_STACK).filter(|&p| plausible_ptr(p))
        .ok_or("foreign VM returned an unexpected stack")?;
    let result_slot = after_stack.checked_add(offset)
        .ok_or("foreign VM returned an unexpected stack")?;
    if read_ptr(lua_state + LS_TOP) != Some(result_slot + TVALUE_STRIDE) {
        return Err("foreign VM returned an unexpected stack".into());
    }
    if status != 0 {
        return Err(format!("Actor chunk raised: {}", error_value(result_slot)));
    }
    let queued = value_tag(result_slot) == TAG_STRING
        && read_ptr(result_slot).and_then(read_guest_string).as_deref() == Some("queued");
    if !restore_top(lua_state, offset) {
        return Err("foreign VM result slot could not be released".into());
    }
    restore.active = false;
    if !queued { return Err("Actor task was not queued".into()); }
    Ok(())
}

                                                                            
                                                                       
pub fn load_guest_bytecode_into_state(snapshot: &Snapshot, lua_state: usize, bytecode: &[u8], chunk: &str) -> Result<(), String> {
    load_into_state_format(snapshot, lua_state, bytecode, chunk, false, true)
}

                                                                              
                                                                  
fn restore_load_top(lua_state: usize, offset: usize) -> Result<(), &'static str> {
    let stack = read_ptr(lua_state + LS_STACK).filter(|&p| plausible_ptr(p))
        .ok_or("guest stack is unreadable after load")?;
    let stack_last = read_ptr(lua_state + LS_STACK_LAST).filter(|&p| plausible_ptr(p))
        .ok_or("guest stack limit is unreadable after load")?;
    let top = stack.checked_add(offset)
        .filter(|&p| p >= stack && p <= stack_last)
        .ok_or("saved guest stack offset is outside the current stack")?;
    if !write_ptr(lua_state + LS_TOP, top) || read_ptr(lua_state + LS_TOP) != Some(top) {
        return Err("guest stack top could not be restored after load");
    }
    Ok(())
}

            
       
                                                        
                                
                              
                              
                                                
                                               
                                               
                                                       
                                                                              
                                                          
                                                                               
                                                       
                                                                              
                                                          
                                                     
                                                                  
                                                      
                                                                  
 

fn load_into_state_format(snapshot: &Snapshot, lua_state: usize, bytecode: &[u8], chunk: &str, remap_stock: bool, literal_name: bool) -> Result<(), String> {
    if bytecode.is_empty() || chunk.as_bytes().contains(&0) {
        return Err("invalid chunk".into());
    }
    let stack = read_ptr_or(lua_state + LS_STACK, 0);
    let top = read_ptr_or(lua_state + LS_TOP, 0);
    let offset = top.checked_sub(stack).filter(|n| n % TVALUE_STRIDE == 0)
        .ok_or("invalid guest stack bounds")?;
    let mut buffer = bytecode.to_vec();
    if remap_stock { bytecode::remap_opcodes(&mut buffer)?; }
    // A literal name is an executor-internal label ("=synx_environment"); a
    // verbatim name is exactly what stock loadstring would hand to luau_load,
    // where only '=' and '@' prefixes are special and everything else is
    // rendered as [string "..."].
    let mut name = Vec::with_capacity(chunk.len() + 2);
    if literal_name { name.push(b'='); }
    name.extend_from_slice(chunk.as_bytes());
    name.push(0);

    // User and loadstring chunks run against the per-thread script view so
    // getfenv() never aliases getgenv(); bootstrap stages keep the executor env.
    // Every chunk runs against the per-script view so executor closures keep
    // their overrides even after those names are removed from the shared
    // executor table (game scripts must see the untouched game environment).
    let script_environment = crate::env_native::script_environment();
    let mut environment_index = 0i32;
    if script_environment != 0 {
        if !crate::env_native::push_environment_cell(lua_state, script_environment) {
            let _ = restore_load_top(lua_state, offset);
            return Err("could not root the script environment for loading".into());
        }
        let base = read_ptr_or(lua_state + LS_BASE, 0);
        let env_slot = stack.checked_add(offset).filter(|&p| plausible_ptr(p));
        let slot_index = env_slot.and_then(|slot| slot.checked_sub(base))
            .filter(|difference| difference % TVALUE_STRIDE == 0)
            .map(|difference| difference / TVALUE_STRIDE + 1);
        match slot_index.and_then(|index| i32::try_from(index).ok()) {
            Some(index) => environment_index = index,
            None => {
                let _ = restore_load_top(lua_state, offset);
                return Err("could not root the script environment for loading".into());
            }
        }
    }
    let (status, fault, address, ip) = call_load_with_environment(
        snapshot.load, snapshot.image_base, lua_state, name.as_ptr() as usize,
        buffer.as_mut_ptr() as usize, buffer.len(), environment_index,
    );
    if status == FAULT_IN_LOAD {
        let diagnostic = format!("guest loader faulted ({fault:#x}, {address:#x}, {})",
            describe_ip(ip, snapshot.image_base));
        return Err(match restore_load_top(lua_state, offset) {
            Ok(()) => diagnostic,
            Err(reason) => format!("{diagnostic}; {reason}"),
        });
    }
    let new_stack = read_ptr_or(lua_state + LS_STACK, 0);
    let new_top = read_ptr_or(lua_state + LS_TOP, 0);
    let slot = new_stack.checked_add(offset).filter(|&p| plausible_ptr(p));
    if script_environment != 0 {
        let function_slot = slot.and_then(|p| p.checked_add(TVALUE_STRIDE));
        let expected_top = function_slot.and_then(|p| p.checked_add(TVALUE_STRIDE));
        let valid = status == 0 && new_top == expected_top.unwrap_or(0)
            && function_slot.is_some_and(|p| value_tag(p) == TAG_FUNCTION);
        if valid {
            let function_slot = function_slot.unwrap();
            let slot = slot.unwrap();
            let mut cell = [0u8; TVALUE_STRIDE];
            if read_raw(function_slot, &mut cell) && write_raw(slot, &cell)
                && restore_load_top(lua_state, offset + TVALUE_STRIDE).is_ok() {
                return Ok(());
            }
        }
        let error = if new_top == expected_top.unwrap_or(0) {
            function_slot.map(describe_value).unwrap_or_else(|| format!("guest loader returned {status}"))
        } else {
            format!("guest loader returned {status}")
        };
        return Err(match restore_load_top(lua_state, offset) {
            Ok(()) => error,
            Err(reason) => format!("{error}; {reason}"),
        });
    }
    let expected_top = slot.and_then(|p| p.checked_add(TVALUE_STRIDE));
    let Some((slot, expected_top)) = slot.zip(expected_top) else {
        let diagnostic = "invalid guest stack after load";
        return Err(match restore_load_top(lua_state, offset) {
            Ok(()) => diagnostic.to_string(),
            Err(reason) => format!("{diagnostic}; {reason}"),
        });
    };
    if status == 0 && new_top == expected_top && value_tag(slot) == TAG_FUNCTION {
        return Ok(());
    }
    let error = if new_top == expected_top {
        describe_value(slot)
    } else {
        format!("guest loader returned {status}")
    };
    Err(match restore_load_top(lua_state, offset) {
        Ok(()) => error,
        Err(reason) => format!("{error}; {reason}"),
    })
}

                                                                            
   
                                                                                 
                                                                            
                                                                      
   
                                                                             
                                                                              
                                                                               
                                                                              
                                            
#[allow(dead_code)]
fn call_pcall(
    thunk: usize,
    lua_state: usize,
    nresults: i32,
) -> (i32, u32, usize, usize) {
    let mut fault: u32 = 0;
    let status = guard::guarded(
        || unsafe {
            let function: ProtectedCallFn = core::mem::transmute(thunk);
            function(lua_state, 0, nresults, 0)
        },
        |code| {
            fault = code;
            FAULT_IN_CALL
        },
    );
    let (_, address, instruction) = if fault != 0 { guard::last_fault_detail() } else { (0, 0, 0) };
    (status, fault, address, instruction)
}

#[repr(C)]
struct CallS { func: usize, nresults: i32, padding: i32 }

fn call_direct_pcall(snapshot: &Snapshot, slot: usize) -> (i32, u32, usize, usize) {
    let stack = read_ptr_or(snapshot.lua_state + LS_STACK, 0);
    if !plausible_ptr(stack) || slot < stack {
        return (FAULT_IN_CALL, 0, stack, 0);
    }
    let mut call = CallS { func: slot, nresults: 1, padding: 0 };
    let mut fault = 0;
    let status = with_guest_fs(|| guard::guarded(|| unsafe {
        let function: unsafe extern "system" fn(usize, usize, usize, isize, isize) -> i32 = core::mem::transmute(snapshot.direct_pcall);
        function(snapshot.lua_state, snapshot.synchronous_call, &mut call as *mut CallS as usize, (slot - stack) as isize, 0)
    }, |code| { fault = code; FAULT_IN_CALL }));
    let (_, address, ip) = if fault != 0 { guard::last_fault_detail() } else { (0, 0, 0) };
    (status, fault, address, ip)
}
                                                                                     
fn describe_ip(ip: usize, image_base: usize) -> String {
    if image_base != 0 && ip >= image_base && ip < image_base + 0x800_0000 {
        format!("image+{:#x}", ip - image_base)
    } else {
        format!("{ip:#x}")
    }
}

fn hex(code: u32) -> String {
    format!("{code:#010x}")
}

fn is_drawing_bootstrap_chunk(chunk: &str) -> bool {
    matches!(chunk, "synx_drawing_library_preflight" | "synx_drawing_library")
}

                                                                                    
fn run(snapshot: &Snapshot, bytecode: &[u8], chunk: &str, mode: OpcodeMode) -> Outcome {
    let mut notes: Vec<String> = Vec::new();
    let run_started = Instant::now();
    let lua_state = snapshot.lua_state;

    if let Err(reason) = validate_thread(lua_state) {
        return Outcome::fail(format!("guest state invalid before load: {reason}"));
    }

    let stack_before = read_ptr_or(lua_state + LS_STACK, 0);
    let top_before = read_ptr_or(lua_state + LS_TOP, 0);
    let Some(slot_offset) = top_before.checked_sub(stack_before).filter(|offset| offset % TVALUE_STRIDE == 0) else {
        return Outcome::fail("invalid guest stack bounds");
    };
    let state_status = read_u8(lua_state + LS_STATUS).unwrap_or(255);
    if state_status != 0 {
        return Outcome::fail(format!("guest thread is not idle (status={state_status:#x}); use a fresh game session"));
    }

    let extra = snapshot.extra_space;
    if lift_identity() {
        notes.push(format!(
            "identity lift unavailable: live extra+0x60 is a pointer, not an identity (extra={extra:#x})"
        ));
    } else {
        notes.push(format!("identity untouched (extra={extra:#x})"));
    }

    let mut name: Vec<u8> = Vec::with_capacity(chunk.len() + 2);
    name.push(b'=');
    name.extend_from_slice(chunk.as_bytes());
    name.push(0);

    let attempts: Vec<OpcodeMode> = match mode {
        OpcodeMode::Auto => vec![OpcodeMode::Wire],
        other => vec![other],
    };

    let mut loaded = false;
    let mut last_status = 0i32;
    let mut closure_tag = u32::MAX;
    // Every chunk runs against the per-script view so executor closures keep
    // their overrides even after those names are removed from the shared
    // executor table (game scripts must see the untouched game environment).
    let script_environment = crate::env_native::script_environment();

    for attempt in attempts {
        let mut buffer = bytecode.to_vec();
        match attempt {
            OpcodeMode::Raw => notes.push("encoding=raw".into()),
            OpcodeMode::Wire => match bytecode::remap_opcodes(&mut buffer) {
                Ok(stats) => notes.push(format!(
                    "encoding=wire version={} types={} protos={} instructions={} highest_op={}",
                    stats.version,
                    stats.types_version,
                    stats.prototypes,
                    stats.instructions,
                    stats.highest_opcode
                )),
                Err(reason) => {
                    notes.push(format!("encoding=wire failed: {reason}"));
                    continue;
                }
            },
            OpcodeMode::Auto => unreachable!("auto expands to concrete attempts"),
        }

        let mut environment_index = 0i32;
        if script_environment != 0 {
            if !crate::env_native::push_environment_cell(lua_state, script_environment) {
                let _ = restore_top(lua_state, slot_offset);
                return Outcome::fail("could not root the script environment for loading");
            }
            let base = read_ptr_or(lua_state + LS_BASE, 0);
            let env_slot = read_ptr_or(lua_state + LS_STACK, 0) + slot_offset;
            let index = env_slot.checked_sub(base)
                .filter(|difference| difference % TVALUE_STRIDE == 0)
                .map(|difference| difference / TVALUE_STRIDE + 1)
                .and_then(|index| i32::try_from(index).ok());
            match index {
                Some(index) => environment_index = index,
                None => {
                    let _ = restore_top(lua_state, slot_offset);
                    return Outcome::fail("could not root the script environment for loading");
                }
            }
        }
        let load_started = Instant::now();
        let (status, fault, fault_address, fault_ip) = call_load_with_environment(
            snapshot.load,
            snapshot.image_base,
            lua_state,
            name.as_ptr() as usize,
            buffer.as_mut_ptr() as usize,
            buffer.len(),
            environment_index,
        );
        notes.push(format!("timing guest_load_ms={} elapsed_ms={}",
            load_started.elapsed().as_millis(), run_started.elapsed().as_millis()));
        let fs_recoveries = guard::last_fs_recoveries();
        notes.push(format!("guest FS entry={:#x} call={:#x}",
            LAST_FS_ENTRY.with(|slot| slot.get()),
            LAST_FS_GUEST.with(|slot| slot.get())));
        if fs_recoveries != 0 {
            notes.push(format!("restored guest FS base {fs_recoveries} time(s) during load"));
        }
        if status == FAULT_IN_LOAD {
            notes.push(format!(
                "luau_load faulted ({}, data={fault_address:#x}, at {}, fs_base={:#x}, fs_entry={:#x}, fs_call={:#x})",
                hex(fault),
                describe_ip(fault_ip, snapshot.image_base),
                guard::last_fault_fs_base(),
                LAST_FS_ENTRY.with(|slot| slot.get()),
                LAST_FS_GUEST.with(|slot| slot.get())
            ));
                                                                                     
            return Outcome { ok: false, faulted: true,
                diagnostic: format!("luau_load faulted ({}, data={fault_address:#x}, at {}, fs_base={:#x}, fs_entry={:#x}, fs_call={:#x})", hex(fault), describe_ip(fault_ip, snapshot.image_base), guard::last_fault_fs_base(), LAST_FS_ENTRY.with(|slot| slot.get()), LAST_FS_GUEST.with(|slot| slot.get())),
                returned: String::new(), notes };

        }
        if status == 0 {
            if script_environment != 0 {
                let stack_after = read_ptr_or(lua_state + LS_STACK, 0);
                let first_slot = stack_after + slot_offset;
                let function_slot = first_slot + TVALUE_STRIDE;
                let top_after = read_ptr_or(lua_state + LS_TOP, 0);
                if top_after == function_slot + TVALUE_STRIDE
                    && value_tag(function_slot) == TAG_FUNCTION {
                    let mut cell = [0u8; TVALUE_STRIDE];
                    if read_raw(function_slot, &mut cell) && write_raw(first_slot, &cell)
                        && write_ptr(lua_state + LS_TOP, first_slot + TVALUE_STRIDE) {
                        // Environment slot replaced by the loaded closure.
                    } else {
                        let _ = restore_top(lua_state, slot_offset);
                        return Outcome::fail("could not normalize loaded closure stack");
                    }
                } else {
                    let _ = restore_top(lua_state, slot_offset);
                    return Outcome::fail("guest loader returned an unexpected environment stack");
                }
            }
            let top_after = read_ptr_or(lua_state + LS_TOP, 0);
            let slot = read_ptr_or(lua_state + LS_STACK, 0) + slot_offset;
            let pushed = top_after.wrapping_sub(slot);
            closure_tag = value_tag(slot);
            notes.push(format!(
                "luau_load=0 pushed={pushed:#x} slot={slot:#x} tag={closure_tag} (function={TAG_FUNCTION})"
            ));
                                                               
            if pushed == TVALUE_STRIDE && closure_tag == TAG_FUNCTION {
                loaded = true;
                break;
            }
                                                                                 
            let here = read_window(slot, TVALUE_STRIDE);
            let above = read_window(slot + TVALUE_STRIDE, TVALUE_STRIDE);
            let dump = |bytes: &[u8]| {
                bytes
                    .iter()
                    .map(|byte| format!("{byte:02x}"))
                    .collect::<Vec<_>>()
                    .join(" ")
            };
            notes.push(format!(
                "  slot [{ }] tag+8={:?} tag+0xc={:?} | slot+0x10 [{ }] tag+8={:?} tag+0xc={:?}",
                dump(&here),
                read_u32(slot + 0x08),
                read_u32(slot + 0x0C),
                dump(&above),
                read_u32(slot + 0x18),
                read_u32(slot + 0x1C)
            ));
            notes.push("loader did not leave a function on the stack".into());
            let _ = restore_top(lua_state, slot_offset);
            break;
        }
        last_status = status;
        let error_top = read_ptr_or(lua_state + LS_TOP, 0);
        let error_slot = read_ptr_or(lua_state + LS_STACK, 0) + slot_offset;
        notes.push(format!("luau_load={status} top={error_top:#x} error={:?}",
            if error_top == error_slot + TVALUE_STRIDE {
                describe_value(error_slot)
            } else {
                "no error object".to_string()
            }));
        let _ = restore_top(lua_state, slot_offset);
    }

    if !loaded {
        return Outcome {
            ok: false,
            faulted: false,
            diagnostic: format!(
                "guest rejected the chunk (loader status {last_status}, closure tag={closure_tag})"
            ),
            returned: String::new(),
            notes,
        };
    }

    let function_slot = read_ptr_or(lua_state + LS_STACK, 0) + slot_offset;
    let identity_two = chunk == "synx_capability_probe_identity2";
    let tls_identity_eight = chunk == "synx_capability_probe_tls8";
    let default_user = chunk == "Synapse X User Script";
    // The upstream Drawing library parents a ScreenGui into hidden CoreGui.
                                                                             
                                                                             
    let drawing_chunk = is_drawing_bootstrap_chunk(chunk);
    let identity8_user_probe = chunk == "external_ui_identity8_probe" || default_user
        || drawing_chunk;
    let namecall_generic = chunk == "synx_namecall_generic_probe" || default_user;
    let persistent_active = persistent_capability_probe_enabled();
    let persistent_user = persistent_active && (chunk == "external_ui"
        || chunk == "synx_capability_probe_persistent" || namecall_generic
        || identity8_user_probe);
    let persistent_bootstrap = persistent_active && chunk.starts_with("synx_")
        && !chunk.starts_with("synx_capability_probe") && !namecall_generic;
    let drawing_bootstrap = persistent_bootstrap && drawing_chunk;
    if chunk == "synx_capability_probe_persistent" && !persistent_active {
        let _ = restore_top(lua_state, slot_offset);
        return Outcome::fail("persistent capability probe was not activated before bootstrap");
    }
    if namecall_generic && !persistent_active {
        let _ = restore_top(lua_state, slot_offset);
        return Outcome::fail("generic NAMECALL probe requires persistent executor ownership");
    }
    if identity8_user_probe && !persistent_active {
        let _ = restore_top(lua_state, slot_offset);
        return Outcome::fail("identity-8 user probe requires persistent executor ownership");
    }
    let namecall_started = Instant::now();
    let mut namecall_scope = if namecall_generic {
        match namecall_generic_probe::Scope::begin(lua_state,
            snapshot.data_model_generation, function_slot, snapshot.image_base, lua_state) {
            Ok(scope) => {
                notes.push(format!("executor-owned direct NAMECALLs lowered to generic: {}",
                    scope.changed_count()));
                Some(scope)
            }
            Err(reason) => {
                let _ = restore_top(lua_state, slot_offset);
                return Outcome::fail(format!("generic NAMECALL probe rejected: {reason}"));
            }
        }
    } else { None };
    if namecall_generic {
        notes.push(format!("timing namecall_scan_ms={} elapsed_ms={}",
            namecall_started.elapsed().as_millis(), run_started.elapsed().as_millis()));
    }
    let scope_kind = if drawing_bootstrap {
        Some(capability_probe::Kind::PersistentUser)
    } else if persistent_bootstrap {
        Some(capability_probe::Kind::PersistentBootstrap)
    } else if persistent_user {
        Some(capability_probe::Kind::PersistentUser)
    } else if tls_identity_eight {
        Some(capability_probe::Kind::TemporaryTlsIdentity8)
    } else if chunk == "synx_capability_probe" || identity_two {
        Some(capability_probe::Kind::Temporary { identity_two })
    } else { None };
    let persistent_scope = persistent_bootstrap || persistent_user;
    let capability_started = Instant::now();
    let mut capability_scope = if let Some(kind) = scope_kind {
        match capability_probe::Scope::begin(lua_state, snapshot.extra_space,
            snapshot.data_model_generation, function_slot, kind, lua_state) {
            Ok(scope) => {
                let initial_identity = read_u32(snapshot.extra_space + EXTRA_IDENTITY);
                notes.push(format!("executor-owned Proto mask applied; persistent={persistent_scope} initial_identity={initial_identity:?} tls8={tls_identity_eight}"));
                Some(scope)
            }
            Err(reason) => {
                                                                            
                                                                            
                                                                          
                let namecall_rollback = namecall_scope.as_mut()
                    .map(|scope| scope.restore()).transpose();
                let stack_released = restore_top(lua_state, slot_offset);
                let rollback_error = namecall_rollback.err();
                let cleanup_failed = rollback_error.is_some() || !stack_released;
                return Outcome {
                    ok: false,
                    faulted: cleanup_failed,
                    diagnostic: format!("capability probe rejected: {reason}{}{}",
                        rollback_error.map(|error| format!("; namecall rollback failed: {error}"))
                            .unwrap_or_default(),
                        if stack_released { "" } else { "; guest function slot could not be released" }),
                    returned: String::new(),
                    notes,
                };
            }
        }
    } else { None };
    if scope_kind.is_some() {
        notes.push(format!("timing capability_scope_ms={} elapsed_ms={}",
            capability_started.elapsed().as_millis(), run_started.elapsed().as_millis()));
    }
    let mut tls_scope = if tls_identity_eight {
        match capability_probe::TlsIdentity8Scope::begin(
            lua_state, snapshot.extra_space, snapshot.image_base) {
            Ok(scope) => {
                notes.push("engine TLS identity-8 context applied for one pcall".into());
                Some(scope)
            }
            Err(reason) => {
                if let Some(scope) = capability_scope.as_mut() {
                    if let Err(restore_reason) = scope.restore() {
                        return Outcome { ok: false, faulted: true,
                            diagnostic: format!("TLS probe rejected: {reason}; {restore_reason}"),
                            returned: String::new(), notes };
                    }
                }
                let _ = restore_top(lua_state, slot_offset);
                return Outcome::fail(format!("TLS probe rejected: {reason}"));
            }
        }
    } else { None };
    let mut identity_scope = persistent_user.then(||
        capability_probe::IdentitySetScope::new(
            lua_state, snapshot.extra_space, snapshot.image_base,
            snapshot.data_model_generation));
    if identity8_user_probe {
        let entry = identity_scope.as_mut()
            .ok_or_else(|| "identity-8 user probe has no executor identity scope".to_string())
            .and_then(|scope| scope.set(lua_state, 8));
        if let Err(reason) = entry {
            let mut cleanup_failures = Vec::new();
            if let Some(scope) = identity_scope.as_mut() {
                if let Err(error) = scope.restore() { cleanup_failures.push(error); }
            }
            if let Some(scope) = capability_scope.as_mut() {
                if let Err(error) = scope.restore() { cleanup_failures.push(error); }
            }
            if let Some(scope) = namecall_scope.as_mut() {
                if let Err(error) = scope.restore() { cleanup_failures.push(error); }
            }
            if !restore_top(lua_state, slot_offset) {
                cleanup_failures.push("could not release the guest function slot".into());
            }
            return Outcome {
                ok: false,
                faulted: reason.contains("rollback failed") || !cleanup_failures.is_empty(),
                diagnostic: format!("identity-8 user probe rejected: {reason}{}",
                    if cleanup_failures.is_empty() { String::new() }
                    else { format!("; cleanup failed: {}", cleanup_failures.join("; ")) }),
                returned: String::new(), notes,
            };
        }
        notes.push("engine and Luau identity-8 context entered for user pcall".into());
    }
    let pcall_started = Instant::now();
    let (status, fault, fault_address, fault_ip) = if let Some(scope) = identity_scope.as_mut() {
        let _active = ActiveIdentityReset::new(scope);
        call_direct_pcall(snapshot, function_slot)
    } else {
        call_direct_pcall(snapshot, function_slot)
    };
    notes.push(format!("timing guest_pcall_ms={} elapsed_ms={}",
        pcall_started.elapsed().as_millis(), run_started.elapsed().as_millis()));
                                                                          
                                                                       
    let tls_restoration = tls_scope.as_mut().map(|scope| scope.restore());
    let identity_restoration = identity_scope.as_mut().map(|scope| scope.restore());
    if let Some(scope) = capability_scope.as_mut() {
        let restoration = if persistent_scope && status != FAULT_IN_CALL {
            scope.restore_context()
        } else {
            scope.restore()
        };
        if let Err(reason) = restoration {
            return Outcome { ok: false, faulted: true, diagnostic: reason,
                returned: String::new(), notes };
        }
        notes.push(if persistent_scope && status != FAULT_IN_CALL {
            "temporary identity/thread context restored; owned Proto masks pending commit"
        } else {
            "temporary identity, thread and Proto capability fields restored"
        }.into());
    }
    if let Some(Err(reason)) = tls_restoration {
        return Outcome { ok: false, faulted: true, diagnostic: reason,
            returned: String::new(), notes };
    }
    if let Some(Err(reason)) = identity_restoration {
        return Outcome { ok: false, faulted: true, diagnostic: reason,
            returned: String::new(), notes };
    }
    let fs_recoveries = guard::last_fs_recoveries();
    notes.push(format!("luaD_pcall direct slot={function_slot:#x} status={status} fault={fault:#x} data={fault_address:#x} at {}", describe_ip(fault_ip, snapshot.image_base)));
    notes.push(format!("pcall FS recoveries={fs_recoveries} fault-time base={:#x}", guard::last_fault_fs_base()));
    if status == FAULT_IN_CALL {
        notes.push(format!(
            "pcall faulted ({}, data={fault_address:#x}, at {})",
            hex(fault),
            describe_ip(fault_ip, snapshot.image_base)
        ));
        return Outcome {
            ok: false,
            faulted: true,
            diagnostic: format!(
                "fault while running the chunk: {} reading {fault_address:#x} at {} (FS recoveries={fs_recoveries}, fault-time base={:#x})",
                hex(fault),
                describe_ip(fault_ip, snapshot.image_base),
                guard::last_fault_fs_base()
            ),
            returned: String::new(),
            notes,
        };
    }

    let top_after = read_ptr_or(lua_state + LS_TOP, 0);
    let state_status = read_u8(lua_state + LS_STATUS).unwrap_or(255);
    if state_status != 0 {
        return Outcome { ok: false, faulted: false,
            diagnostic: format!("dispatch did not complete: pcall={status}, thread status={state_status:#x}"),
            returned: String::new(), notes };
    }
    let result_slot = read_ptr_or(lua_state + LS_STACK, 0) + slot_offset;
    if top_after != result_slot + TVALUE_STRIDE {
        return Outcome { ok: false, faulted: false,
            diagnostic: format!("dispatch returned an unexpected stack: top={top_after:#x}, result={result_slot:#x}"),
            returned: String::new(), notes };
    }
    let returned = describe_value(result_slot);
    let raised = if status != 0 { Some(error_value(result_slot)) } else { None };
    if !restore_top(lua_state, slot_offset) {
        return Outcome::fail("could not release the guest result slot");
    }
    notes.push(format!(
        "pcall={status} top_after={top_after:#x} returned={returned:?}"
    ));

    if persistent_scope {
        if let Some(scope) = capability_scope.as_mut() {
            if let Err(reason) = scope.commit_protos() {
                return Outcome { ok: false, faulted: true, diagnostic: reason,
                    returned: String::new(), notes };
            }
            notes.push("executor-owned Proto masks retained in mapped DLL lifetime".into());
        }
    }
    if let Some(scope) = namecall_scope.as_mut() {
        scope.commit();
        notes.push("executor-owned generic NAMECALL words retained for callback lifetime".into());
    }
    notes.push(format!("timing chunk_total_ms={}", run_started.elapsed().as_millis()));

    if status != 0 {
        let message = raised.unwrap_or(returned);
        return Outcome {
            ok: false,
            faulted: false,
            diagnostic: message.clone(),
            returned: message,
            notes,
        };
    }

    Outcome {
        ok: true,
        faulted: false,
        diagnostic: returned.clone(),
        returned,
        notes,
    }
}

                                        
   
                                                                             
                                                                        
                                                                                
                                                                                 
                                                                                
                                                
#[allow(dead_code)]
fn run_on_coroutine(
    snapshot: &Snapshot,
    bytecode: &[u8],
    chunk: &str,
    mode: OpcodeMode,
) -> Option<Outcome> {
    let mut notes: Vec<String> = Vec::new();
    let lua_state = snapshot.lua_state;

    let mut thread_fault: u32 = 0;
    let thread = guard::guarded(
        || unsafe {
            let function: NewThreadFn = core::mem::transmute(snapshot.new_thread);
            function(lua_state)
        },
        |code| {
            thread_fault = code;
            0usize
        },
    );
    let mut thread = thread;
    let mut used = "lua_newthread";
    if !plausible_ptr(thread) {
        let mut alt_fault: u32 = 0;
        thread = guard::guarded(
            || unsafe {
                let function: NewThreadFn = core::mem::transmute(snapshot.new_thread_alt);
                function(lua_state)
            },
            |code| {
                alt_fault = code;
                0usize
            },
        );
        used = "luaE_newthread";
        notes.push(format!(
            "lua_newthread gave {thread:#x} (fault {thread_fault:#x}); luaE_newthread fault {alt_fault:#x}"
        ));
        if !plausible_ptr(thread) {
            return Some(Outcome {
                ok: false,
                faulted: thread_fault != 0 || alt_fault != 0,
                diagnostic: format!(
                    "could not create a coroutine: lua_newthread fault {thread_fault:#x}, luaE_newthread fault {alt_fault:#x}"
                ),
                returned: String::new(),
                notes,
            });
        }
    }
    notes.push(format!(
        "coroutine {thread:#x} created via {used} (fault={thread_fault:#x})"
    ));

    if let Err(reason) = validate_thread(thread) {
        notes.push(format!("coroutine state rejected: {reason}"));
        return Some(Outcome {
            ok: false,
            faulted: false,
            diagnostic: format!("coroutine state rejected: {reason}"),
            returned: String::new(),
            notes,
        });
    }

    let mut name: Vec<u8> = Vec::with_capacity(chunk.len() + 2);
    name.push(b'=');
    name.extend_from_slice(chunk.as_bytes());
    name.push(0);

    let attempts: Vec<OpcodeMode> = match mode {
        OpcodeMode::Auto => vec![OpcodeMode::Wire, OpcodeMode::Raw],
        other => vec![other],
    };

    let mut loaded = false;
    let mut saw_fault = false;
    let mut last_status = 0i32;

    for attempt in attempts {
        let forum = read_ptr_or(thread + LS_TOP, 0);
        let mut buffer = bytecode.to_vec();
        match attempt {
            OpcodeMode::Raw => notes.push("encoding=raw".into()),
            OpcodeMode::Wire => match bytecode::remap_opcodes(&mut buffer) {
                Ok(stats) => notes.push(format!(
                    "encoding=wire protos={} instructions={} highest_op={}",
                    stats.prototypes, stats.instructions, stats.highest_opcode
                )),
                Err(reason) => {
                    notes.push(format!("encoding=wire failed: {reason}"));
                    continue;
                }
            },
            OpcodeMode::Auto => unreachable!("auto expands to concrete attempts"),
        }

        let (status, fault, address, ip) = call_load(
            snapshot.load,
            snapshot.image_base,
            thread,
            name.as_ptr() as usize,
            buffer.as_mut_ptr() as usize,
            buffer.len(),
        );
        if status == FAULT_IN_LOAD {
            saw_fault = true;
            notes.push(format!(
                "luau_load faulted ({}, data={address:#x}, at {}, fs_base={:#x})",
                hex(fault),
                describe_ip(ip, snapshot.image_base),
                guard::last_fault_fs_base()
            ));
            let _ = write_ptr(thread + LS_TOP, forum);
            continue;
        }
        if status == 0 {
            let top = read_ptr_or(thread + LS_TOP, 0);
            let pushed = top.wrapping_sub(forum);
            let tag = value_tag(forum);
            notes.push(format!(
                "luau_load=0 pushed={pushed:#x} slot={forum:#x} tag={tag}"
            ));
            if pushed == TVALUE_STRIDE {
                loaded = true;
                break;
            }
            let _ = write_ptr(thread + LS_TOP, forum);
            break;
        }
        last_status = status;
        notes.push(format!("luau_load={status}"));
        let _ = write_ptr(thread + LS_TOP, forum);
    }

    if !loaded {
        return Some(Outcome {
            ok: false,
            faulted: saw_fault,
            diagnostic: format!("guest rejected the chunk (loader status {last_status})"),
            returned: String::new(),
            notes,
        });
    }

    let slot = read_ptr_or(thread + LS_TOP, 0).wrapping_sub(TVALUE_STRIDE);
                                                                                  
                                                  
    let (mut status, mut fault, mut address, mut ip) = call_pcall(snapshot.lua_pcall, thread, 1);
    notes.push(format!(
        "luaB_pcall on the coroutine: status={status} fault={} data={address:#x} at {}",
        hex(fault),
        describe_ip(ip, snapshot.image_base)
    ));
    if status == FAULT_IN_CALL {
        let (status2, fault2, address2, ip2) = call_resume(snapshot.resume, thread, lua_state);
        notes.push(format!(
            "resume fallback: status={status2} fault={} data={address2:#x} at {}",
            hex(fault2),
            describe_ip(ip2, snapshot.image_base)
        ));
        status = status2;
        fault = fault2;
        address = address2;
        ip = ip2;
    }
    if status == FAULT_IN_CALL {
        notes.push(format!(
            "resume faulted ({}, data={address:#x}, at {})",
            hex(fault),
            describe_ip(ip, snapshot.image_base)
        ));
        return Some(Outcome {
            ok: false,
            faulted: true,
            diagnostic: format!(
                "fault while resuming the chunk: {} reading {address:#x} at {}",
                hex(fault),
                describe_ip(ip, snapshot.image_base)
            ),
            returned: String::new(),
            notes,
        });
    }

    let returned = describe_value(slot);
    notes.push(format!("resume={status} returned={returned:?}"));

    if status != 0 {
        return Some(Outcome {
            ok: false,
            faulted: false,
            diagnostic: format!("chunk raised (resume status {status}): {returned}"),
            returned,
            notes,
        });
    }

    Some(Outcome {
        ok: true,
        faulted: false,
        diagnostic: returned.clone(),
        returned,
        notes,
    })
}

                                                               
#[allow(dead_code)]
fn call_resume(thunk: usize, thread: usize, from: usize) -> (i32, u32, usize, usize) {
    let mut fault: u32 = 0;
    let status = guard::guarded(
        || unsafe {
            let function: ResumeFn = core::mem::transmute(thunk);
            function(thread, from, 0)
        },
        |code| {
            fault = code;
            FAULT_IN_CALL
        },
    );
    let (_, address, instruction) = if fault != 0 { guard::last_fault_detail() } else { (0, 0, 0) };
    (status, fault, address, instruction)
}

                                                                       
fn restore_top(lua_state: usize, offset: usize) -> bool {
    let stack = read_ptr_or(lua_state + LS_STACK, 0);
    plausible_ptr(stack) && stack.checked_add(offset)
        .map(|top| write_ptr(lua_state + LS_TOP, top)).unwrap_or(false)
}

                                                                               
pub fn value_tag(slot: usize) -> u32 {
    read_u32(slot + TVALUE_TAG).unwrap_or(u32::MAX)
}

fn describe_value(slot: usize) -> String {
    let tag = value_tag(slot);
    let raw = read_u64(slot).unwrap_or(0);
    match tag {
        TAG_NIL => "nil".to_string(),
        TAG_BOOLEAN => format!("boolean {}", raw & 0xFF),
        TAG_NUMBER => format!("{}", f64::from_bits(raw)),
        TAG_STRING => match read_guest_string(raw as usize) {
            Some(text) => format!("{text:?}"),
            None => format!("string@{raw:#x}"),
        },
        TAG_TABLE => format!("table@{raw:#x}"),
        TAG_FUNCTION => format!("function@{raw:#x}"),
        TAG_THREAD => format!("thread@{raw:#x}"),
        other => format!("tag={other} raw={raw:#x}"),
    }
}

                                                                                
fn error_value(slot: usize) -> String {
    if value_tag(slot) == TAG_STRING {
        if let Some(raw) = read_u64(slot) {
            if let Some(text) = read_guest_string(raw as usize) {
                return text;
            }
        }
    }
    describe_value(slot)
}

fn read_guest_string(pointer: usize) -> Option<String> {
    if !plausible_ptr(pointer) {
        return None;
    }
    let length = read_u32(pointer + TSTRING_LEN)? as usize;
    if length > 4096 {
        return None;
    }
    if length == 0 { return Some(String::new()); }
    let mut buffer = vec![0u8; length];
    if !read_raw(pointer + TSTRING_DATA, &mut buffer) {
        return None;
    }
    Some(String::from_utf8_lossy(&buffer).into_owned())
}

                                                                   
   
                                                                                
                                                                               
                                   
pub fn probe_load(bytecode: &[u8], chunk: &str) -> String {
    let snapshot = match lock_engine().probe_snapshot() {
        Some(value) => value,
        None => return "probe could not resolve the guest chain".to_string(),
    };
    let lua_state = snapshot.lua_state;
    let mut report = String::new();

    let mut name: Vec<u8> = Vec::with_capacity(chunk.len() + 2);
    name.push(b'=');
    name.extend_from_slice(chunk.as_bytes());
    name.push(0);

    for attempt in [OpcodeMode::Wire, OpcodeMode::Raw] {
        let mut buffer = bytecode.to_vec();
        if attempt == OpcodeMode::Wire {
            match bytecode::remap_opcodes(&mut buffer) {
                Ok(stats) => report.push_str(&format!(
                    "wire: protos={} instructions={}\n",
                    stats.prototypes, stats.instructions
                )),
                Err(reason) => {
                    report.push_str(&format!("wire failed: {reason}\n"));
                    continue;
                }
            }
        }
        let before = read_window(lua_state, 0x90);
        let (status, fault, address, ip) = call_load(
            snapshot.load,
            snapshot.image_base,
            lua_state,
            name.as_ptr() as usize,
            buffer.as_mut_ptr() as usize,
            buffer.len(),
        );
        let after = read_window(lua_state, 0x90);
        report.push_str(&format!(
            "{attempt:?}: status={status} fault={fault:#x} data={address:#x} ip={} fs_base={:#x}\n",
            describe_ip(ip, snapshot.image_base),
            if fault != 0 { guard::last_fault_fs_base() } else { 0 }
        ));
        if before.len() != after.len() || before.is_empty() {
            report.push_str("  window unreadable\n");
            continue;
        }
        let mut changed = 0;
        let mut offset = 0usize;
        while offset + 8 <= before.len() {
            let old = u64::from_le_bytes(before[offset..offset + 8].try_into().unwrap());
            let new = u64::from_le_bytes(after[offset..offset + 8].try_into().unwrap());
            if old != new {
                changed += 1;
                report.push_str(&format!(
                    "  +{offset:#04x}: {old:#018x} -> {new:#018x} (delta {})\n",
                    new as i64 - old as i64
                ));
            }
            offset += 8;
        }
        if changed == 0 {
            report.push_str("  no word changed\n");
        }
                                                                               
                                             
        if before.len() >= 0x88 {
            let slot = u64::from_le_bytes(before[0x80..0x88].try_into().unwrap()) as usize;
            let value = read_window(slot, 0x10);
            report.push_str(&format!(
                "  pushed slot {slot:#x}: {}\n",
                value
                    .iter()
                    .map(|byte| format!("{byte:02x}"))
                    .collect::<Vec<_>>()
                    .join(" ")
            ));
            report.push_str(&format!(
                "  tag@+8={:?} tag@+0xc={:?}\n",
                read_u32(slot + 0x08),
                read_u32(slot + 0x0C)
            ));
            if status == 0 {
                let closure = read_ptr_or(slot, 0);
                let proto = read_ptr_or(closure + CLOSURE_PROTO, 0);
                report.push_str(&format!(
                    "  closure={closure:#x} proto={proto:#x} sizecode@+0xb8={:?} header={:02x?}\n",
                    read_u32(proto + 0xB8), read_window(closure, 0x20)
                ));
            }
                                                                                 
            let _ = write_ptr(lua_state + LS_TOP, slot);
        }
    }
    report
}

                                                                       
pub fn execute_bytecode(bytecode: &[u8], chunk: &str, mode: OpcodeMode) -> Outcome {
    let snapshot = {
        let mut engine = lock_engine();
        if !engine.ensure() {
            let reason = engine.last_fail().to_string();
            return Outcome::fail(if reason.is_empty() {
                "guest VM not attached".to_string()
            } else {
                format!("guest VM not attached: {reason}")
            });
        }
        engine.snapshot()
    };

    if BUSY
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return Outcome::fail("another chunk is still running in the guest");
    }
    struct BusyReset;
    impl Drop for BusyReset {
        fn drop(&mut self) {
            BUSY.store(false, Ordering::SeqCst);
        }
    }
    let _busy = BusyReset;
    let outcome = match catch_unwind(AssertUnwindSafe(|| run(&snapshot, bytecode, chunk, mode))) {
        Ok(outcome) => outcome,
        Err(payload) => {
            let detail = if let Some(text) = payload.downcast_ref::<&str>() {
                (*text).to_string()
            } else if let Some(text) = payload.downcast_ref::<String>() {
                text.clone()
            } else {
                "non-string panic payload".to_string()
            };
            let diagnostic = format!("internal panic while running chunk: {detail}");
            let mut engine = lock_engine();
            engine.invalidate(diagnostic.clone());
            drop(engine);
            Outcome {
                ok: false,
                faulted: true,
                diagnostic,
                returned: String::new(),
                notes: Vec::new(),
            }
        }
    };

    if outcome.faulted {
        let mut engine = lock_engine();
        engine.invalidate(outcome.diagnostic.clone());
    }
    outcome
}

                                                                          
pub fn ready_snapshot() -> Result<Snapshot, String> {
    let mut engine = lock_engine();
    if !engine.ensure() {
        let reason = engine.last_fail();
        return Err(if reason.is_empty() { "guest VM not attached".into() } else { reason.into() });
    }
    Ok(engine.snapshot())
}

pub fn identity() -> String {
    let mut engine = lock_engine();
    if !engine.ensure() {
        return String::new();
    }
    let guest = engine.guest();
    let session = guest.data_model();
    let player = guest.local_player();
    if !guest.is_instance(player) {
        return format!("0\t\t{session}");
    }
    let mut name = String::new();
    if !guest.name(player, &mut name) {
        return format!("0\t\t{session}");
    }
    let user_id = read_i64(player + PLAYER_USER_ID).unwrap_or(0);
    if user_id <= 0 {
        return format!("0\t\t{session}");
    }
    format!("{user_id}\t{name}\t{session}")
}

pub fn diagnose() -> String {
    let mut engine = lock_engine();
    engine.diagnose()
}

pub fn is_ready() -> bool {
    let mut engine = lock_engine();
    engine.ensure()
}

                                                           
pub fn session_generation() -> u64 {
    let mut engine = lock_engine();
    if !engine.ensure() {
        return 0;
    }
    engine.generation()
}

                                                                           
                                                                           
                                                                              
                                                             
pub fn poll_session_generation() -> u64 {
    if BUSY.load(Ordering::SeqCst) {
        return 0;
    }
    let mut engine = lock_engine();
    let previous = engine.guest.data_model();
    if !engine.guest.refresh() {
        engine.attached = false;
        return 0;
    }
    if engine.guest.data_model() != previous {
        engine.attached = false;
    }
    if !engine.ensure() {
        return 0;
    }
    engine.generation()
}

            
                             
                                          

           
                                                                              
                                                                                
                                                                      
                                                                               
                                                            
                                                                   
         
     
 

            
                           
                 

                                                               
                                                                        
     

           
                                                  
                           
                                                                            
                                                                      
                                                                         
                                                                                   
     

           
                                                            
                                                            
                                                                           
                                                            
                                                             
                                                           
                                                        
                                                         
                                        
                                          
                                         
                                           
                                         
                                          
                                            
                                           
                                             
                                            
                                                                    
                                                                   
                                          
                                                             
                                                                            
                                                                              
                                                  
                                                      
                                   
                                                                                       
                       
                                                
                                                 
                      
                                               
                                                      
                                          
                                                               
                                  
          
                                                                        
                                                                     
                                            
                                                                  
                                         
                                                                           
                                                                         
                                                                                     
                                         

                                                   
                                                                         
                                                                                     
                                     
                                               
                                                      
                                               
                                                                         
                                                

                                                                           
                                                      
                                                                          
                                                                         
                                                     

                                                                        
                                                                       
                                                               
                                                               
     

           
                                                                   
                                                            
                                                                           
                                                            
                                                             
                                                           
                                                                  
                                                            
                                                        
                                                         
                                        
                                          
                                         
                                           
                                         
                                          
                                            
                                           
                                             
                                            
                                              
                                                                   
                                          
                                                             
                                         
                                                        
                                   
                                                                                       
                       
                                                
                                                 
                      
                                               
                                                      
                                          
                                                               
                                  
          
                                                                           
                                        
                                                                
                                                                          
                                                                            
                                                            
                                                                
                                               
                                                                 
                                                
                                                   
                                                                 
                                               
                                                      
                                                                            
                             
                                                                
                                                  
                                                      
                                                                
                                                                      
                                                                 
                                                      
                                                                            
                                                                               
                                                                    
                             
                                                                
                                                                         
                                                  
                                                     
                                                   
                            
                                                    
                                                           
                                                    
                                                                         
                                                          
                                                           
                                                                          
                                                                    
                                                                 
                                                                           
                                                                        
                                                                 
                                                                    
                                                               
     
 
