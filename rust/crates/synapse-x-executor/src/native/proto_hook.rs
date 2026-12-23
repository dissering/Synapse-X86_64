                                                    
   
                                                                            
                                                                           
                                                                              
                                                                       

use std::{arch::asm, collections::HashMap, ffi::c_char, sync::{atomic::{AtomicU64, AtomicUsize, Ordering}, Mutex}};

use guest::{layout::{CLOSURE_PROTO, LS_BASE, LS_GLOBAL, LS_TOP,
    TAG_BOOLEAN, TAG_FUNCTION, TAG_NIL, TAG_NUMBER, TAG_TABLE, TVALUE_STRIDE},
    memory::{plausible_ptr, read_ptr, read_u8, read_u32, write_ptr, write_raw}};

const PUSH_CCLOSURE_RVA: usize = 0x236_554f;
const SET_FIELD_RVA: usize = 0x236_4694;
const CREATE_TABLE_RVA: usize = 0x236_5184;
const SET_TABLE_RVA: usize = 0x236_4756;
const LUA_GLOBALSINDEX: i32 = -10002;
const LUA_REGISTRYINDEX: i32 = -10000;
static ROOTS_TABLE: AtomicUsize = AtomicUsize::new(0);
static ROOT_INDEX: AtomicU64 = AtomicU64::new(0);
const PROTO_CHILDREN: usize = 0x90;
const PROTO_CODEENTRY: usize = 0x80;
const PROTO_CODE: usize = 0x68;
const PROTO_SIZECODE: usize = 0xb4;
const PROTO_SIZEP: usize = 0x9c;
const PROTO_CONSTANTS: usize = 0x60;
const PROTO_SIZEK: usize = 0xa8;
const PROTO_NUPS: usize = 6;
const CLOSURE_IS_C: usize = 3;
const CLOSURE_NUPS: usize = 5;
const TAG_PROTO: u8 = 14;
const MAX_CODE_WORDS: u32 = 1_000_000;
const MAX_CONSTANTS: u32 = 16_384;
const MAX_CHILDREN: u32 = 4_096;
const MAX_INSPECTIONS: usize = 4_096;
const MAX_HOOKS: usize = 4_096;
const EXACT_DOUBLE_LIMIT: usize = 1usize << 53;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct HookTarget { original: usize, parent: usize, slot: usize }

#[derive(Clone, Copy)]
struct Inspection {
    closure: usize,
    source_closure: usize,
    guard_proto: usize,
    guard_code: usize,
    original: usize,
    original_code: usize,
    parent: usize,
    parent_code: usize,
    parent_closure: usize,
    slot: usize,
}

struct Hook {
    target: HookTarget,
    replacement: usize,
    shared_slots: Vec<usize>,
}

#[derive(Default)]
struct State {
    image: usize,
    global: usize,
    generation: u64,
    inspections: HashMap<usize, Inspection>,
    hooks: HashMap<usize, Hook>,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

struct FsRestore(usize);
impl FsRestore {
    fn new() -> Self {
        let mut base;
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

fn valid_proto(proto: usize) -> bool {
    if !plausible_ptr(proto) || read_u8(proto + 1) != Some(TAG_PROTO) { return false; }
    let Some(code) = read_ptr(proto + PROTO_CODE).filter(|&p| plausible_ptr(p)) else { return false; };
    let Some(count) = read_u32(proto + PROTO_SIZECODE) else { return false; };
    count > 0 && count <= MAX_CODE_WORDS && read_u32(code).is_some()
}

fn slot(lua_state: usize, index: usize) -> Option<usize> {
    let base = read_ptr(lua_state + LS_BASE).filter(|&p| plausible_ptr(p))?;
    let top = read_ptr(lua_state + LS_TOP)?;
    if top < base || (top - base) % TVALUE_STRIDE != 0 { return None; }
    let cell = base.checked_add(index.checked_mul(TVALUE_STRIDE)?)?;
    (cell.checked_add(TVALUE_STRIDE)? <= top).then_some(cell)
}

fn lua_closure(lua_state: usize, index: usize) -> Option<usize> {
    let cell = slot(lua_state, index)?;
    if read_u32(cell + 12)? != TAG_FUNCTION { return None; }
    let closure = read_ptr(cell).filter(|&p| plausible_ptr(p))?;
    (read_u8(closure + 1) == Some(TAG_FUNCTION as u8)
        && read_u8(closure + CLOSURE_IS_C) == Some(0)).then_some(closure)
}

fn closure_proto(closure: usize) -> Option<usize> {
    if !plausible_ptr(closure) || read_u8(closure + 1)? != TAG_FUNCTION as u8
        || read_u8(closure + CLOSURE_IS_C)? != 0 { return None; }
    read_ptr(closure + CLOSURE_PROTO).filter(|&p| valid_proto(p))
}

fn checked_parent_slot(parent: usize, slot: usize) -> bool {
    if !valid_proto(parent) { return false; }
    let Some(children) = read_ptr(parent + PROTO_CHILDREN).filter(|&p| plausible_ptr(p)) else { return false; };
    let Some(count) = read_u32(parent + PROTO_SIZEP).filter(|&n| n > 0 && n <= MAX_CHILDREN) else { return false; };
    let Some(bytes) = (count as usize).checked_mul(8) else { return false; };
    let Some(end) = children.checked_add(bytes) else { return false; };
    slot >= children && slot < end && (slot - children) % 8 == 0
}

fn record_valid(record: Inspection) -> bool {
    closure_proto(record.source_closure) == Some(record.original)
        && (if record.guard_proto == 0 {
            record.closure == record.source_closure
        } else {
            record.closure != record.source_closure
                && closure_proto(record.closure) == Some(record.guard_proto)
                && read_ptr(record.guard_proto + PROTO_CODE) == Some(record.guard_code)
        })
        && closure_proto(record.parent_closure) == Some(record.parent)
        && valid_proto(record.original)
        && valid_proto(record.parent)
        && read_ptr(record.original + PROTO_CODE) == Some(record.original_code)
        && read_ptr(record.parent + PROTO_CODE) == Some(record.parent_code)
        && checked_parent_slot(record.parent, record.slot)
}

fn target_for(state: &State, inspection: usize) -> Option<HookTarget> {
    let record = *state.inspections.get(&inspection)?;
    if record.guard_proto == 0 || !record_valid(record) { return None; }
    let target = HookTarget { original: record.original, parent: record.parent, slot: record.slot };
    let expected = state.hooks.get(&target.original)
        .filter(|hook| hook.target == target)
        .map_or(target.original, |hook| hook.replacement);
    (read_ptr(target.slot) == Some(expected)).then_some(target)
}

                                                                          
                                                                              
                
pub(crate) fn record_inspection(lua_state: usize, closure: usize, parent_closure: usize,
                                original: usize, parent: usize, slot: usize) -> bool {
    let Some(original_code) = read_ptr(original + PROTO_CODE) else { return false; };
    let Some(parent_code) = read_ptr(parent + PROTO_CODE) else { return false; };
    let record = Inspection { closure, source_closure: closure,
        guard_proto: 0, guard_code: 0, original, original_code, parent,
        parent_code, parent_closure, slot };
    if !record_valid(record) || read_ptr(slot) != Some(original) { return false; }
    let mut guard = STATE.lock().unwrap_or_else(|error| error.into_inner());
    let Some(state) = guard.as_mut() else { return false; };
    if !current(state, lua_state) { return false; }
    if state.inspections.len() >= MAX_INSPECTIONS && !state.inspections.contains_key(&closure) {
        state.inspections.retain(|_, entry| record_valid(*entry));
    }
    if state.inspections.len() >= MAX_INSPECTIONS && !state.inspections.contains_key(&closure) {
        return false;
    }
    state.inspections.insert(closure, record);
    true
}

                                                                           
                                                                             
                                                                         
fn root_guard(image: usize, lua_state: usize, guard: usize) -> bool {
    let table = ROOTS_TABLE.load(Ordering::Acquire);
    if image == 0 || !plausible_ptr(table) || !plausible_ptr(guard) { return false; }
    let index = ROOT_INDEX.fetch_add(1, Ordering::AcqRel).wrapping_add(1) & 0x001f_ffff_ffff_ffff;
    let mut key = [0u8; TVALUE_STRIDE];
    key[..8].copy_from_slice(&(index as f64).to_bits().to_le_bytes());
    key[12..16].copy_from_slice(&TAG_NUMBER.to_le_bytes());
    let mut value = [0u8; TVALUE_STRIDE];
    value[..8].copy_from_slice(&guard.to_le_bytes());
    value[12..16].copy_from_slice(&TAG_FUNCTION.to_le_bytes());
    let mut table_cell = [0u8; TVALUE_STRIDE];
    table_cell[..8].copy_from_slice(&table.to_le_bytes());
    table_cell[12..16].copy_from_slice(&TAG_TABLE.to_le_bytes());
    let set: unsafe extern "sysv64" fn(usize, *const u8, *const u8, *const u8) =
        unsafe { std::mem::transmute(image + SET_TABLE_RVA) };
    guest::exec::with_guest_fs(|| unsafe {
        set(lua_state, table_cell.as_ptr(), key.as_ptr(), value.as_ptr());
    });
    true
}

fn adopt_guard(state: &mut State, lua_state: usize, guard: usize, raw: usize) -> Result<(), &'static str> {
    if guard == raw { return Err("guard-equals-raw"); }
    if !plausible_ptr(guard) { return Err("guard-pointer"); }
    let Some(mut record) = state.inspections.get(&raw).copied() else { return Err("missing-record"); };
    if record.guard_proto != 0 { return Err("already-adopted"); }
    if !record_valid(record) { return Err("record-invalid"); }
    let Some(proto) = closure_proto(guard) else { return Err("guard-proto"); };
    let Some(code) = read_ptr(proto + PROTO_CODE) else { return Err("guard-code"); };
    record.closure = guard;
    record.guard_proto = proto;
    record.guard_code = code;
    if !record_valid(record) { return Err("updated-record-invalid"); }
    // A fresh guard can inherit the address of an old collected guard closure.
    if state.inspections.contains_key(&guard) {
        state.inspections.remove(&guard);
    }
    if !root_guard(state.image, lua_state, guard) { return Err("guard-root"); }
    state.inspections.remove(&raw);
    state.inspections.insert(guard, record);
    Ok(())
}

fn shared_closure_slots(target: HookTarget) -> Option<Vec<usize>> {
    let array = read_ptr(target.parent + PROTO_CONSTANTS)?;
    let count = read_u32(target.parent + PROTO_SIZEK)?;
    if count > MAX_CONSTANTS || (count > 0 && !plausible_ptr(array)) { return None; }
    let _end = array.checked_add((count as usize).checked_mul(TVALUE_STRIDE)?)?;
    let mut slots = Vec::new();
    for index in 0..count as usize {
        let cell = array.checked_add(index * TVALUE_STRIDE)?;
        if read_u32(cell + 12) != Some(TAG_FUNCTION) { continue; }
        let Some(closure) = read_ptr(cell).filter(|&p| plausible_ptr(p)) else { continue; };
        if read_u8(closure + 1) != Some(TAG_FUNCTION as u8)
            || read_u8(closure + CLOSURE_IS_C) != Some(0)
            || read_ptr(closure + CLOSURE_PROTO) != Some(target.original) { continue; }
        if read_u8(closure + CLOSURE_NUPS) != read_u8(target.original + PROTO_NUPS) {
            return None;
        }
        slots.push(closure + CLOSURE_PROTO);
    }
    slots.sort_unstable();
    slots.dedup();
    Some(slots)
}

fn slots_equal(hook: &Hook, expected: usize) -> bool {
    read_ptr(hook.target.slot) == Some(expected)
        && hook.shared_slots.iter().all(|&slot| read_ptr(slot) == Some(expected))
}

fn write_slots(hook: &Hook, expected: usize, replacement: usize) -> bool {
    if !slots_equal(hook, expected) { return false; }
    let mut written = 0usize;
    for &slot in &hook.shared_slots {
        if !write_ptr(slot, replacement) {
            for &previous in &hook.shared_slots[..written] { let _ = write_ptr(previous, expected); }
            return false;
        }
        written += 1;
    }
    if !write_ptr(hook.target.slot, replacement) {
        for &previous in &hook.shared_slots[..written] { let _ = write_ptr(previous, expected); }
        return false;
    }
    true
}

fn replacement_valid(original: usize, replacement: usize) -> bool {
    original != replacement && valid_proto(original) && valid_proto(replacement)
        && read_ptr(replacement + PROTO_CODEENTRY) == read_ptr(replacement + PROTO_CODE)
        && read_u8(original + PROTO_NUPS) == read_u8(replacement + PROTO_NUPS)
}

fn hook(state: &mut State, target: HookTarget, replacement: usize) -> bool {
    if !replacement_valid(target.original, replacement) || !checked_parent_slot(target.parent, target.slot) {
        return false;
    }
    if let Some(record) = state.hooks.get_mut(&target.original) {
        if record.target != target || !write_slots(record, record.replacement, replacement) { return false; }
        record.replacement = replacement;
        return true;
    }
    if state.hooks.len() >= MAX_HOOKS { return false; }
    let Some(shared_slots) = shared_closure_slots(target) else { return false; };
    let record = Hook { target, replacement, shared_slots };
    if !write_slots(&record, target.original, replacement) { return false; }
    state.hooks.insert(target.original, record);
    true
}

fn hooked(state: &State, target: HookTarget) -> bool {
    state.hooks.get(&target.original).is_some_and(|record|
        record.target == target && slots_equal(record, record.replacement))
}

fn restore(state: &mut State, target: HookTarget) -> bool {
    let Some(record) = state.hooks.get(&target.original) else { return false; };
    if record.target != target || !write_slots(record, record.replacement, target.original) {
        return false;
    }
    state.hooks.remove(&target.original);
    true
}

                                                                          
                                                                      
pub fn restore_active_session() -> Result<(), String> {
    let mut guard = STATE.lock().unwrap_or_else(|error| error.into_inner());
    let Some(state) = guard.as_mut() else { return Ok(()); };
    if state.generation != guest::exec::session_generation() {
        state.hooks.clear();
        state.inspections.clear();
        return Ok(());
    }
    if restore_all(state) {
        state.inspections.clear();
        Ok(())
    }
    else { Err("proto hook slot changed during session cleanup".into()) }
}

fn restore_all(state: &mut State) -> bool {
    let keys: Vec<usize> = state.hooks.keys().copied().collect();
    let mut failed = false;
    for key in keys {
        let target = state.hooks.get(&key).map(|hook| hook.target).unwrap();
        if !restore(state, target) { failed = true; }
    }
    !failed
}

fn push_cell(lua_state: usize, value: u64, tag: u32) -> i32 {
    let Some(top) = read_ptr(lua_state + LS_TOP).filter(|&p| plausible_ptr(p)) else { return 0; };
    let mut cell = [0u8; TVALUE_STRIDE];
    cell[..8].copy_from_slice(&value.to_le_bytes());
    cell[12..16].copy_from_slice(&tag.to_le_bytes());
    if write_raw(top, &cell) && write_ptr(lua_state + LS_TOP, top + TVALUE_STRIDE) { 1 } else { 0 }
}

fn fail(lua_state: usize, reason: &str) -> i32 {
    if push_cell(lua_state, 0, TAG_NIL) == 0 { return 0; }
    if crate::native::fs::push_bytes(lua_state, reason.as_bytes()) == 1 { 2 } else { 1 }
}

fn current(state: &State, lua_state: usize) -> bool {
    state.generation != 0 && state.image != 0 && state.global != 0
        && read_ptr(lua_state + LS_GLOBAL) == Some(state.global)
}

unsafe extern "sysv64" fn identity_raw(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let target = {
        let guard = STATE.lock().unwrap_or_else(|error| error.into_inner());
        guard.as_ref().filter(|state| current(state, lua_state))
            .and_then(|state| lua_closure(lua_state, 0)
                .and_then(|closure| target_for(state, closure)))
    };
    match target {
        Some(target) if target.original < EXACT_DOUBLE_LIMIT =>
            push_cell(lua_state, (target.original as f64).to_bits(), TAG_NUMBER),
        _ => fail(lua_state, "prototype identity is unavailable"),
    }
}

const SLOT_OP_HOOK: f64 = 1.0;
const SLOT_OP_STATE: f64 = 2.0;
const SLOT_OP_RESTORE: f64 = 3.0;

fn number_cell_value(cell: usize) -> Option<f64> {
    if read_u32(cell + 12)? != TAG_NUMBER { return None; }
    Some(f64::from_bits(guest::memory::read_ptr(cell)? as u64))
}

/// Thin slot primitive: `(parent_fn, index, replacement_or_nil, op)`.
/// Operates on the parent prototype's child slot, so no guest address ever
/// becomes a Lua identity.
unsafe extern "sysv64" fn slot_raw(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let Some(parent) = lua_closure(lua_state, 0) else {
        return fail(lua_state, "proto slot expects a Lua closure");
    };
    let Some(parent_proto) = closure_proto(parent) else {
        return fail(lua_state, "proto slot expects a Lua closure");
    };
    let Some(index_cell) = slot(lua_state, 1) else {
        return fail(lua_state, "proto slot index is missing");
    };
    let Some(index) = number_cell_value(index_cell) else {
        return fail(lua_state, "proto slot index must be a number");
    };
    if !index.is_finite() || index < 1.0 || index.fract() != 0.0 || index > MAX_CHILDREN as f64 {
        return fail(lua_state, "proto slot index is out of range");
    }
    let Some(children) = read_ptr(parent_proto + PROTO_CHILDREN).filter(|&p| plausible_ptr(p)) else {
        return fail(lua_state, "proto slot table is unavailable");
    };
    let target_slot = children + (index as usize - 1) * 8;
    if !checked_parent_slot(parent_proto, target_slot) {
        return fail(lua_state, "proto slot index is out of range");
    }
    let Some(op) = slot(lua_state, 3).and_then(number_cell_value) else {
        return fail(lua_state, "proto slot operation is missing");
    };
    let mut guard = STATE.lock().unwrap_or_else(|error| error.into_inner());
    let Some(state) = guard.as_mut().filter(|state| current(state, lua_state)) else {
        return fail(lua_state, "proto hook session is unavailable");
    };
    // A hooked slot holds the replacement, so identify an active record by
    // (parent, index) instead of trusting the current slot value.
    let existing = state.hooks.values()
        .find(|record| record.target.slot == target_slot && record.target.parent == parent_proto)
        .map(|record| record.target);
    let original = match existing {
        Some(target) => target.original,
        None => match read_ptr(target_slot).filter(|&p| plausible_ptr(p)) {
            Some(original) => original,
            None => return fail(lua_state, "proto slot is empty"),
        },
    };
    let target = HookTarget { original, parent: parent_proto, slot: target_slot };
    let result = if op == SLOT_OP_HOOK {
        let Some(replacement) = lua_closure(lua_state, 2).and_then(closure_proto) else {
            return fail(lua_state, "hookproto expects a Lua closure replacement");
        };
        Some(hook(state, target, replacement))
    } else if op == SLOT_OP_STATE {
        Some(hooked(state, target))
    } else if op == SLOT_OP_RESTORE {
        Some(restore(state, target))
    } else {
        return fail(lua_state, "proto slot operation is invalid");
    };
    match result {
        Some(true) => push_cell(lua_state, 1, TAG_BOOLEAN),
        Some(false) if op == SLOT_OP_HOOK =>
            fail(lua_state, "hookproto could not replace the parent child"),
        Some(false) if op == SLOT_OP_RESTORE =>
            fail(lua_state, "restoreproto could not restore the child"),
        Some(false) => push_cell(lua_state, 0, TAG_BOOLEAN),
        None => 0,
    }
}

unsafe extern "sysv64" fn adopt_guard_raw(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let adopted = {
        let mut guard = STATE.lock().unwrap_or_else(|error| error.into_inner());
        if let Some(state) = guard.as_mut().filter(|state| current(state, lua_state)) {
            match (lua_closure(lua_state, 0), lua_closure(lua_state, 1)) {
                (Some(protected), Some(raw)) => match adopt_guard(state, lua_state, protected, raw) {
                    Ok(()) => true,
                    Err(reason) => {
                        crate::logging::trace::warn(&format!(
                            "adopt_guard failed reason={reason} protected={protected:#x} raw={raw:#x}"));
                        false
                    }
                },
                _ => false,
            }
        } else { false }
    };
    push_cell(lua_state, u64::from(adopted), TAG_BOOLEAN)
}

unsafe extern "sysv64" fn hook_raw(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    if slot(lua_state, 2).is_some() || slot(lua_state, 1).is_none() {
        return fail(lua_state, "hookproto expects a prototype and Lua closure");
    }
    let outcome = {
        let mut guard = STATE.lock().unwrap_or_else(|error| error.into_inner());
        if let Some(state) = guard.as_mut().filter(|state| current(state, lua_state)) {
            let target = lua_closure(lua_state, 0).and_then(|closure| target_for(state, closure));
            let replacement = lua_closure(lua_state, 1).and_then(closure_proto);
            match (target, replacement) {
                (Some(target), Some(replacement)) => Some(hook(state, target, replacement)),
                _ => None,
            }
        } else {
            None
        }
    };
    match outcome {
        Some(true) => 1,
        Some(false) => fail(lua_state, "hookproto could not replace the parent child"),
        None => fail(lua_state, "hookproto expects a prototype and Lua closure"),
    }
}

unsafe extern "sysv64" fn hooked_raw(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let result = {
        let guard = STATE.lock().unwrap_or_else(|error| error.into_inner());
        guard.as_ref().filter(|state| current(state, lua_state))
            .and_then(|state| lua_closure(lua_state, 0)
                .and_then(|closure| target_for(state, closure))
                .map(|target| hooked(state, target)))
            .unwrap_or(false)
    };
    push_cell(lua_state, u64::from(result), TAG_BOOLEAN)
}

unsafe extern "sysv64" fn restore_raw(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let restored = {
        let mut guard = STATE.lock().unwrap_or_else(|error| error.into_inner());
        guard.as_mut().filter(|state| current(state, lua_state))
            .and_then(|state| lua_closure(lua_state, 0)
                .and_then(|closure| target_for(state, closure))
                .map(|target| restore(state, target)))
            .unwrap_or(false)
    };
    if restored { 1 }
    else { fail(lua_state, "restoreproto could not restore the child") }
}

pub fn register() -> Result<(), String> {
    let snapshot = guest::exec::ready_snapshot()?;
    let global = read_ptr(snapshot.lua_state + LS_GLOBAL)
        .filter(|&p| plausible_ptr(p))
        .ok_or("proto hook global state is unavailable")?;
    let generation = guest::exec::session_generation();
    if generation == 0 { return Err("proto hook session is unavailable".into()); }
    {
        let mut guard = STATE.lock().unwrap_or_else(|error| error.into_inner());
        if let Some(previous) = guard.as_mut() {
            if previous.image == snapshot.image_base && previous.global == global
                && previous.generation == generation && !restore_all(previous) {
                return Err("proto hook slot changed during session cleanup".into());
            }
                                                                              
                                                               
        }
        *guard = Some(State { image: snapshot.image_base, global, generation,
            ..State::default() });
    }
    let top_before = read_ptr(snapshot.lua_state + LS_TOP)
        .filter(|&p| plausible_ptr(p))
        .ok_or("proto guard root table stack is unavailable")?;
    let create: unsafe extern "sysv64" fn(usize, i32, i32) =
        unsafe { std::mem::transmute(snapshot.image_base + CREATE_TABLE_RVA) };
    let set_field: unsafe extern "sysv64" fn(usize, i32, *const c_char) =
        unsafe { std::mem::transmute(snapshot.image_base + SET_FIELD_RVA) };
    let roots = guest::exec::with_guest_fs(|| unsafe {
        create(snapshot.lua_state, 0, 0);
        let top = read_ptr(snapshot.lua_state + LS_TOP)?;
        let slot = top.checked_sub(TVALUE_STRIDE)?;
        if read_u32(slot + 12) != Some(TAG_TABLE) { return None; }
        let table = read_ptr(slot).filter(|&p| plausible_ptr(p))?;
        set_field(snapshot.lua_state, LUA_REGISTRYINDEX, c"__synx_proto_guard_roots".as_ptr());
        Some(table)
    }).ok_or("could not create proto guard root table")?;
    let _ = write_ptr(snapshot.lua_state + LS_TOP, top_before);
    ROOTS_TABLE.store(roots, Ordering::Release);
    ROOT_INDEX.store(0, Ordering::Release);
    guest::exec::with_guest_fs(|| unsafe {
        let push: unsafe extern "sysv64" fn(usize, unsafe extern "sysv64" fn(usize) -> i32,
            *const c_char, i32, usize) =
            std::mem::transmute(snapshot.image_base + PUSH_CCLOSURE_RVA);
        let set: unsafe extern "sysv64" fn(usize, i32, *const c_char) =
            std::mem::transmute(snapshot.image_base + SET_FIELD_RVA);
        for (name, callback) in [
            (c"__synapse_adopt_proto_guard_raw", adopt_guard_raw as unsafe extern "sysv64" fn(usize) -> i32),
            (c"__synapse_proto_identity_raw", identity_raw as unsafe extern "sysv64" fn(usize) -> i32),
            (c"__synapse_hookproto_raw", hook_raw as unsafe extern "sysv64" fn(usize) -> i32),
            (c"__synapse_isprotohooked_raw", hooked_raw as unsafe extern "sysv64" fn(usize) -> i32),
            (c"__synapse_restoreproto_raw", restore_raw as unsafe extern "sysv64" fn(usize) -> i32),
            (c"__synx_proto_slot_raw", slot_raw as unsafe extern "sysv64" fn(usize) -> i32),
        ] {
            push(snapshot.lua_state, callback, name.as_ptr(), 0, 0);
            set(snapshot.lua_state, LUA_GLOBALSINDEX, name.as_ptr());
        }
    });
    Ok(())
}

            
           
                 

                                                           
                                                                        
     
                                                             
                                                                        
     

                    
                                                             
                                                                   
                                                                 
                                                              
                                                                 
                                        
     
                  
                          
                                    
                                                                             
                                                                                   
                                                                                 
                                                                           
                                                                               
                                                   
              
                                                          
                                                              
                                                                    
                                  
                                                                             
                                                                                 
                                                                                       
               
                                     
                                                            
                                                                 
                                                                 
             
                                           
                                                                                             
                                                             
                                                                                               
                                                             
                                                                         
                                                                                         
                                                
                                                                  
             
                                                                                 
                                                                  
                                
                   
         
                                        
                                                                   
                                                      
                                                       
         
                                        
                                                                    
                                                                  
                                              
                                                          
                                                                    
                                                      
                                                                
                                                                      
                                                       
         
     

           
                                                               
                                         
                                         
                                                                                    
                                      
                                      
                                                         
                                                                                
                                                             
                                                     
                                             
                                   
                                                                            
                                                         
                                                      
                                              
                                                                                  
                                                                                          
                                                                                                
                                      
                                                                               
     

           
                                                                     
                                         
                                      
                                                                
                                         
                                            
                                                        
                                            
                                                       
                                                       
                                        
                                                     
                                                                                                  
                                         
                                         
                                                         
                                                                                                      
                                                       
                                                       
                                              
                                                       
     
 
