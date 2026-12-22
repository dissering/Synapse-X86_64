                                                                           
   
                                                                            
                                                                           
                                                                              
                                                                           
                                                                           

use std::arch::asm;
use std::cell::RefCell;
use std::sync::RwLock;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};

use guest::exec::{DeferredCallbackScope, DeferredTagContext};
use guest::layout::{LS_GLOBAL, LS_GLOBALS};
use guest::memory::{plausible_ptr, read_ptr, read_u8, write_ptr};

use crate::communication::error::{record, ScriptErrorKind};
use crate::logging::trace;

                                                                         
                                                                
const PRE_RESUME_CALLBACK: usize = 0x650;
const POST_RESUME_CALLBACK: usize = 0x658;

#[derive(Clone, Copy)]
struct HookState {
    global: usize,
    image: usize,
    context: DeferredTagContext,
    original_pre: usize,
    original_post: usize,
}

                                                                            
                                                                            
                                                                
static STATES: RwLock<Vec<HookState>> = RwLock::new(Vec::new());
static ENABLED: AtomicBool = AtomicBool::new(false);
static FAULTED: AtomicBool = AtomicBool::new(false);
static ACTIVE_GLOBAL: AtomicUsize = AtomicUsize::new(0);
static IN_FLIGHT_PRE: AtomicUsize = AtomicUsize::new(0);
static PENDING_PAIRS: AtomicUsize = AtomicUsize::new(0);
static ACTIVE_SCOPES: AtomicUsize = AtomicUsize::new(0);
static ELEVATIONS: AtomicUsize = AtomicUsize::new(0);
static REJECTIONS: AtomicUsize = AtomicUsize::new(0);
static SESSION_GENERATION: AtomicU64 = AtomicU64::new(0);
static EPOCH: AtomicU64 = AtomicU64::new(1);

fn decrement(counter: &AtomicUsize) {
    let mut current = counter.load(Ordering::SeqCst);
    loop {
        let next = current.saturating_sub(1);
        match counter.compare_exchange_weak(current, next, Ordering::SeqCst, Ordering::SeqCst) {
            Ok(_) => break,
            Err(actual) => current = actual,
        }
    }
}

thread_local! {
    static RESUME_SCOPES: RefCell<Vec<(usize, u64, Option<DeferredCallbackScope>)>> =
        const { RefCell::new(Vec::new()) };
    static QUARANTINED_SCOPES: RefCell<Vec<DeferredCallbackScope>> =
        const { RefCell::new(Vec::new()) };
}

struct GuestFsRestore(usize);
impl GuestFsRestore {
    fn new() -> Self {
        let mut base = 0usize;
        unsafe { asm!("rdfsbase {}", out(reg) base, options(nostack, preserves_flags)); }
        if base == 0 { base = elixir_win::guard::expected_guest_fs(); }
        Self(base)
    }
}
impl Drop for GuestFsRestore {
    fn drop(&mut self) {
        unsafe { asm!("wrfsbase {}", in(reg) self.0, options(nostack, preserves_flags)); }
    }
}

fn current_state(lua_state: usize) -> Option<HookState> {
    let global = read_ptr(lua_state + LS_GLOBAL)?;
    let guard = STATES.read().unwrap_or_else(|poison| poison.into_inner());
    guard.iter().rev().find(|state| state.global == global).copied()
}

unsafe fn forward(address: usize, lua_state: usize) {
    if address != 0 {
        let callback: unsafe extern "sysv64" fn(usize) = unsafe { std::mem::transmute(address) };
        guest::exec::with_guest_fs(|| unsafe { callback(lua_state) });
    }
}

fn pop_matching(stack: &mut Vec<(usize, u64, Option<DeferredCallbackScope>)>, lua_state: usize)
    -> Option<(usize, u64, Option<DeferredCallbackScope>)> {
    if stack.last().is_some_and(|entry| entry.0 == lua_state) {
        stack.pop()
    } else { None }
}

unsafe extern "sysv64" fn pre_resume(lua_state: usize) {
    let epoch = EPOCH.load(Ordering::SeqCst);
    IN_FLIGHT_PRE.fetch_add(1, Ordering::SeqCst);
    let _fs = GuestFsRestore::new();
    let state = current_state(lua_state);
    if let Some(state) = state { unsafe { forward(state.original_pre, lua_state) }; }
    let active = ENABLED.load(Ordering::SeqCst)
        && !FAULTED.load(Ordering::SeqCst)
        && state.is_some_and(|state| state.global == ACTIVE_GLOBAL.load(Ordering::SeqCst));
    if !active {
        decrement(&IN_FLIGHT_PRE);
        return;
    }
    let scope = state.and_then(|state| {
            match guest::exec::begin_deferred_callback_scope(
                lua_state, state.context, state.image) {
                Ok(Some(scope)) => {
                    let count = ELEVATIONS.fetch_add(1, Ordering::Relaxed);
                    if count < 8 {
                        trace::info(&format!("executor signal callback elevated for one resume (state={lua_state:#x})"));
                    }
                    ACTIVE_SCOPES.fetch_add(1, Ordering::AcqRel);
                    Some(scope)
                }
                Ok(None) => None,
                Err(reason) => {
                    let count = REJECTIONS.fetch_add(1, Ordering::Relaxed);
                    if count < 8 {
                        trace::warn(&format!("executor signal callback context rejected: {reason}"));
                    }
                    FAULTED.store(true, Ordering::SeqCst);
                    ENABLED.store(false, Ordering::SeqCst);
                    None
                }
            }
        });
    PENDING_PAIRS.fetch_add(1, Ordering::SeqCst);
    RESUME_SCOPES.with(|stack| stack.borrow_mut().push((lua_state, epoch, scope)));
    decrement(&IN_FLIGHT_PRE);
}

unsafe extern "sysv64" fn post_resume(lua_state: usize) {
    let _fs = GuestFsRestore::new();
    let entry = RESUME_SCOPES.with(|stack| pop_matching(&mut stack.borrow_mut(), lua_state));
    if let Some((_, entry_epoch, scope)) = entry {
        if entry_epoch == EPOCH.load(Ordering::SeqCst) {
            decrement(&PENDING_PAIRS);
            if let Some(mut scope) = scope {
                if let Err(reason) = scope.restore() {
                    trace::error(&format!("executor signal callback restoration failed: {reason}"));
                    record(ScriptErrorKind::Internal, "Synapse X Executor",
                        &format!("signal callback restoration failed: {reason}"), "");
                    FAULTED.store(true, Ordering::SeqCst);
                    ENABLED.store(false, Ordering::SeqCst);
                    QUARANTINED_SCOPES.with(|pending| pending.borrow_mut().push(scope));
                } else {
                    decrement(&ACTIVE_SCOPES);
                }
            }
        }
    } else {
                                                                         
                                                                            
                                                                           
                                                                   
        let pending_other_state = RESUME_SCOPES.with(|stack| !stack.borrow().is_empty());
        if pending_other_state && ENABLED.load(Ordering::SeqCst)
            && current_state(lua_state).is_some_and(|state|
                state.global == ACTIVE_GLOBAL.load(Ordering::SeqCst)) {
            FAULTED.store(true, Ordering::SeqCst);
            ENABLED.store(false, Ordering::SeqCst);
            let message = format!("executor signal callback post-resume pairing mismatch for {lua_state:#x}");
            trace::error(&message);
            record(ScriptErrorKind::Internal, "Synapse X Executor", &message, "");
        }
    }
    if let Some(state) = current_state(lua_state) {
        unsafe { forward(state.original_post, lua_state) };
    }
}

fn restore_state(state: HookState) -> Result<(), String> {
    if read_ptr(state.global + PRE_RESUME_CALLBACK) == Some(pre_resume as *const () as usize)
        && !write_ptr(state.global + PRE_RESUME_CALLBACK, state.original_pre) {
        return Err("could not restore original pre-resume callback".into());
    }
    if read_ptr(state.global + POST_RESUME_CALLBACK) == Some(post_resume as *const () as usize)
        && !write_ptr(state.global + POST_RESUME_CALLBACK, state.original_post) {
        return Err("could not restore original post-resume callback".into());
    }
    Ok(())
}

pub fn install() -> Result<(), String> {
    let snapshot = guest::exec::ready_snapshot()?;
    let generation = snapshot.data_model_generation;
    let previous = SESSION_GENERATION.swap(generation, Ordering::SeqCst);
    let new_session = previous != 0 && previous != generation;
    if new_session {
        retire_previous_session();
        FAULTED.store(false, Ordering::SeqCst);
    }
    if FAULTED.load(Ordering::SeqCst) {
        return Err("deferred callback context is quarantined after a restore/pairing fault".into());
    }
    let global = read_ptr(snapshot.lua_state + LS_GLOBAL)
        .filter(|&ptr| plausible_ptr(ptr)).ok_or("guest global state is unreadable")?;
    let globals = read_ptr(snapshot.lua_state + LS_GLOBALS)
        .filter(|&ptr| plausible_ptr(ptr)).ok_or("executor global table is unreadable")?;
    let context = DeferredTagContext {
        generation,
        root_lua_state: snapshot.lua_state,
        global_state: global,
        executor_globals: globals,
    };
    if !new_session { uninstall()?; }
    let mut guard = STATES.write().map_err(|_| "deferred callback hook lock poisoned")?;
    let original_pre = read_ptr(global + PRE_RESUME_CALLBACK)
        .ok_or("pre-resume callback is unreadable")?;
    let original_post = read_ptr(global + POST_RESUME_CALLBACK)
        .ok_or("post-resume callback is unreadable")?;
    for original in [original_pre, original_post] {
        if original != 0 && (!plausible_ptr(original) || read_u8(original).is_none()) {
            return Err("guest resume callback pointer is invalid".into());
        }
    }
    if original_pre == pre_resume as *const () as usize
        || original_post == post_resume as *const () as usize {
        return Err("guest resume callback is already hooked without saved originals".into());
    }
                                                                           
                                                                             
                                                                         
    guard.push(HookState { global, image: snapshot.image_base, context,
        original_pre, original_post });
    if !write_ptr(global + PRE_RESUME_CALLBACK, pre_resume as *const () as usize)
        || read_ptr(global + PRE_RESUME_CALLBACK) != Some(pre_resume as *const () as usize) {
        return Err("could not hook pre-resume callback".into());
    }
    if !write_ptr(global + POST_RESUME_CALLBACK, post_resume as *const () as usize)
        || read_ptr(global + POST_RESUME_CALLBACK) != Some(post_resume as *const () as usize) {
        let rolled_back = write_ptr(global + PRE_RESUME_CALLBACK, original_pre)
            && read_ptr(global + PRE_RESUME_CALLBACK) == Some(original_pre);
        return Err(if rolled_back {
            "could not hook post-resume callback".into()
        } else {
            "could not hook post-resume callback or roll back pre-resume hook".into()
        });
    }
    ACTIVE_GLOBAL.store(global, Ordering::SeqCst);
    ENABLED.store(true, Ordering::SeqCst);
    trace::info(&format!("executor signal callback scopes installed for generation {}", context.generation));
    Ok(())
}

fn retire_previous_session() {
    EPOCH.fetch_add(1, Ordering::SeqCst);
    ENABLED.store(false, Ordering::SeqCst);
    ACTIVE_GLOBAL.store(0, Ordering::SeqCst);
    if let Ok(mut guard) = STATES.write() {
        for state in guard.iter().rev().copied() { let _ = restore_state(state); }
        guard.clear();
    }
    ACTIVE_SCOPES.store(0, Ordering::SeqCst);
    IN_FLIGHT_PRE.store(0, Ordering::SeqCst);
    PENDING_PAIRS.store(0, Ordering::SeqCst);
}

pub fn uninstall() -> Result<(), String> {
    ENABLED.store(false, Ordering::SeqCst);
    ACTIVE_GLOBAL.store(0, Ordering::SeqCst);
    for _ in 0..200 {
        if ACTIVE_SCOPES.load(Ordering::SeqCst) == 0
            && IN_FLIGHT_PRE.load(Ordering::SeqCst) == 0
            && PENDING_PAIRS.load(Ordering::SeqCst) == 0 { break; }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    if ACTIVE_SCOPES.load(Ordering::SeqCst) != 0
        || IN_FLIGHT_PRE.load(Ordering::SeqCst) != 0
        || PENDING_PAIRS.load(Ordering::SeqCst) != 0 {
        return Err("executor signal callback is still active".into());
    }
    let mut guard = STATES.write().map_err(|_| "deferred callback hook lock poisoned")?;
    for state in guard.iter().rev().copied() { restore_state(state)?; }
    guard.clear();
    Ok(())
}

            
           
                 

           
                                                          
                                              
                                               
                                                                                        
     

           
                                                                  
                                                                   
                                                           
                                   
                                                                              
                                                                              
                                                           
     
 
