                                                                
                                                                        
                                                                            
                          
use std::{arch::asm, collections::HashMap, ffi::c_char, sync::{Mutex, atomic::{AtomicUsize, Ordering}}};

use crate::native::support;
use guest::{Guest, layout::{LS_BASE, LS_EXTRA_SPACE, LS_GLOBAL, LS_GLOBALS,
    LS_STACK, LS_STACK_LAST, LS_TOP, TAG_BOOLEAN, TAG_NIL, TAG_NUMBER,
    TAG_STRING, TAG_TABLE, TAG_THREAD, TAG_FUNCTION, CLOSURE_PROTO,
    EXTRA_IDENTITY, TSTRING_DATA, TSTRING_LEN, TVALUE_STRIDE}, memory::{plausible_ptr,
    read_ptr, read_raw, read_u32, read_u8, read_i64,
    write_ptr, write_raw}};

const PUSH_CCLOSURE_RVA: usize = 0x236_554f;
const SET_FIELD_RVA: usize = 0x236_4694;
const PUSH_VALUE_RVA: usize = 0x236_45cc;
const CREATE_TABLE_RVA: usize = 0x236_5184;
const SET_METATABLE_RVA: usize = 0x236_5e24;
const PUSH_LSTRING_RVA: usize = 0x236_4f3d;
const ACTOR_SELECTOR_RVA: usize = 0x245_2940;
const ACTOR_WEAK_PAIR_RVA: usize = 0x223_4f19;
const ACTOR_WEAK_RELEASE_RVA: usize = 0x2c9_ee20;
const ACTOR_NEW_THREAD_RVA: usize = 0x245_2f1c;
const PUSH_INSTANCE_RVA: usize = 0x236_c332;
const WEAK_LOCK_RVA: usize = 0x2c9_ee50;
const PAIR_RELEASE_RVA: usize = 0x1bd_8cb0;
const ACTOR_VM_BASE: usize = 0x180;
const ACTOR_VM_STATE_SLOT: usize = 0x210;
// Selector initializes record + 0xD8 to a qword 1 when the VM is usable.
const ACTOR_VM_ENABLED: usize = 0xD8;
const ACTOR_EXTRA_PAIR: usize = 0x90;
const SCRIPT_EXTRA_PAIR: usize = 0x68;
const INSTANCE_PAIR_OFFSET: usize = 0x10;
const USERDATA_TAG: u32 = 8;
const LIGHTUSERDATA_TAG: u32 = 2;
const CLOSURE_CALLBACK: usize = 0x28;
// Pinned Roblox 2.750.0.2046 (build 25104) thread context layout:
// ExtraSpace+0x18 -> 56-byte shared context; context+0x28 ScriptContext;
// context+0x30 ActorVm (u8 +0x228 marks an Actor VM); ScriptContext+0xf8 ->
// parallel state; +0x555 is the active parallel-phase byte used by
// task.synchronize / task.desynchronize.
const EXTRA_PARALLEL_CONTEXT: usize = 0x18;
const PARALLEL_CONTEXT_ACTOR_VM: usize = 0x30;
const PARALLEL_CONTEXT_SCRIPT_CONTEXT: usize = 0x28;
const PARALLEL_CONTEXT_SIZE: usize = 0x38;
const ACTOR_VM_IS_ACTOR: usize = 0x228;
const PARALLEL_OWNER_STATE: usize = 0xf8;
const PARALLEL_STATE_ACTIVE: usize = 0x555;
const ACTOR_EXTRA_SIZE: usize = 0xb8;
const _: () = assert!(EXTRA_PARALLEL_CONTEXT + 16 <= ACTOR_EXTRA_SIZE);
const _: () = assert!(PARALLEL_CONTEXT_ACTOR_VM + 8 <= PARALLEL_CONTEXT_SIZE);
const _: () = assert!(PARALLEL_CONTEXT_SCRIPT_CONTEXT + 8 <= PARALLEL_CONTEXT_SIZE);
const LUA_GLOBALSINDEX: i32 = -10002;
const MAX_SOURCE: usize = 256 * 1024;
const MAX_WRAPPED_SOURCE: usize = MAX_SOURCE + 8192;
const MAX_ARGUMENTS: usize = 64;
const MAX_STRING_ARGUMENT: usize = 1024 * 1024;
const MAX_CORE_GUI_CHILDREN: usize = 4096;
const SELECTOR_PREFIX: [u8; 24] = [
    0x55,0x48,0x89,0xe5,0x41,0x57,0x41,0x56,
    0x41,0x55,0x41,0x54,0x53,0x48,0x83,0xec,
    0x48,0x49,0x89,0xd5,0x49,0x89,0xff,0x4c,
];
const WEAK_PAIR_PREFIX: [u8; 24] = [
    0x55,0x48,0x89,0xe5,0x41,0x57,0x41,0x56,
    0x53,0x48,0x83,0xec,0x18,0x48,0x89,0xfb,
    0x4c,0x8b,0x3d,0x40,0x89,0x13,0x05,0x49,
];
const WEAK_RELEASE_PREFIX: [u8; 24] = [
    0x48,0x8b,0x47,0x10,0x48,0x85,0xc0,0x74,
    0x13,0x48,0xc7,0xc0,0xff,0xff,0xff,0xff,
    0xf0,0x48,0x0f,0xc1,0x47,0x10,0x48,0x85,
];

static IMAGE_BASE: AtomicUsize = AtomicUsize::new(0);
static DATA_MODEL: AtomicUsize = AtomicUsize::new(0);
static ROOT_STATE: AtomicUsize = AtomicUsize::new(0);
static ROOT_GLOBAL: AtomicUsize = AtomicUsize::new(0);
static CALLBACK_IMAGE: AtomicUsize = AtomicUsize::new(0);
static SNAPSHOT: Mutex<Option<guest::exec::Snapshot>> = Mutex::new(None);
static ACTOR_ENVIRONMENTS: Mutex<Vec<ActorEnvironment>> = Mutex::new(Vec::new());
static RECOVERED_ACTOR_KEYS: Mutex<Option<HashMap<usize, usize>>> = Mutex::new(None);
static RECOVERED_ACTOR_SEQUENCE: AtomicUsize = AtomicUsize::new(1);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ActorEnvironment { state: usize, global: usize, game: usize, executor: usize, ready: bool }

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

struct RootRestore { state: usize, offset: usize, active: bool }
impl Drop for RootRestore {
    fn drop(&mut self) {
        if !self.active { return; }
        if let Some(stack) = read_ptr(self.state + LS_STACK).filter(|&p| plausible_ptr(p)) {
            if let Some(top) = stack.checked_add(self.offset) {
                let _ = write_ptr(self.state + LS_TOP, top);
            }
        }
    }
}

fn guarded<T: Copy>(call: impl FnOnce() -> T, fallback: T, label: &str) -> Result<T, String> {
    let mut fault = 0;
    let value = guest::exec::with_guest_fs(|| elixir_win::guard::guarded(call,
        |code| { fault = code; fallback }));
    if fault != 0 { Err(format!("{label} faulted ({fault:#x})")) } else { Ok(value) }
}

fn matching_prefix(image: usize, rva: usize, expected: &[u8; 24]) -> bool {
    let mut actual = [0u8; 24];
    image.checked_add(rva).is_some_and(|address| read_raw(address, &mut actual))
        && actual == *expected
}

fn verified_code(image: usize) -> bool {
    matching_prefix(image, ACTOR_SELECTOR_RVA, &SELECTOR_PREFIX)
        && matching_prefix(image, ACTOR_WEAK_PAIR_RVA, &WEAK_PAIR_PREFIX)
        && matching_prefix(image, ACTOR_WEAK_RELEASE_RVA, &WEAK_RELEASE_PREFIX)
}

fn argument_count(state: usize) -> Option<usize> {
    let base = read_ptr(state + LS_BASE).filter(|&p| plausible_ptr(p))?;
    let top = read_ptr(state + LS_TOP).filter(|&p| p >= base)?;
    ((top - base) % TVALUE_STRIDE == 0).then_some((top - base) / TVALUE_STRIDE)
}

fn cell(state: usize, index: usize) -> Option<usize> {
    let base = read_ptr(state + LS_BASE).filter(|&p| plausible_ptr(p))?;
    let top = read_ptr(state + LS_TOP)?;
    let slot = base.checked_add(index.checked_mul(TVALUE_STRIDE)?)?;
    (top >= slot.checked_add(TVALUE_STRIDE)?).then_some(slot)
}

fn instance_pair(game: &Guest, state: usize, index: usize) -> Option<[usize; 2]> {
    let slot = cell(state, index)?;
    if read_u32(slot + 12) != Some(USERDATA_TAG) { return None; }
    let userdata = read_ptr(slot).filter(|&p| plausible_ptr(p))?;
    if read_u8(userdata + 1) != Some(USERDATA_TAG as u8)
        || read_u32(userdata + 4)? < 16 { return None; }
    let first = read_ptr(userdata + INSTANCE_PAIR_OFFSET).filter(|&p| plausible_ptr(p))?;
    let second = read_ptr(userdata + INSTANCE_PAIR_OFFSET + 8).filter(|&p| plausible_ptr(p))?;
    game.is_instance(first).then_some([first, second])
}

fn decode_actor_state(record: usize) -> Option<usize> {
    if !plausible_ptr(record) || read_i64(record + ACTOR_VM_ENABLED) != Some(1) {
        return None;
    }
    let slot = record.checked_add(ACTOR_VM_STATE_SLOT)?;
    let bias = slot as u32;
    let low = read_u32(slot)?.wrapping_sub(bias);
    let high = read_u32(slot + 4)?.wrapping_sub(bias);
    let state = (u64::from(low) | (u64::from(high) << 32)) as usize;
    (plausible_ptr(state) && read_u8(state + 1) == Some(TAG_THREAD as u8))
        .then_some(state)
}

fn recovered_actor_key(actor_instance: usize, advance: bool) -> usize {
    let mut guard = RECOVERED_ACTOR_KEYS.lock().unwrap_or_else(|p| p.into_inner());
    let map = guard.get_or_insert_with(HashMap::new);
    let sequence = RECOVERED_ACTOR_SEQUENCE.fetch_add(1, Ordering::Relaxed);
    let key = 0x9000_0000_0000_0000usize | (sequence & 0x0fff_ffff_ffff_ffff);
    let entry = map.entry(actor_instance).or_insert(key);
    if advance { *entry = key; }
    *entry
}

fn select_actor_state(game: &Guest, image: usize, actor: &[usize; 2],
    main_global: usize) -> Result<usize, String> {
    let context = game.find_child_by_class(game.data_model(), "ScriptContext");
    if !plausible_ptr(context) {
        return Err("active ScriptContext is unavailable for Actor VM selection".into());
    }
    let descriptor = [2u64, 0, 0];
    let selector: unsafe extern "sysv64" fn(usize, *const u64, *const usize) -> usize =
        unsafe { std::mem::transmute(image + ACTOR_SELECTOR_RVA) };
    let query = |key_value: usize| -> Result<usize, String> {
        let key_pair = [key_value, 0usize];
        let record = guarded(|| unsafe { selector(context + ACTOR_VM_BASE,
            descriptor.as_ptr(), key_pair.as_ptr()) }, 0, "Actor VM selector")?;
        let state = decode_actor_state(record)
            .ok_or("Actor VM selector did not return a distinct active Lua VM")?;
        let actor_global = read_ptr(state + LS_GLOBAL).filter(|&p| plausible_ptr(p))
            .ok_or("Actor VM selector did not return a distinct active Lua VM")?;
        if actor_global == main_global {
            return Err("Actor VM selector did not return a distinct active Lua VM".into());
        }
        Ok(state)
    };
    match query(actor[0]) {
        Ok(state) => Ok(state),
        Err(first_error) => {
            // The engine selector caches an Actor VM record per Actor pointer
            // and never evicts an idle/dead record. A synthetic key allocates
            // a fresh Actor VM for the same Actor instance; keep the key stable
            // for reuse until that VM also retires.
            for attempt in 0..4 {
                let key = recovered_actor_key(actor[0], attempt > 0);
                if let Ok(state) = query(key) { return Ok(state); }
            }
            Err(first_error)
        }
    }
}

fn register_callback(state: usize, image: usize, name: &'static std::ffi::CStr,
    callback: unsafe extern "sysv64" fn(usize) -> i32) -> Result<(), String> {
    guarded(|| unsafe {
        let push: unsafe extern "sysv64" fn(usize,
            unsafe extern "sysv64" fn(usize) -> i32, *const c_char, i32, usize) =
            std::mem::transmute(image + PUSH_CCLOSURE_RVA);
        let set: unsafe extern "sysv64" fn(usize, i32, *const c_char) =
            std::mem::transmute(image + SET_FIELD_RVA);
        push(state, callback, name.as_ptr(), 0, 0);
        set(state, LUA_GLOBALSINDEX, name.as_ptr());
    }, (), "Actor native registration")
}

fn push_saved_environment(state: usize, selected: usize) -> i32 {
    if !plausible_ptr(selected) || read_u8(selected + 1) != Some(TAG_TABLE as u8) {
        return 0;
    }
    let Some(top) = read_ptr(state + LS_TOP).filter(|&p| plausible_ptr(p)) else { return 0; };
    let Some(last) = read_ptr(state + LS_STACK_LAST).filter(|&p| plausible_ptr(p) && p >= top)
        else { return 0; };
    if last - top < TVALUE_STRIDE { return 0; }
    let mut value = [0u8; TVALUE_STRIDE];
    value[..8].copy_from_slice(&(selected as u64).to_le_bytes());
    value[12..16].copy_from_slice(&TAG_TABLE.to_le_bytes());
    i32::from(write_raw(top, &value) && write_ptr(state + LS_TOP, top + TVALUE_STRIDE))
}

unsafe extern "sysv64" fn actor_getgenv(state: usize) -> i32 {
    let _fs = FsRestore::new();
    let global = read_ptr(state + LS_GLOBAL).unwrap_or(0);
    let selected = ACTOR_ENVIRONMENTS.lock().unwrap_or_else(|p| p.into_inner())
        .iter().find(|e| e.global == global && e.ready).map(|e| e.executor).unwrap_or(0);
    push_saved_environment(state, selected)
}

unsafe extern "sysv64" fn actor_getrenv(state: usize) -> i32 {
    let _fs = FsRestore::new();
    let global = read_ptr(state + LS_GLOBAL).unwrap_or(0);
    let selected = ACTOR_ENVIRONMENTS.lock().unwrap_or_else(|p| p.into_inner())
        .iter().find(|e| e.global == global && e.ready).map(|e| e.game).unwrap_or(0);
    push_saved_environment(state, selected)
}

fn actor_environment(state: usize) -> Option<ActorEnvironment> {
    let global = read_ptr(state + LS_GLOBAL)?;
    ACTOR_ENVIRONMENTS.lock().unwrap_or_else(|p| p.into_inner())
        .iter().find(|e| e.global == global).copied()
}

fn actor_executor_context(state: usize) -> bool {
    actor_environment(state).is_some_and(|env|
        read_ptr(state + LS_GLOBALS) == Some(env.executor))
}

fn argument_closure(state: usize) -> Option<usize> {
    let slot = cell(state, 0)?;
    if read_u32(slot + 12) != Some(TAG_FUNCTION) { return None; }
    read_ptr(slot).filter(|&p| plausible_ptr(p))
}

fn closure_is_c(closure: usize) -> Option<bool> {
    if read_u8(closure + 1) != Some(TAG_FUNCTION as u8) { return None; }
    match read_u8(closure + 3)? { 0 => Some(false), 1 => Some(true), _ => None }
}

fn callback_belongs_to_image(callback: usize, image: usize) -> bool {
    crate::native::origin::callback_belongs_to_cached_image(callback, image)
}

fn executor_closure(closure: usize) -> bool {
    match closure_is_c(closure) {
        Some(false) => read_ptr(closure + CLOSURE_PROTO)
            .is_some_and(guest::exec::is_executor_source_proto),
        Some(true) => !crate::native::hook::is_console_hooked(closure)
            && read_ptr(closure + CLOSURE_CALLBACK)
                .is_some_and(|callback| callback_belongs_to_image(callback,
                    CALLBACK_IMAGE.load(Ordering::Acquire))),
        None => false,
    }
}

unsafe extern "sysv64" fn actor_checkcaller(state: usize) -> i32 {
    let _fs = FsRestore::new();
    push_primitive(state, u64::from(actor_executor_context(state)), TAG_BOOLEAN)
        .map_or(0, |_| 1)
}

unsafe extern "sysv64" fn actor_iscclosure(state: usize) -> i32 {
    let _fs = FsRestore::new();
    let value = argument_closure(state).and_then(closure_is_c) == Some(true);
    push_primitive(state, u64::from(value), TAG_BOOLEAN).map_or(0, |_| 1)
}

unsafe extern "sysv64" fn actor_islclosure(state: usize) -> i32 {
    let _fs = FsRestore::new();
    let value = argument_closure(state).and_then(closure_is_c) == Some(false);
    push_primitive(state, u64::from(value), TAG_BOOLEAN).map_or(0, |_| 1)
}

unsafe extern "sysv64" fn actor_isexecutorclosure(state: usize) -> i32 {
    let _fs = FsRestore::new();
    let value = argument_closure(state).is_some_and(executor_closure);
    push_primitive(state, u64::from(value), TAG_BOOLEAN).map_or(0, |_| 1)
}

fn identity_arg(state: usize) -> Result<u32, String> {
    let slot = cell(state, 0).ok_or("identity must be a number")?;
    if read_u32(slot + 12) != Some(TAG_NUMBER) {
        return Err("identity must be a number".into());
    }
    let mut raw = [0u8; 8];
    if !read_raw(slot, &mut raw) { return Err("identity argument is unreadable".into()); }
    let value = f64::from_le_bytes(raw);
    if !value.is_finite() || value.fract() != 0.0 || value < 0.0 || value > 8.0 || value == 1.0 {
        return Err("identity must be 0 or an integer from 2 to 8".into());
    }
    Ok(value as u32)
}

unsafe extern "sysv64" fn actor_getidentity(state: usize) -> i32 {
    let _fs = FsRestore::new();
    let Some(extra) = read_ptr(state + LS_EXTRA_SPACE).filter(|&p| plausible_ptr(p))
        else { return 0; };
    let Some(identity) = read_u32(extra + EXTRA_IDENTITY) else { return 0; };
    push_primitive(state, (identity as f64).to_bits(), TAG_NUMBER).map_or(0, |_| 1)
}

unsafe extern "sysv64" fn actor_setidentity(state: usize) -> i32 {
    let _fs = FsRestore::new();
    match identity_arg(state).and_then(|value|
        guest::exec::set_thread_identity(state, value)) {
        Ok(()) => push_primitive(state, 1, TAG_BOOLEAN).map_or(0, |_| 1),
        Err(reason) => push_error(state, &reason),
    }
}

fn parallel_state(state: usize) -> Option<bool> {
    let extra = read_ptr(state.checked_add(LS_EXTRA_SPACE)?)
        .filter(|&p| plausible_ptr(p))?;
    let context = read_ptr(extra.checked_add(EXTRA_PARALLEL_CONTEXT)?)
        .filter(|&p| plausible_ptr(p))?;
    let actor_vm = read_ptr(context.checked_add(PARALLEL_CONTEXT_ACTOR_VM)?)
        .filter(|&p| plausible_ptr(p))?;
    if read_u8(actor_vm.checked_add(ACTOR_VM_IS_ACTOR)?)? == 0 {
        return Some(false);
    }
    let script_context = read_ptr(context.checked_add(PARALLEL_CONTEXT_SCRIPT_CONTEXT)?)
        .filter(|&p| plausible_ptr(p))?;
    let Some(parallel) = read_ptr(script_context.checked_add(PARALLEL_OWNER_STATE)?)
        .filter(|&p| plausible_ptr(p)) else { return Some(false); };
    Some(read_u8(parallel.checked_add(PARALLEL_STATE_ACTIVE)?)? != 0)
}

unsafe extern "sysv64" fn actor_isparallel(state: usize) -> i32 {
    let _fs = FsRestore::new();
    let value = parallel_state(state).unwrap_or(false);
    push_primitive(state, u64::from(value), TAG_BOOLEAN).map_or(0, |_| 1)
}

fn current_game() -> Option<Guest> {
    let image = IMAGE_BASE.load(Ordering::Acquire);
    let mut game = Guest::new();
    (image != 0 && game.attach_at(image)
        && game.data_model() == DATA_MODEL.load(Ordering::Acquire))
        .then_some(game)
}

// Resolve the actor that owns a thread in another VM and push its Instance
// onto the caller's stack. Used by signal dispatch to route foreign
// connection handlers into the owning actor VM.
pub(crate) fn push_actor_from_thread(caller: usize, thread: usize) -> bool {
    let image = IMAGE_BASE.load(Ordering::Acquire);
    let Some(game) = current_game() else { return false; };
    if image == 0 || !plausible_ptr(thread)
        || read_u8(thread + 1) != Some(TAG_THREAD as u8) {
        return false;
    }
    let Some(extra) = read_ptr(thread + LS_EXTRA_SPACE).filter(|&p| plausible_ptr(p))
        else { return false; };
    let pair = [read_ptr(extra + ACTOR_EXTRA_PAIR),
        read_ptr(extra + ACTOR_EXTRA_PAIR + 8)];
    let [Some(instance), Some(control)] = pair else { return false; };
    if instance == 0 && control == 0 { return false; }
    if !plausible_ptr(instance) || !plausible_ptr(control) { return false; }
    let Some(owners) = read_i64(control + 8)
        .filter(|&value| value >= -1 && value != i64::MAX) else { return false; };
    if owners == -1 { return false; }
    let Some(stack) = read_ptr(caller + LS_STACK).filter(|&p| plausible_ptr(p))
        else { return false; };
    let Some(top) = read_ptr(caller + LS_TOP).filter(|&p| p >= stack)
        else { return false; };
    let offset = top - stack;
    if offset % TVALUE_STRIDE != 0 { return false; }
    let lock: unsafe extern "sysv64" fn(usize) -> usize =
        unsafe { std::mem::transmute(image + WEAK_LOCK_RVA) };
    let Ok(acquired) = guarded(|| unsafe { lock(control) }, 0, "Actor weak lock") else {
        return false;
    };
    if acquired != control { return false; }
    let mut strong = [instance, control];
    let result = (|| -> Result<(), String> {
        if read_ptr(thread + LS_EXTRA_SPACE) != Some(extra)
            || read_ptr(extra + ACTOR_EXTRA_PAIR) != Some(instance)
            || read_ptr(extra + ACTOR_EXTRA_PAIR + 8) != Some(control) {
            return Err("Actor thread association changed".into());
        }
        let mut class_name = String::new();
        if !game.is_instance(instance) || !game.class_name(instance, &mut class_name)
            || class_name != "Actor" {
            return Err("thread does not belong to an Actor".into());
        }
        push_instance(caller, &strong, image)
    })();
    let release: unsafe extern "sysv64" fn(*mut usize) -> usize =
        unsafe { std::mem::transmute(image + PAIR_RELEASE_RVA) };
    let released = guarded(|| unsafe { release(strong.as_mut_ptr()) }, 0,
        "Actor weak release");
    if result.is_err() || released.is_err() {
        if let Some(top) = stack.checked_add(offset) {
            let _ = write_ptr(caller + LS_TOP, top);
        }
        return false;
    }
    true
}

unsafe extern "sysv64" fn actor_cloneref(state: usize) -> i32 {
    let _fs = FsRestore::new();
    let pair = current_game().and_then(|game| instance_pair(&game, state, 0));
    push_instance_or_nil(state, pair)
}

fn push_instance_or_nil(state: usize, pair: Option<[usize; 2]>) -> i32 {
    let offset = read_ptr(state + LS_STACK).and_then(|stack|
        read_ptr(state + LS_TOP).and_then(|top| top.checked_sub(stack)));
    if pair.is_some_and(|pair| push_instance(state, &pair,
        IMAGE_BASE.load(Ordering::Acquire)).is_ok()) { return 1; }
    if let (Some(stack), Some(offset)) = (read_ptr(state + LS_STACK), offset) {
        if let Some(top) = stack.checked_add(offset) {
            let _ = write_ptr(state + LS_TOP, top);
        }
    }
    push_primitive(state, 0, TAG_NIL).map_or(0, |_| 1)
}

unsafe extern "sysv64" fn actor_compareinstances(state: usize) -> i32 {
    let _fs = FsRestore::new();
    let equal = current_game().is_some_and(|game| {
        let left = instance_pair(&game, state, 0);
        let right = instance_pair(&game, state, 1);
        left.zip(right).is_some_and(|(a, b)| a[0] == b[0])
    });
    push_primitive(state, u64::from(equal), TAG_BOOLEAN).map_or(0, |_| 1)
}

unsafe extern "sysv64" fn actor_cache_registry_key(state: usize) -> i32 {
    let _fs = FsRestore::new();
    let image = IMAGE_BASE.load(Ordering::Acquire);
    if image == 0 { return 0; }
    push_primitive(state, (image + PUSH_INSTANCE_RVA) as u64, LIGHTUSERDATA_TAG)
        .map_or(0, |_| 1)
}

unsafe extern "sysv64" fn actor_cache_instance_key(state: usize) -> i32 {
    let _fs = FsRestore::new();
    let instance = current_game().and_then(|game|
        instance_pair(&game, state, 0).map(|pair| pair[0]));
    match instance {
        Some(pointer) => push_primitive(state, pointer as u64,
            LIGHTUSERDATA_TAG).map_or(0, |_| 1),
        None => push_primitive(state, 0, TAG_NIL).map_or(0, |_| 1),
    }
}

fn screen_gui(game: &Guest) -> Option<[usize; 2]> {
    let core = game.find_child_by_class(game.data_model(), "CoreGui");
    if !game.is_instance(core) { return None; }
    let holder = read_ptr(core + 0x70).filter(|&p| plausible_ptr(p))?;
    let begin = read_ptr(holder).filter(|&p| plausible_ptr(p))?;
    let end = read_ptr(holder + 8).filter(|&p| p >= begin)?;
    let bytes = end - begin;
    if bytes == 0 || bytes % 16 != 0 || bytes / 16 > MAX_CORE_GUI_CHILDREN {
        return None;
    }
    let mut first = None;
    for slot in (begin..end).step_by(16) {
        let (Some(instance), Some(control)) = (read_ptr(slot), read_ptr(slot + 8))
            else { continue; };
        let pair = [instance, control];
        if !plausible_ptr(pair[0]) || !plausible_ptr(pair[1])
            || !game.is_instance(pair[0]) || game.parent(pair[0]) != core { continue; }
        let mut class = String::new();
        if !game.class_name(pair[0], &mut class) || class != "ScreenGui" { continue; }
        if first.is_none() { first = Some(pair); }
        let mut name = String::new();
        if game.name(pair[0], &mut name) && name == "RobloxGui" {
            return Some(pair);
        }
    }
    first
}

unsafe extern "sysv64" fn actor_gethui(state: usize) -> i32 {
    let _fs = FsRestore::new();
    let pair = current_game().and_then(|game| screen_gui(&game));
    push_instance_or_nil(state, pair)
}

unsafe extern "sysv64" fn actor_hookfunction(state: usize) -> i32 {
    let _fs = FsRestore::new();
    let count = argument_count(state).unwrap_or(0);
    if count < 2 {
        return push_error(state, "hookfunction expects two functions");
    }
    for index in 0..2 {
        let Some(slot) = cell(state, index) else {
            return push_error(state, "hookfunction expects two functions");
        };
        if read_u32(slot + 12) != Some(TAG_FUNCTION) {
            return push_error(state, "hookfunction expects two functions");
        }
    }
    let Some(original) = cell(state, 0) else {
        return push_error(state, "hookfunction expects two functions");
    };
    let Some(top) = read_ptr(state + LS_TOP).filter(|&p| plausible_ptr(p)) else { return 0; };
    let Some(limit) = read_ptr(state + LS_STACK_LAST).filter(|&p| p >= top) else { return 0; };
    if limit - top < TVALUE_STRIDE { return push_error(state, "actor stack is full"); }
    let mut value = [0u8; TVALUE_STRIDE];
    if !read_raw(original, &mut value) || !write_raw(top, &value)
        || !write_ptr(state + LS_TOP, top + TVALUE_STRIDE) {
        return push_error(state, "hookfunction result is unavailable");
    }
    1
}

fn register_actor_environment(state: usize, image: usize) -> Result<(), String> {
    for (name, callback) in [
        (c"hookfunction", actor_hookfunction as unsafe extern "sysv64" fn(usize) -> i32),
        (c"getgenv", actor_getgenv as unsafe extern "sysv64" fn(usize) -> i32),
        (c"getrenv", actor_getrenv),
        (c"__synx_getrenv_raw", actor_getrenv),
        (c"getactorfromthread", actor_from_thread_raw),
        (c"getcurrentactor", actor_from_thread_raw),
        (c"get_current_actor", actor_from_thread_raw),
        (c"__synx_getscriptfromthread_raw", script_from_thread_raw),
        (c"checkcaller", actor_checkcaller),
        (c"iscclosure", actor_iscclosure),
        (c"islclosure", actor_islclosure),
        (c"isexecutorclosure", actor_isexecutorclosure),
        (c"checkclosure", actor_isexecutorclosure),
        (c"isourclosure", actor_isexecutorclosure),
        (c"getthreadidentity", actor_getidentity),
        (c"getidentity", actor_getidentity),
        (c"getthreadcontext", actor_getidentity),
        (c"setthreadidentity", actor_setidentity),
        (c"setidentity", actor_setidentity),
        (c"setthreadcontext", actor_setidentity),
        (c"isparallel", actor_isparallel),
        (c"is_parallel", actor_isparallel),
        (c"checkparallel", actor_isparallel),
        (c"gethui", actor_gethui),
        (c"get_hidden_ui", actor_gethui),
        (c"get_hidden_gui", actor_gethui),
        (c"__synapse_cloneref_raw", actor_cloneref),
        (c"__synapse_compareinstances_raw", actor_compareinstances),
        (c"__synapse_instance_cache_registry_key", actor_cache_registry_key),
        (c"__synapse_instance_cache_instance_key", actor_cache_instance_key),
        (c"getreg", super::gc::getreg),
    ] {
        register_callback(state, image, name, callback)?;
    }
    super::signal::register_actor_callbacks(state, image)?;
    Ok(())
}

fn restore_game_global(state: usize, global: usize, game: usize,
    executor: usize) -> Result<(), String> {
    if read_ptr(state + LS_GLOBAL) == Some(global)
        && read_ptr(state + LS_GLOBALS) == Some(executor) {
        if read_u8(game + 1) != Some(TAG_TABLE as u8)
            || read_u8(executor + 1) != Some(TAG_TABLE as u8) {
            return Err("Actor global tables expired before restoration".into());
        }
        if !write_ptr(state + LS_GLOBALS, game)
            || read_ptr(state + LS_GLOBALS) != Some(game) {
            return Err("Actor game global table could not be restored".into());
        }
    }
    Ok(())
}

fn rollback_environment(entry: ActorEnvironment) -> Result<(), String> {
    let result = restore_game_global(entry.state, entry.global,
        entry.game, entry.executor);
    ACTOR_ENVIRONMENTS.lock().unwrap_or_else(|p| p.into_inner())
        .retain(|env| env.global != entry.global);
    result
}

fn prepare_environment(state: usize, global: usize, image: usize) -> Result<usize, String> {
    let mut environments = ACTOR_ENVIRONMENTS.lock().unwrap_or_else(|p| p.into_inner());
    if let Some(existing) = environments.iter().find(|e| e.global == global).copied() {
        if existing.state == state && read_ptr(state + LS_GLOBALS) == Some(existing.executor) {
            let ready = existing.ready;
            let executor = existing.executor;
            drop(environments);
            if ready { return Ok(executor); }
            if let Err(reason) = register_actor_environment(state, image) {
                let rollback = rollback_environment(existing).err();
                return Err(format!("{reason}{}", rollback
                    .map(|e| format!("; {e}")).unwrap_or_default()));
            }
            let mut environments = ACTOR_ENVIRONMENTS.lock().unwrap_or_else(|p| p.into_inner());
            if let Some(entry) = environments.iter_mut().find(|e| e.global == global) {
                entry.ready = true;
            }
            return Ok(executor);
        }
        environments.retain(|e| e.global != global);
    }
    let game = read_ptr(state + LS_GLOBALS).filter(|&p| plausible_ptr(p))
        .ok_or("Actor game global table is unavailable")?;
    let top = read_ptr(state + LS_TOP).filter(|&p| plausible_ptr(p))
        .ok_or("Actor Lua stack is unavailable")?;
    let restore = RootRestore { state, offset: top.checked_sub(read_ptr(state + LS_STACK)
        .ok_or("Actor Lua stack is unavailable")?)
        .ok_or("Actor Lua stack is unavailable")?, active: true };
    guarded(|| unsafe {
        let create: unsafe extern "sysv64" fn(usize, i32, i32) =
            std::mem::transmute(image + CREATE_TABLE_RVA);
        let push: unsafe extern "sysv64" fn(usize, i32) =
            std::mem::transmute(image + PUSH_VALUE_RVA);
        let set: unsafe extern "sysv64" fn(usize, i32, *const c_char) =
            std::mem::transmute(image + SET_FIELD_RVA);
        let meta: unsafe extern "sysv64" fn(usize, i32) -> i32 =
            std::mem::transmute(image + SET_METATABLE_RVA);
        create(state, 0, 16);
        create(state, 0, 1);
        push(state, LUA_GLOBALSINDEX);
        set(state, -2, c"__index".as_ptr());
        meta(state, -2);
        push(state, -1);
        set(state, -2, c"_G".as_ptr());
    }, (), "Actor environment preparation")?;
    let slot = read_ptr(state + LS_STACK).and_then(|p| p.checked_add(restore.offset))
        .ok_or("Actor environment returned an invalid table")?;
    if read_ptr(state + LS_TOP) != Some(slot + TVALUE_STRIDE)
        || read_u32(slot + 12) != Some(TAG_TABLE) {
        return Err("Actor environment returned an invalid table".into());
    }
    let executor = read_ptr(slot).filter(|&p| plausible_ptr(p))
        .ok_or("Actor environment returned an invalid table")?;
    if !write_ptr(state + LS_GLOBALS, executor) {
        let _ = restore_game_global(state, global, game, executor);
        return Err("Actor global table could not be assigned".into());
    }
    let entry = ActorEnvironment { state, global, game, executor, ready: false };
    environments.push(entry);
    drop(environments);
    if let Err(reason) = register_actor_environment(state, image) {
        let rollback = rollback_environment(entry).err();
        return Err(format!("{reason}{}", rollback
            .map(|e| format!("; {e}")).unwrap_or_default()));
    }
    let mut environments = ACTOR_ENVIRONMENTS.lock().unwrap_or_else(|p| p.into_inner());
    if let Some(entry) = environments.iter_mut().find(|e| e.global == global) {
        entry.ready = true;
    }
    Ok(executor)
}

fn make_child(parent: usize, actor: &[usize; 2], image: usize, executor: usize)
    -> Result<(usize, RootRestore), String> {
    let stack = read_ptr(parent + LS_STACK).filter(|&p| plausible_ptr(p))
        .ok_or("Actor root Lua stack is invalid")?;
    let top = read_ptr(parent + LS_TOP).filter(|&p| p >= stack)
        .ok_or("Actor root Lua stack is invalid")?;
    let offset = top - stack;
    if offset % TVALUE_STRIDE != 0 {
        return Err("Actor root Lua stack is invalid".into());
    }
    let restore = RootRestore { state: parent, offset, active: true };
    let new_thread: unsafe extern "sysv64" fn(usize) -> usize =
        unsafe { std::mem::transmute(image + ACTOR_NEW_THREAD_RVA) };
    let child = guarded(|| unsafe { new_thread(parent) }, 0, "Actor newthread")?;
    let after_stack = read_ptr(parent + LS_STACK).filter(|&p| plausible_ptr(p))
        .ok_or("Actor VM did not create a rooted child thread")?;
    let slot = after_stack.checked_add(offset)
        .ok_or("Actor VM did not create a rooted child thread")?;
    if !plausible_ptr(child) || read_ptr(parent + LS_TOP) != Some(slot + TVALUE_STRIDE)
        || read_u32(slot + 12) != Some(TAG_THREAD) || read_ptr(slot) != Some(child)
        || read_ptr(child + LS_GLOBAL) != read_ptr(parent + LS_GLOBAL) {
        return Err("Actor VM did not create a rooted child thread".into());
    }
    if read_ptr(child + LS_GLOBALS) != Some(executor) {
        return Err("Actor child thread did not inherit the executor environment".into());
    }
    let extra = read_ptr(child + LS_EXTRA_SPACE).filter(|&p| plausible_ptr(p))
        .ok_or("Actor child thread already carries an owner association")?;
    if read_ptr(extra + ACTOR_EXTRA_PAIR) != Some(0)
        || read_ptr(extra + ACTOR_EXTRA_PAIR + 8) != Some(0) {
        return Err("Actor child thread already carries an owner association".into());
    }
    let maker: unsafe extern "sysv64" fn(*mut usize, usize) -> usize =
        unsafe { std::mem::transmute(image + ACTOR_WEAK_PAIR_RVA) };
    let mut weak = [0usize; 2];
    guarded(|| unsafe { maker(weak.as_mut_ptr(), actor[0]) }, 0,
        "Actor weak association")?;
    if weak != *actor {
        return Err("Actor weak association could not be acquired".into());
    }
    let installed = write_ptr(extra + ACTOR_EXTRA_PAIR, weak[0])
        && write_ptr(extra + ACTOR_EXTRA_PAIR + 8, weak[1])
        && read_ptr(extra + ACTOR_EXTRA_PAIR) == Some(weak[0])
        && read_ptr(extra + ACTOR_EXTRA_PAIR + 8) == Some(weak[1]);
    if !installed {
        let _ = write_ptr(extra + ACTOR_EXTRA_PAIR + 8, 0);
        let _ = write_ptr(extra + ACTOR_EXTRA_PAIR, 0);
        let release: unsafe extern "sysv64" fn(usize) -> usize =
            unsafe { std::mem::transmute(image + ACTOR_WEAK_RELEASE_RVA) };
        let _ = guarded(|| unsafe { release(weak[1]) }, 0,
            "Actor weak release");
        return Err("Actor child owner association could not be installed".into());
    }
    Ok((child, restore))
}

fn push_primitive(state: usize, raw: u64, tag: u32) -> Result<(), String> {
    let top = read_ptr(state + LS_TOP).filter(|&p| plausible_ptr(p))
        .ok_or("Actor argument stack is invalid")?;
    let limit = read_ptr(state + LS_STACK_LAST).filter(|&p| p >= top)
        .ok_or("Actor argument stack is full")?;
    if limit - top < TVALUE_STRIDE { return Err("Actor argument stack is full".into()); }
    let mut value = [0u8; TVALUE_STRIDE];
    value[..8].copy_from_slice(&raw.to_le_bytes());
    value[12..16].copy_from_slice(&tag.to_le_bytes());
    if !write_raw(top, &value) || !write_ptr(state + LS_TOP, top + TVALUE_STRIDE) {
        return Err("Actor argument stack could not be written".into());
    }
    Ok(())
}

fn push_instance(target: usize, pair: &[usize; 2], image: usize) -> Result<(), String> {
    let top = read_ptr(target + LS_TOP).filter(|&p| plausible_ptr(p))
        .ok_or("Actor argument stack is invalid")?;
    let stack = read_ptr(target + LS_STACK).filter(|&p| plausible_ptr(p))
        .ok_or("Actor argument stack is invalid")?;
    let offset = top.checked_sub(stack).filter(|n| n % TVALUE_STRIDE == 0)
        .ok_or("Actor argument stack is invalid")?;
    let push: unsafe extern "sysv64" fn(usize, *const usize) =
        unsafe { std::mem::transmute(image + PUSH_INSTANCE_RVA) };
    guarded(|| unsafe { push(target, pair.as_ptr()) }, (), "Actor Instance push")?;
    let slot = read_ptr(target + LS_STACK).and_then(|p| p.checked_add(offset))
        .ok_or("Actor VM could not marshal an Instance argument")?;
    let userdata = read_ptr(slot).filter(|&p| plausible_ptr(p))
        .ok_or("Actor VM could not marshal an Instance argument")?;
    if read_ptr(target + LS_TOP) == Some(slot + TVALUE_STRIDE)
        && read_u32(slot + 12) == Some(USERDATA_TAG)
        && read_ptr(userdata + INSTANCE_PAIR_OFFSET) == Some(pair[0])
        && read_ptr(userdata + INSTANCE_PAIR_OFFSET + 8) == Some(pair[1]) {
        Ok(())
    } else { Err("Actor VM could not marshal an Instance argument".into()) }
}

fn push_string(state: usize, bytes: &[u8], image: usize) -> Result<(), String> {
    let push: unsafe extern "sysv64" fn(usize, *const u8, usize) =
        unsafe { std::mem::transmute(image + PUSH_LSTRING_RVA) };
    guarded(|| unsafe { push(state, bytes.as_ptr(), bytes.len()) }, (),
        "Actor string push")
}

fn write_arguments(game: &Guest, caller: usize, target: usize, count: usize,
    image: usize) -> Result<(), String> {
    if argument_count(caller) != Some(count) {
        return Err("runonactor caller arguments changed".into());
    }
    for index in 2..count {
        let slot = cell(caller, index)
            .ok_or("runonactor argument is unreadable")?;
        let tag = read_u32(slot + 12)
            .ok_or("runonactor argument is unreadable")?;
        let result = match tag {
            TAG_NIL | TAG_BOOLEAN | TAG_NUMBER =>
                push_primitive(target, read_ptr(slot).unwrap_or(0) as u64, tag),
            TAG_STRING => {
                let string = read_ptr(slot).filter(|&p| plausible_ptr(p))
                    .ok_or("runonactor string argument is unreadable")?;
                let length = read_u32(string + TSTRING_LEN).map(|n| n as usize)
                    .filter(|&n| n <= MAX_STRING_ARGUMENT)
                    .ok_or("runonactor string argument is too large")?;
                let mut bytes = vec![0u8; length];
                if length != 0 && !read_raw(string + TSTRING_DATA, &mut bytes) {
                    return Err("runonactor string argument is unreadable".into());
                }
                push_string(target, &bytes, image)
            }
            USERDATA_TAG => instance_pair(game, caller, index)
                .ok_or_else(|| "runonactor Instance argument is invalid".to_string())
                .and_then(|pair| push_instance(target, &pair, image)),
            _ => Err(format!("runonactor cannot marshal argument {}", index - 1)),
        };
        result?;
    }
    Ok(())
}

fn push_error(caller: usize, message: &str) -> i32 {
    if push_primitive(caller, 0, TAG_NIL).is_err() { return 0; }
    if crate::native::fs::push_bytes(caller, message.as_bytes()) == 1 { 2 } else { 1 }
}

fn thread_owner(caller: usize, thread: usize, actor: bool) -> Result<bool, String> {
    let operation = if actor { "getactorfromthread" } else { "getscriptfromthread" };
    let owner_offset = if actor { ACTOR_EXTRA_PAIR } else { SCRIPT_EXTRA_PAIR };
    let image = IMAGE_BASE.load(Ordering::Acquire);
    let caller_global = read_ptr(caller + LS_GLOBAL).filter(|&p| plausible_ptr(p))
        .ok_or_else(|| format!("{operation} belongs to a retired guest VM"))?;
    let root_global = ROOT_GLOBAL.load(Ordering::Acquire);
    let foreign = ACTOR_ENVIRONMENTS.lock().unwrap_or_else(|p| p.into_inner())
        .iter().any(|e| e.global == caller_global);
    let mut game = Guest::new();
    if image == 0 || !game.attach_at(image)
        || game.data_model() != DATA_MODEL.load(Ordering::Acquire)
        || (caller_global != root_global && !foreign) {
        return Err(format!("{operation} belongs to a retired guest VM"));
    }
    if !plausible_ptr(thread) || read_u8(thread + 1) != Some(TAG_THREAD as u8)
        || read_ptr(thread + LS_GLOBAL) != Some(caller_global) {
        return Err(format!("{operation} expects a thread from the current VM"));
    }
    let extra = read_ptr(thread + LS_EXTRA_SPACE).filter(|&p| plausible_ptr(p))
        .ok_or("thread owner reference is unreadable")?;
    let pair = [read_ptr(extra + owner_offset),
        read_ptr(extra + owner_offset + 8)];
    let [Some(instance), Some(control)] = pair else {
        return Err("thread owner reference is unreadable".into());
    };
    if instance == 0 && control == 0 { return Ok(false); }
    if !plausible_ptr(instance) || !plausible_ptr(control) {
        return Err("thread script weak reference is invalid".into());
    }
    let owners = read_i64(control + 8)
        .filter(|&value| value >= -1 && value != i64::MAX)
        .ok_or("thread script weak reference is invalid")?;
    if owners == -1 { return Ok(false); }
    let stack = read_ptr(caller + LS_STACK).filter(|&p| plausible_ptr(p))
        .ok_or("thread script result stack is invalid")?;
    let top = read_ptr(caller + LS_TOP).filter(|&p| p >= stack)
        .ok_or("thread script result stack is invalid")?;
    let offset = top - stack;
    if offset % TVALUE_STRIDE != 0 {
        return Err("thread script result stack is invalid".into());
    }
    let lock: unsafe extern "sysv64" fn(usize) -> usize =
        unsafe { std::mem::transmute(image + WEAK_LOCK_RVA) };
    let acquired = guarded(|| unsafe { lock(control) }, 0, "thread script weak lock")?;
    if acquired == 0 { return Ok(false); }
    if acquired != control {
        return Err("thread script weak lock returned an invalid owner".into());
    }
    let mut strong = [instance, control];
    let result = (|| -> Result<bool, String> {
        if read_ptr(thread + LS_EXTRA_SPACE) != Some(extra)
            || read_ptr(extra + owner_offset) != Some(instance)
            || read_ptr(extra + owner_offset + 8) != Some(control) {
            return Err("thread owner reference changed while acquiring it".into());
        }
        let mut class_name = String::new();
        if !game.is_instance(instance) || !game.class_name(instance, &mut class_name)
            || (actor && class_name != "Actor")
            || (!actor && !matches!(class_name.as_str(),
                "Script" | "LocalScript" | "ModuleScript" | "CoreScript")) {
            return Err(if actor { "thread Actor reference does not name an Actor" }
                else { "thread script reference does not name a script" }.into());
        }
        push_instance(caller, &strong, image)?;
        Ok(true)
    })();
    let release: unsafe extern "sysv64" fn(*mut usize) -> usize =
        unsafe { std::mem::transmute(image + PAIR_RELEASE_RVA) };
    let released = guarded(|| unsafe { release(strong.as_mut_ptr()) }, 0,
        "thread script temporary reference release");
    if let Err(reason) = released {
        if let Some(stack) = read_ptr(caller + LS_STACK) {
            let _ = write_ptr(caller + LS_TOP, stack + offset);
        }
        return Err(reason);
    }
    if result.is_err() {
        if let Some(stack) = read_ptr(caller + LS_STACK) {
            if let Some(top) = stack.checked_add(offset) {
                let _ = write_ptr(caller + LS_TOP, top);
            }
        }
    }
    result
}

fn thread_owner_entry(caller: usize, actor: bool) -> i32 {
    let operation = if actor { "getactorfromthread" } else { "getscriptfromthread" };
    let result = (|| -> Result<bool, String> {
        let count = argument_count(caller)
            .ok_or_else(|| format!("{operation} expects a thread"))?;
        let thread = if count == 0 { caller } else {
            let slot = cell(caller, 0)
                .ok_or_else(|| format!("{operation} expects a thread"))?;
            if read_u32(slot + 12) != Some(TAG_THREAD) {
                return Err(format!("{operation} expects a thread"));
            }
            read_ptr(slot).ok_or_else(|| format!("{operation} expects a thread"))?
        };
        thread_owner(caller, thread, actor)
    })();
    match result {
        Ok(true) => 1,
        Ok(false) => push_primitive(caller, 0, TAG_NIL).map_or(0, |_| 1),
        Err(reason) => push_error(caller, &reason),
    }
}

unsafe extern "sysv64" fn actor_from_thread_raw(caller: usize) -> i32 {
    let _fs = FsRestore::new();
    thread_owner_entry(caller, true)
}

fn get_current_actor(lua_state: usize) -> Result<usize, usize> {
    let thread = match support::global_table(lua_state, "coroutine")
        .and_then(|table| support::table_field_function(table, "running")) {
        Some(running) => {
            let count = support::call_lua(lua_state, running, &[])?;
            if count >= 1 { support::result_cell(lua_state, 0) } else { None }
        }
        None => None,
    };
    let Some(getactor) = support::global_function(lua_state, "getactorfromthread") else {
        return Ok(support::push_nil(lua_state) as usize);
    };
    let Some(pcall) = support::global_function(lua_state, "pcall") else {
        return Ok(support::push_nil(lua_state) as usize);
    };
    let thread = thread.unwrap_or_else(support::nil_cell);
    let count = support::call_lua(lua_state, pcall, &[support::function_cell(getactor), thread])?;
    let ok = count >= 1 && support::result_boolean(lua_state, 0);
    let actor = if count >= 2 { support::result_cell(lua_state, 1) } else { None };
    match current_actor_result(ok, actor) {
        Some(actor) => if support::push_cell(lua_state, &actor) { Ok(1) } else { Ok(0) },
        None => Ok(support::push_nil(lua_state) as usize),
    }
}

fn current_actor_result(ok: bool, actor: Option<[u8; TVALUE_STRIDE]>)
    -> Option<[u8; TVALUE_STRIDE]> {
    if ok { actor } else { None }
}

unsafe extern "sysv64" fn getcurrentactor_native(lua_state: usize) -> i32 {
    support::finish(get_current_actor(lua_state))
}

unsafe extern "sysv64" fn script_from_thread_raw(caller: usize) -> i32 {
    let _fs = FsRestore::new();
    thread_owner_entry(caller, false)
}

fn invoke(caller: usize) -> Result<(), String> {
    let image = IMAGE_BASE.load(Ordering::Acquire);
    let root = ROOT_STATE.load(Ordering::Acquire);
    let global = ROOT_GLOBAL.load(Ordering::Acquire);
    if image == 0 || root == 0 || global == 0 || !verified_code(image)
        || read_ptr(root + LS_GLOBAL) != Some(global)
        || read_ptr(caller + LS_GLOBAL) != Some(global) {
        return Err("runonactor belongs to a retired guest VM".into());
    }
    let mut game = Guest::new();
    if !game.attach_at(image) || game.data_model() != DATA_MODEL.load(Ordering::Acquire) {
        return Err("runonactor belongs to a retired guest VM".into());
    }
    let count = argument_count(caller)
        .filter(|&n| (2..=MAX_ARGUMENTS + 2).contains(&n))
        .ok_or("runonactor expects an Actor, source, and up to 64 arguments")?;
    let actor = instance_pair(&game, caller, 0)
        .ok_or("runonactor expects an Actor")?;
    let mut class_name = String::new();
    if !game.class_name(actor[0], &mut class_name) || class_name != "Actor" {
        return Err("runonactor expects an Actor".into());
    }
    let source = crate::native::fs::bytes_arg(caller, 2)
        .filter(|b| b.len() <= MAX_WRAPPED_SOURCE)
        .ok_or("runonactor source must be a string up to 256 KiB")?;
    let source = std::str::from_utf8(&source)
        .map_err(|_| "runonactor source is not valid UTF-8")?;
    let prefix = crate::runtime_wrapper_source("actor.SOURCE_PREFIX");
    let suffix = crate::runtime_wrapper_source("actor.SOURCE_SUFFIX");
    let wrapped = format!("{prefix}\n{source}\n{suffix}");
    let bytecode = crate::scripts::luau::compile_user(&wrapped)?;
    let actor_state = select_actor_state(&game, image, &actor, global)?;
    let actor_global = read_ptr(actor_state + LS_GLOBAL)
        .ok_or("Actor Lua VM is unavailable")?;
    let actor_environment = prepare_environment(actor_state, actor_global, image)?;
    let (child, _rooted) = make_child(actor_state, &actor, image, actor_environment)?;
    let snapshot = SNAPSHOT.lock().unwrap_or_else(|p| p.into_inner())
        .as_ref().copied().filter(|s| s.lua_state == root && s.image_base == image)
        .ok_or("runonactor belongs to a retired guest VM")?;
    guest::exec::execute_user_on_state(&snapshot, child, &bytecode,
        "runonactor", actor_environment, count - 2,
        |state| write_arguments(&game, caller, state, count, image))
}

unsafe extern "sysv64" fn run_raw(caller: usize) -> i32 {
    let _fs = FsRestore::new();
    match invoke(caller) {
        Ok(()) => push_primitive(caller, 1, TAG_BOOLEAN).map_or(0, |_| 1),
        Err(reason) => push_error(caller, &reason),
    }
}

pub fn register() -> Result<(), String> {
    let snapshot = guest::exec::ready_snapshot()?;
    if !verified_code(snapshot.image_base) || snapshot.load == 0
        || snapshot.direct_pcall == 0 || snapshot.synchronous_call == 0 {
        return Err("Actor VM bridges do not match build 25104".into());
    }
    let mut game = Guest::new();
    if !game.attach_at(snapshot.image_base) {
        return Err("Actor game session is unavailable".into());
    }
    let global = read_ptr(snapshot.lua_state + LS_GLOBAL)
        .filter(|&p| plausible_ptr(p))
        .ok_or("Actor main global state is unavailable")?;
    let same_prior_session = IMAGE_BASE.load(Ordering::Acquire) == snapshot.image_base
        && DATA_MODEL.load(Ordering::Acquire) == game.data_model()
        && ROOT_STATE.load(Ordering::Acquire) == snapshot.lua_state
        && ROOT_GLOBAL.load(Ordering::Acquire) == global;
    if !same_prior_session {
        ACTOR_ENVIRONMENTS.lock().unwrap_or_else(|p| p.into_inner()).clear();
    }
    IMAGE_BASE.store(snapshot.image_base, Ordering::Release);
    DATA_MODEL.store(game.data_model(), Ordering::Release);
    ROOT_STATE.store(snapshot.lua_state, Ordering::Release);
    ROOT_GLOBAL.store(global, Ordering::Release);
    let callback = crate::native::origin::prepare_callback_image()?;
    if !callback_belongs_to_image(run_raw as *const () as usize, callback) {
        return Err("Actor callback image is unavailable".into());
    }
    CALLBACK_IMAGE.store(callback, Ordering::Release);
    *SNAPSHOT.lock().unwrap_or_else(|p| p.into_inner()) = Some(snapshot);
    register_callback(snapshot.lua_state, snapshot.image_base, c"runonactor", run_raw)?;
    register_callback(snapshot.lua_state, snapshot.image_base, c"run_on_actor", run_raw)?;
    register_callback(snapshot.lua_state, snapshot.image_base,
        c"getactorfromthread", actor_from_thread_raw)?;
    register_callback(snapshot.lua_state, snapshot.image_base,
        c"__synx_getscriptfromthread_raw", script_from_thread_raw)?;
    support::install(snapshot.image_base, snapshot.lua_state)?;
    let mut callbacks = support::Callbacks::new()
        .ok_or("actor callback thunk is unavailable")?;
    callbacks.publish(snapshot.lua_state, "__synx_getcurrentactor_raw", getcurrentactor_native)
        .ok_or("getcurrentactor could not be installed")?;
    Ok(())
}

                                                                            
                                                                              
                                                                      
pub fn retire_active_session() -> Result<(), String> {
    let image = IMAGE_BASE.load(Ordering::Acquire);
    let data_model = DATA_MODEL.load(Ordering::Acquire);
    let root = ROOT_STATE.load(Ordering::Acquire);
    let root_global = ROOT_GLOBAL.load(Ordering::Acquire);
    let mut game = Guest::new();
    let same_session = image != 0 && data_model != 0 && root != 0
        && root_global != 0 && game.attach_at(image)
        && game.data_model() == data_model
        && read_ptr(root + LS_GLOBAL) == Some(root_global);
    let entries = {
        let mut environments = ACTOR_ENVIRONMENTS.lock()
            .unwrap_or_else(|p| p.into_inner());
        std::mem::take(&mut *environments)
    };
    let mut failures = Vec::new();
    let mut retained = Vec::new();
    if same_session {
        for entry in entries {
            if read_ptr(entry.state + LS_GLOBAL) != Some(entry.global) {
                continue;
            }
            if let Err(reason) = restore_game_global(entry.state, entry.global,
                entry.game, entry.executor) {
                failures.push(reason);
                retained.push(entry);
            }
        }
    }
    if !failures.is_empty() {
        ACTOR_ENVIRONMENTS.lock().unwrap_or_else(|p| p.into_inner())
            .extend(retained);
        return Err(failures.join("; "));
    }
    IMAGE_BASE.store(0, Ordering::Release);
    DATA_MODEL.store(0, Ordering::Release);
    ROOT_STATE.store(0, Ordering::Release);
    ROOT_GLOBAL.store(0, Ordering::Release);
    CALLBACK_IMAGE.store(0, Ordering::Release);
    *SNAPSHOT.lock().unwrap_or_else(|p| p.into_inner()) = None;
    Ok(())
}

pub fn has_prepared_environments() -> bool {
    !ACTOR_ENVIRONMENTS.lock().unwrap_or_else(|p| p.into_inner()).is_empty()
}

#[cfg(test)]
mod tests {
    use super::current_actor_result;
    use crate::native::support;

    #[test]
    fn a_failed_pcall_never_returns_an_actor() {
        let actor = support::function_cell(7);
        assert_eq!(current_actor_result(true, Some(actor)), Some(actor));
        assert_eq!(current_actor_result(false, Some(actor)), None);
        assert_eq!(current_actor_result(true, None), None);
    }
}

            
           
                 
           
                                                        
                                          
                                        
                                                      
                                                    
                                                    
                                                 
                                                          
                                                                                                 
                                                                                                      
                                                         
                                     
                                                         
                                    
                                                                    
     

           
                                            
                                        
                                                     
                                                    
                                                    
                                                                            
                                               
                                                                         
                                                           
                                                                
                                                                   
     

           
                                                               
                                                                                 
                                                                                 
                                                             
                                                      
                                                                      
                                                                         
                                      
                                                                  
                                  
     

           
                                                                       
                                        
                                   
                                       
                                     
                                                    
                                              
                                                      
                                                  
                            
                                    
                                  
                                      
                                                                                   
                                         
                                                          
                                                                                    
                                                                     
                                         
                                                          
                                                                                        
                                                                        
                                                                
     

           
                                                            
                                        
                                          
                                     
                                   
                                       
                                                    
                                                  
                                                      
                                                                                   
                                         
                                                          
                                                                                            
                                                       
                                                                                  
                                                                                 
                           
                                                   
                                         
                                                                      
                                                    
                                                               
                                                                            
                                        
                       
                                                       
                                                      
                                                            
                                                              
                                                                                            
                              
     

           
                                                                          
                                        
                                                 
                                                    
                                                    
                                                                              
                                 
                                                                         
                                                                 
                                                           
                                                            
                                                             
                                                                  
         
     
 
