                                                                          
                                                                             
                             
use std::{arch::{asm, global_asm}, collections::{HashMap, HashSet}, ffi::c_char,
    sync::atomic::{AtomicU64, AtomicUsize, Ordering}};

use guest::{layout::{LS_BASE, LS_CALL_INFO, LS_GLOBAL, LS_GLOBALS, LS_NAMECALL, LS_STACK,
    LS_STACK_LAST, LS_TOP, TAG_BOOLEAN, TAG_FUNCTION, TAG_NIL, TAG_NUMBER, TAG_STRING, TAG_TABLE,
    TAG_THREAD, TSTRING_DATA, TSTRING_LEN, TVALUE_STRIDE}, memory::{plausible_ptr, read_ptr,
    read_raw, read_u8, read_u32, write_ptr, write_raw}, Guest};

use crate::native::support;

const PUSH_CCLOSURE_RVA: usize = 0x236_554f;
const SET_FIELD_RVA: usize = 0x236_4694;
const CREATE_TABLE_RVA: usize = 0x236_5184;
const SET_TABLE_RVA: usize = 0x236_4756;
const SET_METATABLE_RVA: usize = 0x236_5e24;
const LUA_GLOBALSINDEX: i32 = -10002;
const TAG_USERDATA: u32 = 8;
const TAG_MASK: u32 = 0x0f;
const MAX_CONNECTIONS: usize = 256;
const WAIT_SLOT_VTABLE_RVA: usize = 0x704_0c08;
const NODE_UNLINK_RVA: usize = 0x214_53d4;
const MAX_REGISTRY_REF: u32 = 0x100_0000;
const C_UPREFS: usize = 0x30;
const TABLE_LSIZENODE_OFFSET: usize = 4;
const TABLE_NODE_OFFSET: usize = 0x10;
const TABLE_ARRAY_COUNT_OFFSET: usize = 0x08;
const TABLE_ARRAY_POINTER_OFFSET: usize = 0x18;
const TABLE_METATABLE_OFFSET: usize = 0x28;
const TABLE_NODE_STRIDE: usize = 0x20;
const NODE_VALUE_TAG_OFFSET: usize = 0x0c;
const NODE_KEY_PTR_OFFSET: usize = 0x10;
const NODE_KEY_TAG_OFFSET: usize = 0x1c;
const MAX_NODE_SCAN: usize = 1 << 18;
const MAX_FIELD_KEY_LEN: usize = 64;
const MAX_GLOBAL_CHAIN: usize = 8;
const MAX_TEXT_BYTES: usize = 1024 * 1024;
const MAX_SIGNAL_RESULTS: usize = 65535;
const KIND_REPORT: u64 = 1;
const KIND_GUARD_API: u64 = 2;
const KIND_GUARD_WRAPPER: u64 = 3;
const KIND_EXECUTOR_CALLER: u64 = 4;
const KIND_CONNECTION: u64 = 5;
const KIND_GETCONNECTIONS: u64 = 6;
const KIND_FIRESIGNAL: u64 = 7;
const KIND_DEFERRED_SPAWN: u64 = 8;
const KIND_GETCONNECTION: u64 = 9;
const KIND_CONNECTION_ENABLED: u64 = 10;
const KIND_SET_CONNECTION_ENABLED: u64 = 11;
const KIND_LUA_CONNECTION: u64 = 12;
const KIND_GAME_CONNECTION: u64 = 13;
const KIND_CONNECTION_THREAD: u64 = 14;
const KIND_CONNECTION_FUNCTION: u64 = 15;
const KIND_WAITING_CONNECTION: u64 = 16;
const KIND_CFIRESIGNAL: u64 = 17;
const KIND_DEFERSIGNAL: u64 = 18;
const KIND_NAMECALL_GUARD: u64 = 19;
const METHOD_DISABLE: u64 = 1;
const METHOD_ENABLE: u64 = 2;
const METHOD_DISCONNECT: u64 = 3;
const METHOD_FIRE: u64 = 4;
const METHOD_DEFER: u64 = 5;
static IMAGE_BASE: AtomicUsize = AtomicUsize::new(0);
static KEEPALIVE: AtomicUsize = AtomicUsize::new(0);
static GUARDED_CALLBACKS: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL_CALLBACKS: AtomicUsize = AtomicUsize::new(0);
static CONNECTION_NODES: AtomicUsize = AtomicUsize::new(0);
static REPORT_CLOSURE: AtomicUsize = AtomicUsize::new(0);
static RAW_TASK_SPAWN: AtomicUsize = AtomicUsize::new(0);
static EXECUTOR_GLOBALS: AtomicUsize = AtomicUsize::new(0);
static NEXT_KEEPALIVE_KEY: AtomicU64 = AtomicU64::new(1);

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

#[derive(Clone, Copy)]
struct Connection {
    node: usize,
    thread_ref: u32,
    function_ref: u32,
    foreign_state: bool,
    enabled: bool,
    waiter: bool,
}

                                                                            
                                                                            
                                                                        
                                                                        
                                                                        
                                                                            
                                                                             
                                                                            
                                                                            
                                                                            
                                                                            
                                                                            
                                                                            
                                                                            
                                                                            
                                                                            
                                                                            
                                                                            
                                                                            
                                                                            
                                                                            
                                                                             
                                                                            
                                                                             
                                                                            
                                                                            
                                                                                
                                                                          
                                                                            

#[derive(Clone, Copy)]
enum ResolvedHolder { Holder(usize), Empty }

fn call_descriptor_getter(image: usize, getter: usize, owner: usize) -> usize {
    if image == 0 || getter < image || getter >= image.saturating_add(0x800_0000) {
        return 0;
    }
    guest::exec::with_guest_fs(|| elixir_win::guard::guarded(
        || unsafe {
            let call: unsafe extern "sysv64" fn(usize, i32) -> usize =
                std::mem::transmute(getter);
            call(owner, 0)
        },
        |_| 0,
    ))
}

fn holder_readable(holder: usize, lua_state: usize) -> bool {
    if !plausible_ptr(holder) { return false; }
    let Some(head) = read_ptr(holder + 8) else { return false; };
    if head == 0 { return true; }
    if !plausible_ptr(head) { return false; }
    connections(holder, lua_state).is_some()
}

fn resolve_signal_holder(lua_state: usize) -> Option<ResolvedHolder> {
    let base = read_ptr(lua_state + LS_BASE).filter(|&p| plausible_ptr(p))?;
    let top = read_ptr(lua_state + LS_TOP)?;
    if top < base + TVALUE_STRIDE || read_u32(base + 12)? != TAG_USERDATA {
        return None;
    }
    let userdata = read_ptr(base).filter(|&p| plausible_ptr(p))?;
    if read_u8(userdata + 1)? != TAG_USERDATA as u8 { return None; }
    let event = read_ptr(userdata + 0x10).filter(|&p| plausible_ptr(p))?;
    let descriptor = read_ptr(event).filter(|&p| plausible_ptr(p))?;
    let owner = read_ptr(event + 0x18).filter(|&p| plausible_ptr(p))?;
    let owner_class = read_ptr(owner + 0x18).filter(|&p| plausible_ptr(p))?;
    let descriptor_class = read_ptr(descriptor + 0x30).filter(|&p| plausible_ptr(p))?;
    if descriptor_class == 0 || owner_class == 0 || read_u32(descriptor + 0x20) != Some(1) {
        return None;
    }
    let guest = Guest::new();
    if !guest.is_instance(owner) { return None; }
    let mut class = String::new();
    if !guest.class_name(owner, &mut class) || class.is_empty() || class.len() > 128 {
        return None;
    }
    let mut name = String::new();
    if !read_ptr(descriptor + 8)
        .is_some_and(|p| guest.read_std_string(p, &mut name))
        || name.is_empty() || name.len() > 128 { return None; }
    let member = read_ptr(descriptor + 0x90)?;
    if (0x20..=0x2000).contains(&member) && member % 8 == 0 {
        let holder = read_ptr(owner + member).unwrap_or(0);
        if holder == 0 { return Some(ResolvedHolder::Empty); }
        if !holder_readable(holder, lua_state) { return None; }
        return Some(ResolvedHolder::Holder(holder));
    }
    let image = IMAGE_BASE.load(Ordering::Relaxed);
    let raw = call_descriptor_getter(image, member, owner);
    if raw == 0 { return Some(ResolvedHolder::Empty); }
    if holder_readable(raw, lua_state) { return Some(ResolvedHolder::Holder(raw)); }
    if let Some(second) = read_ptr(raw + 8) {
        if holder_readable(second, lua_state) {
            return Some(ResolvedHolder::Holder(second));
        }
    }
    if let Some(first) = read_ptr(raw) {
        if holder_readable(first, lua_state) {
            return Some(ResolvedHolder::Holder(first));
        }
    }
    None
}


                                                                            
unsafe extern "sysv64" fn signal_layout_raw(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let result = (|| {
        let base = read_ptr(lua_state + LS_BASE).filter(|&p| plausible_ptr(p))?;
        let top = read_ptr(lua_state + LS_TOP)?;
        if top < base + TVALUE_STRIDE || read_u32(base + 12)? != TAG_USERDATA {
            return None;
        }
        let userdata = read_ptr(base).filter(|&p| plausible_ptr(p))?;
        if read_u8(userdata + 1)? != TAG_USERDATA as u8 { return None; }
        let event = read_ptr(userdata + 0x10).filter(|&p| plausible_ptr(p))?;
        let descriptor = read_ptr(event).filter(|&p| plausible_ptr(p))?;
        let owner = read_ptr(event + 0x18).filter(|&p| plausible_ptr(p))?;
        let guest = Guest::new();
        if !guest.is_instance(owner) { return None; }
        let mut class = String::new();
        if !guest.class_name(owner, &mut class) || class.len() > 128 { return None; }
        let mut name = String::new();
        if !read_ptr(descriptor + 8)
            .is_some_and(|p| guest.read_std_string(p, &mut name))
            || name.len() > 128 { return None; }
        let descriptor_class = read_ptr(descriptor + 0x30)?;
        let owner_class = read_ptr(owner + 0x18)?;
        let kind = read_u32(descriptor + 0x20)?;
        let member = read_ptr(descriptor + 0x90)?;
        let holder = if (0x20..=0x1000).contains(&member) && member % 8 == 0 {
            read_ptr(owner + member).filter(|&p| plausible_ptr(p)).unwrap_or(0)
        } else { 0 };
        let head = if holder != 0 { read_ptr(holder + 8).unwrap_or(0) } else { 0 };
        Some(format!(
            "class={class}|event={name}|kind={kind}|member={member:#x}|holder={holder:#x}|head={head:#x}|owner={owner:#x}|descriptor={descriptor:#x}|descriptor_class={descriptor_class:#x}|owner_class={owner_class:#x}"
        ))
    })();
    match result {
        Some(value) => crate::native::fs::push_bytes(lua_state, value.as_bytes()),
        None => push_nil(lua_state),
    }
}

fn foreign_to(owner_state: usize, lua_state: usize) -> bool {
    match (read_ptr(owner_state + LS_GLOBAL), read_ptr(lua_state + LS_GLOBAL)) {
        (Some(owner_global), Some(caller_global)) if owner_global != 0 && caller_global != 0 =>
            owner_global != caller_global,
        _ => owner_state != lua_state,
    }
}

struct Binding {
    thread_ref: u32,
    function_ref: u32,
    owner_state: usize,
    waiter: bool,
}

fn node_binding(node: usize, image: usize) -> Option<Binding> {
    if !plausible_ptr(node) { return None; }
    let slot = read_ptr(node + 0x30).filter(|&p| plausible_ptr(p))?;
    let wait_vtable = image.checked_add(WAIT_SLOT_VTABLE_RVA);
    let waiter = wait_vtable.is_some() && read_ptr(slot) == wait_vtable;
    if waiter {
        let helper = read_ptr(slot + 0x38).filter(|&p| plausible_ptr(p))?;
        let owner_state = read_ptr(helper + 0x28).filter(|&p| plausible_ptr(p))?;
        let thread_ref = read_u32(helper + 0x30)?;
        let function_ref = read_u32(helper + 0x34)?;
        if thread_ref == 0 || thread_ref > MAX_REGISTRY_REF || function_ref != 0 {
            return None;
        }
        Some(Binding { thread_ref, function_ref: 0, owner_state, waiter: true })
    } else {
        let live = read_ptr(slot + 0x68).filter(|&p| plausible_ptr(p))?;
        let owner_state = read_ptr(live + 0x28).filter(|&p| plausible_ptr(p))?;
        let thread_ref = read_u32(live + 0x30)?;
        let function_ref = read_u32(live + 0x34)?;
        if thread_ref > MAX_REGISTRY_REF || function_ref > MAX_REGISTRY_REF {
            return None;
        }
        Some(Binding { thread_ref, function_ref, owner_state, waiter: false })
    }
}

fn connections(holder: usize, lua_state: usize) -> Option<Vec<Connection>> {
    let mut node = read_ptr(holder + 8)?;
    let mut seen = HashSet::new();
    let mut result = Vec::new();
    let image = IMAGE_BASE.load(Ordering::Relaxed);
    while node != 0 {
        if !plausible_ptr(node) || !seen.insert(node) || result.len() >= MAX_CONNECTIONS
            { return None; }
        let state = read_ptr(node + 0x20)?;
        if state != 0 && state != holder { return None; }
        let (thread_ref, function_ref, foreign_state, waiter) =
            match node_binding(node, image) {
                Some(binding) => (binding.thread_ref, binding.function_ref,
                    foreign_to(binding.owner_state, lua_state), binding.waiter),
                None => (0, 0, false, false),
            };
        result.push(Connection { node, thread_ref, function_ref, foreign_state,
            enabled: state == holder, waiter });
        node = read_ptr(node + 0x10)?;
    }
    Some(result)
}

fn holder_link_state(holder: usize, wanted: usize) -> Option<bool> {
    let mut cursor = read_ptr(holder + 8)?;
    let mut seen = HashSet::new();
    while cursor != 0 {
        if !plausible_ptr(cursor) || !seen.insert(cursor) || seen.len() > MAX_CONNECTIONS {
            return None;
        }
        if cursor == wanted { return Some(true); }
        cursor = read_ptr(cursor + 0x10)?;
    }
    Some(false)
}

fn number_argument(base: usize, index: usize) -> Option<usize> {
    let slot = base.checked_add(index.checked_mul(TVALUE_STRIDE)?)?;
    if read_u32(slot + 12)? != TAG_NUMBER { return None; }
    let mut raw = [0u8; 8];
    if !read_raw(slot, &mut raw) { return None; }
    let value = f64::from_le_bytes(raw);
    if !value.is_finite() || value < 0.0 || value.fract() != 0.0
        || value > 0x0000_ffff_ffff_ffffu64 as f64 { return None; }
    Some(value as usize)
}

fn connection_userdata(global: usize, wanted: &HashSet<usize>) -> HashMap<usize, usize> {
    let mut found = HashMap::new();
    let result = crate::native::gc::visit_objects(global, |object, tag| {
        if tag == TAG_USERDATA as u8 && read_u32(object + 4).is_some_and(|len| len >= 8) {
            if let Some(node) = read_ptr(object + 0x10) {
                if wanted.contains(&node) { found.insert(node, object); }
            }
        }
        true
    });
    if result.is_err() { found.clear(); }
    found
}

fn cell_number(value: u32) -> [u8; TVALUE_STRIDE] {
    cell_f64(value as f64)
}
fn cell_f64(value: f64) -> [u8; TVALUE_STRIDE] {
    let mut cell = [0u8; TVALUE_STRIDE];
    cell[..8].copy_from_slice(&value.to_bits().to_le_bytes());
    cell[12..16].copy_from_slice(&TAG_NUMBER.to_le_bytes());
    cell
}
fn cell_pointer(value: usize) -> [u8; TVALUE_STRIDE] {
    cell_f64(value as f64)
}
fn push_boolean(lua_state: usize, value: bool) -> i32 {
    let Some(top) = read_ptr(lua_state + LS_TOP).filter(|&p| plausible_ptr(p)) else { return 0; };
    if write_raw(top, &cell_boolean(value))
        && write_ptr(lua_state + LS_TOP, top + TVALUE_STRIDE) { 1 } else { 0 }
}
fn cell_boolean(value: bool) -> [u8; TVALUE_STRIDE] {
    let mut cell = [0u8; TVALUE_STRIDE];
    cell[0] = value as u8;
    cell[12..16].copy_from_slice(&TAG_BOOLEAN.to_le_bytes());
    cell
}
fn cell_userdata(value: Option<usize>) -> [u8; TVALUE_STRIDE] {
    let mut cell = [0u8; TVALUE_STRIDE];
    if let Some(value) = value {
        cell[..8].copy_from_slice(&value.to_le_bytes());
        cell[12..16].copy_from_slice(&TAG_USERDATA.to_le_bytes());
    } else { cell[12..16].copy_from_slice(&TAG_NIL.to_le_bytes()); }
    cell
}

fn push_nil(lua_state: usize) -> i32 {
    let Some(top) = read_ptr(lua_state + LS_TOP).filter(|&p| plausible_ptr(p)) else { return 0; };
    if write_raw(top, &cell_userdata(None)) && write_ptr(lua_state + LS_TOP, top + TVALUE_STRIDE) { 1 } else { 0 }
}

fn append_cell(lua_state: usize, cell: &[u8; TVALUE_STRIDE]) -> bool {
    let Some(top) = read_ptr(lua_state + LS_TOP).filter(|&p| plausible_ptr(p)) else {
        return false;
    };
    let Some(last) = read_ptr(lua_state + LS_STACK_LAST).filter(|&p| p >= top) else {
        return false;
    };
    if last - top < TVALUE_STRIDE { return false; }
    write_raw(top, cell) && write_ptr(lua_state + LS_TOP, top + TVALUE_STRIDE)
}

unsafe extern "sysv64" fn node_refs_raw(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let Some((node, binding)) = (|| {
        let base = read_ptr(lua_state + LS_BASE).filter(|&p| plausible_ptr(p))?;
        let top = read_ptr(lua_state + LS_TOP)?;
        if top < base + TVALUE_STRIDE { return None; }
        let node = number_argument(base, 0)?;
        let image = IMAGE_BASE.load(Ordering::Relaxed);
        let binding = node_binding(node, image)?;
        Some((node, binding))
    })() else { return push_nil(lua_state); };
    let enabled = read_ptr(node + 0x20).is_some_and(|holder| holder != 0);
    let same_vm = !foreign_to(binding.owner_state, lua_state);
    let values = [
        cell_f64(binding.thread_ref as f64),
        cell_f64(binding.function_ref as f64),
        cell_boolean(binding.waiter),
        cell_boolean(enabled),
        cell_boolean(same_vm),
    ];
    for cell in &values {
        if !append_cell(lua_state, cell) { return 0; }
    }
    5
}

unsafe extern "sysv64" fn detach_node_raw(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let detached = (|| {
        let base = read_ptr(lua_state + LS_BASE).filter(|&p| plausible_ptr(p))?;
        let top = read_ptr(lua_state + LS_TOP)?;
        if top < base + TVALUE_STRIDE { return None; }
        let node = number_argument(base, 0)?;
        if !plausible_ptr(node) || read_ptr(node + 0x20) == Some(0) { return None; }
        let slot = read_ptr(node + 0x30).filter(|&p| plausible_ptr(p))?;
        let image = IMAGE_BASE.load(Ordering::Relaxed);
        if image == 0 || read_ptr(slot) != image.checked_add(WAIT_SLOT_VTABLE_RVA) {
            return None;
        }
        let unlinked = guest::exec::with_guest_fs(|| elixir_win::guard::guarded(|| unsafe {
            let unlink: unsafe extern "sysv64" fn(usize) =
                std::mem::transmute(image + NODE_UNLINK_RVA);
            unlink(node);
            true
        }, |_| false));
        (unlinked && read_ptr(node + 0x20) == Some(0)).then_some(true)
    })().unwrap_or(false);
    push_boolean(lua_state, detached)
}

unsafe extern "sysv64" fn owner_actor_raw(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let resolved = (|| {
        let holder = match resolve_signal_holder(lua_state)? {
            ResolvedHolder::Holder(holder) => holder,
            ResolvedHolder::Empty => return None,
        };
        let base = read_ptr(lua_state + LS_BASE).filter(|&p| plausible_ptr(p))?;
        let top = read_ptr(lua_state + LS_TOP)?;
        if top < base + 2 * TVALUE_STRIDE { return None; }
        let node = number_argument(base, 1)?;
        if holder_link_state(holder, node) != Some(true) { return None; }
        let image = IMAGE_BASE.load(Ordering::Relaxed);
        let binding = node_binding(node, image)?;
        Some(binding.owner_state)
    })();
    let Some(owner_state) = resolved else { return push_nil(lua_state); };
    if crate::native::actor::push_actor_from_thread(lua_state, owner_state) {
        1
    } else {
        push_nil(lua_state)
    }
}

fn register_raw(state: usize, image: usize, name: &'static std::ffi::CStr,
    callback: unsafe extern "sysv64" fn(usize) -> i32) -> Result<(), String> {
    let result: Result<(), u32> = guest::exec::with_guest_fs(|| elixir_win::guard::guarded(
        || unsafe {
            let push: unsafe extern "sysv64" fn(usize,
                unsafe extern "sysv64" fn(usize) -> i32, *const c_char, i32, usize) =
                std::mem::transmute(image + PUSH_CCLOSURE_RVA);
            let set: unsafe extern "sysv64" fn(usize, i32, *const c_char) =
                std::mem::transmute(image + SET_FIELD_RVA);
            push(state, callback, name.as_ptr(), 0, 0);
            set(state, LUA_GLOBALSINDEX, name.as_ptr());
            Ok(())
        }, Err));
    result.map_err(|code| format!("signal actor registration faulted ({code:#x})"))
}

pub(crate) fn register_actor_callbacks(state: usize, image: usize) -> Result<(), String> {
    register_raw(state, image, c"__synx_signal_node_refs_raw", node_refs_raw)?;
    register_raw(state, image, c"__synx_signal_detach_node_raw", detach_node_raw)
}

unsafe extern "sysv64" fn getconnections_raw(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let resolved = match resolve_signal_holder(lua_state) {
        Some(resolved) => resolved,
        None => return push_nil(lua_state),
    };
    let entries = match resolved {
        ResolvedHolder::Empty => Vec::new(),
        ResolvedHolder::Holder(holder) => connections(holder, lua_state).unwrap_or_default(),
    };
    let Some(global) = read_ptr(lua_state + LS_GLOBAL).filter(|&p| plausible_ptr(p)) else { return push_nil(lua_state); };
    let wanted: HashSet<usize> = entries.iter().map(|item| item.node).collect();
    let userdata = connection_userdata(global, &wanted);
    let image = IMAGE_BASE.load(Ordering::Relaxed);
    if image == 0 { return push_nil(lua_state); }
    type Create = unsafe extern "sysv64" fn(usize, i32, i32);
    type Set = unsafe extern "sysv64" fn(usize, *const u8, *const u8, *const u8);
    let create: Create = std::mem::transmute(image + CREATE_TABLE_RVA);
    let set: Set = std::mem::transmute(image + SET_TABLE_RVA);
    guest::exec::with_guest_fs(|| create(lua_state, entries.len() as i32, 0));
    let Some(outer_top) = read_ptr(lua_state + LS_TOP) else { return 0; };
    if read_u32(outer_top - TVALUE_STRIDE + 12) != Some(TAG_TABLE) { return 0; }
    for (index, item) in entries.iter().enumerate() {
        guest::exec::with_guest_fs(|| create(lua_state, 7, 0));
        let Some(top) = read_ptr(lua_state + LS_TOP) else { return 0; };
        let entry_slot = top - TVALUE_STRIDE;
        if read_u32(entry_slot + 12) != Some(TAG_TABLE) { return 0; }
        let values = [cell_number(item.thread_ref), cell_number(item.function_ref),
            cell_boolean(item.foreign_state), cell_userdata(userdata.get(&item.node).copied()),
            cell_boolean(item.enabled), cell_number(u32::from(item.waiter)),
            cell_pointer(item.node)];
        for (key, value) in values.iter().enumerate() {
            let key = cell_number((key + 1) as u32);
            guest::exec::with_guest_fs(|| set(lua_state, entry_slot as *const u8, key.as_ptr(), value.as_ptr()));
        }
        let mut entry = [0u8; TVALUE_STRIDE];
        if !read_raw(entry_slot, &mut entry) { return 0; }
        let key = cell_number((index + 1) as u32);
        let outer_slot = top - 2 * TVALUE_STRIDE;
        guest::exec::with_guest_fs(|| set(lua_state, outer_slot as *const u8, key.as_ptr(), entry.as_ptr()));
        if !write_ptr(lua_state + LS_TOP, entry_slot) { return 0; }
    }
    1
}

                                                                          
                                                                           
                                                 
unsafe extern "sysv64" fn setconnectionenabled_raw(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let changed = (|| {
        let holder = match resolve_signal_holder(lua_state)? {
            ResolvedHolder::Holder(holder) => holder,
            ResolvedHolder::Empty => return None,
        };
        let base = read_ptr(lua_state + LS_BASE).filter(|&p| plausible_ptr(p))?;
        let top = read_ptr(lua_state + LS_TOP)?;
        if top < base + 3 * TVALUE_STRIDE
            || read_u32(base + TVALUE_STRIDE + 12)? != TAG_USERDATA
            || read_u32(base + 2 * TVALUE_STRIDE + 12)? != TAG_BOOLEAN { return None; }
        let userdata = read_ptr(base + TVALUE_STRIDE).filter(|&p| plausible_ptr(p))?;
        if read_u8(userdata + 1)? != TAG_USERDATA as u8 { return None; }
        let node = read_ptr(userdata + 0x10).filter(|&p| plausible_ptr(p))?;
        let desired = read_u8(base + 2 * TVALUE_STRIDE)? != 0;
        let mut cursor = read_ptr(holder + 8)?;
        let mut seen = HashSet::new();
        let mut linked = false;
        while cursor != 0 && seen.len() < MAX_CONNECTIONS {
            if !plausible_ptr(cursor) || !seen.insert(cursor) { return None; }
            if cursor == node { linked = true; break; }
            cursor = read_ptr(cursor + 0x10)?;
        }
        if !linked { return None; }
        let state = read_ptr(node + 0x20)?;
        if state != 0 && state != holder { return None; }
        let wanted = if desired { holder } else { 0 };
        if state != wanted && !write_ptr(node + 0x20, wanted) { return None; }
        (read_ptr(node + 0x20) == Some(wanted)).then_some(true)
    })().unwrap_or(false);
    let Some(top) = read_ptr(lua_state + LS_TOP).filter(|&p| plausible_ptr(p)) else { return 0; };
    if write_raw(top, &cell_boolean(changed))
        && write_ptr(lua_state + LS_TOP, top + TVALUE_STRIDE) { 1 } else { 0 }
}


unsafe extern "sysv64" fn setconnectionenabled_node_raw(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let changed = (|| {
        let holder = match resolve_signal_holder(lua_state)? {
            ResolvedHolder::Holder(holder) => holder,
            ResolvedHolder::Empty => return None,
        };
        let base = read_ptr(lua_state + LS_BASE).filter(|&p| plausible_ptr(p))?;
        let top = read_ptr(lua_state + LS_TOP)?;
        if top < base + 3 * TVALUE_STRIDE
            || read_u32(base + 2 * TVALUE_STRIDE + 12)? != TAG_BOOLEAN { return None; }
        let node = number_argument(base, 1)?;
        if !plausible_ptr(node) || holder_link_state(holder, node) != Some(true) { return None; }
        let state = read_ptr(node + 0x20)?;
        if state != 0 && state != holder { return None; }
        let desired = read_u8(base + 2 * TVALUE_STRIDE)? != 0;
        let wanted = if desired { holder } else { 0 };
        if state != wanted && !write_ptr(node + 0x20, wanted) { return None; }
        (read_ptr(node + 0x20) == Some(wanted)).then_some(true)
    })().unwrap_or(false);
    push_boolean(lua_state, changed)
}

unsafe extern "sysv64" fn detach_wait_raw(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let detached = (|| {
        let holder = match resolve_signal_holder(lua_state)? {
            ResolvedHolder::Holder(holder) => holder,
            ResolvedHolder::Empty => return None,
        };
        let base = read_ptr(lua_state + LS_BASE).filter(|&p| plausible_ptr(p))?;
        let top = read_ptr(lua_state + LS_TOP)?;
        if top < base + 2 * TVALUE_STRIDE { return None; }
        let node = number_argument(base, 1)?;
        if !plausible_ptr(node) || holder_link_state(holder, node) != Some(true) { return None; }
        let slot = read_ptr(node + 0x30).filter(|&p| plausible_ptr(p))?;
        let image = IMAGE_BASE.load(Ordering::Relaxed);
        if image == 0 || read_ptr(slot) != image.checked_add(WAIT_SLOT_VTABLE_RVA) {
            return None;
        }
        let unlinked = guest::exec::with_guest_fs(|| elixir_win::guard::guarded(|| unsafe {
            let unlink: unsafe extern "sysv64" fn(usize) =
                std::mem::transmute(image + NODE_UNLINK_RVA);
            unlink(node);
            true
        }, |_| false));
        if !unlinked { return None; }
        (holder_link_state(holder, node) == Some(false)).then_some(true)
    })().unwrap_or(false);
    push_boolean(lua_state, detached)
}

// The guard dispatcher hands control back to the VM through this forwarder so a
// failed callback can re-raise at assembly level after every Rust frame has
// returned, and so a yielding callback can suspend the native frame.
global_asm!(
    ".globl synapse_signal_forward",
    "synapse_signal_forward:",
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
    inner = sym signal_forward_inner,
    max_results = const MAX_SIGNAL_RESULTS,
);

unsafe extern "sysv64" {
    fn synapse_signal_forward(lua_state: usize) -> i32;
}

fn cell_tag(cell: &[u8; TVALUE_STRIDE]) -> u32 {
    u32::from_le_bytes(cell[12..16].try_into().unwrap()) & TAG_MASK
}

fn cell_address(cell: &[u8; TVALUE_STRIDE]) -> usize {
    usize::from_le_bytes(cell[..8].try_into().unwrap())
}

fn cell_from(value: usize, tag: u32) -> [u8; TVALUE_STRIDE] {
    let mut cell = [0u8; TVALUE_STRIDE];
    cell[..8].copy_from_slice(&value.to_le_bytes());
    cell[12..16].copy_from_slice(&tag.to_le_bytes());
    cell
}

fn function_cell(value: usize) -> [u8; TVALUE_STRIDE] { cell_from(value, TAG_FUNCTION) }
fn table_cell(value: usize) -> [u8; TVALUE_STRIDE] { cell_from(value, TAG_TABLE) }
fn nil_cell() -> [u8; TVALUE_STRIDE] { cell_from(0, TAG_NIL) }

fn read_cell(address: usize) -> Option<[u8; TVALUE_STRIDE]> {
    let mut cell = [0u8; TVALUE_STRIDE];
    read_raw(address, &mut cell).then_some(cell)
}

fn string_bytes(cell: &[u8; TVALUE_STRIDE]) -> Option<String> {
    if cell_tag(cell) != TAG_STRING { return None; }
    let string = cell_address(cell);
    if !plausible_ptr(string) || read_u8(string + 1) != Some(TAG_STRING as u8) { return None; }
    let length = read_u32(string + TSTRING_LEN)? as usize;
    if length > MAX_TEXT_BYTES { return None; }
    let mut bytes = vec![0u8; length];
    if length > 0 && !read_raw(string + TSTRING_DATA, &mut bytes) { return None; }
    String::from_utf8(bytes).ok()
}

fn is_table_object(pointer: usize) -> bool {
    plausible_ptr(pointer) && read_u8(pointer + 1) == Some(TAG_TABLE as u8)
}

fn lookup_object_field(table: usize, key_ptr: usize, key_tag: u32) -> Option<(usize, u32)> {
    if !is_table_object(table) { return None; }
    let lsizenode = read_u8(table + TABLE_LSIZENODE_OFFSET)?;
    if lsizenode > 20 { return None; }
    let count = 1usize << lsizenode;
    if count > MAX_NODE_SCAN { return None; }
    let nodes = read_ptr(table + TABLE_NODE_OFFSET).filter(|&p| plausible_ptr(p))?;
    for index in 0..count {
        let entry = index.checked_mul(TABLE_NODE_STRIDE).and_then(|offset| nodes.checked_add(offset))?;
        if read_u32(entry + NODE_KEY_TAG_OFFSET)? & TAG_MASK != key_tag { continue; }
        if read_ptr(entry + NODE_KEY_PTR_OFFSET) != Some(key_ptr) { continue; }
        return Some((read_ptr(entry).unwrap_or(0), read_u32(entry + NODE_VALUE_TAG_OFFSET)?));
    }
    None
}

fn lookup_string_field(table: usize, key: &str) -> Option<(usize, u32)> {
    if !is_table_object(table) { return None; }
    let lsizenode = read_u8(table + TABLE_LSIZENODE_OFFSET)?;
    if lsizenode > 20 { return None; }
    let count = 1usize << lsizenode;
    if count > MAX_NODE_SCAN { return None; }
    let nodes = read_ptr(table + TABLE_NODE_OFFSET).filter(|&p| plausible_ptr(p))?;
    let mut bytes = [0u8; MAX_FIELD_KEY_LEN];
    for index in 0..count {
        let entry = index.checked_mul(TABLE_NODE_STRIDE).and_then(|offset| nodes.checked_add(offset))?;
        if read_u32(entry + NODE_KEY_TAG_OFFSET)? & TAG_MASK != TAG_STRING { continue; }
        let string = read_ptr(entry + NODE_KEY_PTR_OFFSET).filter(|&p| plausible_ptr(p))?;
        if read_u8(string + 1) != Some(TAG_STRING as u8) { continue; }
        let length = read_u32(string + TSTRING_LEN)? as usize;
        if length == 0 || length > MAX_FIELD_KEY_LEN || length != key.len() { continue; }
        if !read_raw(string + TSTRING_DATA, &mut bytes[..length]) { continue; }
        if &bytes[..length] != key.as_bytes() { continue; }
        return Some((read_ptr(entry).unwrap_or(0), read_u32(entry + NODE_VALUE_TAG_OFFSET)?));
    }
    None
}

fn lookup_number_field(table: usize, index: usize) -> Option<(usize, u32)> {
    if index == 0 || !is_table_object(table) { return None; }
    let count = read_u32(table + TABLE_ARRAY_COUNT_OFFSET)? as usize;
    if index <= count {
        let array = read_ptr(table + TABLE_ARRAY_POINTER_OFFSET).filter(|&p| plausible_ptr(p))?;
        let slot = array.checked_add((index - 1).checked_mul(TVALUE_STRIDE)?)?;
        let mut cell = [0u8; TVALUE_STRIDE];
        if !read_raw(slot, &mut cell) || cell_tag(&cell) == TAG_NIL { return None; }
        return Some((cell_address(&cell), u32::from_le_bytes(cell[12..16].try_into().unwrap())));
    }
    lookup_object_field(table, (index as f64).to_bits() as usize, TAG_NUMBER)
}

/// Resolves a global through the executor table and its `__index` chain, the
/// way the wrapper's bare global reads do at call time.
fn global_value(lua_state: usize, name: &str) -> Option<[u8; TVALUE_STRIDE]> {
    // Lua closures resolve globals through their captured environment even
    // when the engine invokes them on another thread, so use the executor
    // table saved at registration rather than the caller's globals.
    let globals = match EXECUTOR_GLOBALS.load(Ordering::Acquire) {
        0 => read_ptr(lua_state + LS_GLOBALS)?,
        saved => saved,
    };
    if !is_table_object(globals) { return None; }
    let mut table = globals;
    for _ in 0..MAX_GLOBAL_CHAIN {
        if let Some((value, tag)) = lookup_string_field(table, name) {
            if tag & TAG_MASK != TAG_NIL { return Some(cell_from(value, tag)); }
        }
        let metatable = read_ptr(table + TABLE_METATABLE_OFFSET).filter(|&p| is_table_object(p))?;
        match lookup_string_field(metatable, "__index") {
            Some((next, tag)) if tag & TAG_MASK == TAG_TABLE && is_table_object(next) => table = next,
            _ => return None,
        }
    }
    None
}

fn global_function(lua_state: usize, name: &str) -> Option<usize> {
    global_value(lua_state, name)
        .filter(|cell| cell_tag(cell) == TAG_FUNCTION)
        .map(|cell| cell_address(&cell))
}

fn global_table(lua_state: usize, name: &str) -> Option<usize> {
    global_value(lua_state, name)
        .filter(|cell| cell_tag(cell) == TAG_TABLE && is_table_object(cell_address(cell)))
        .map(|cell| cell_address(&cell))
}

fn table_field_function(table: usize, name: &str) -> Option<usize> {
    lookup_string_field(table, name)
        .filter(|(_, tag)| tag & TAG_MASK == TAG_FUNCTION)
        .map(|(value, _)| value)
}

fn set_table_value(lua_state: usize, table: &[u8; TVALUE_STRIDE],
    key: &[u8; TVALUE_STRIDE], value: &[u8; TVALUE_STRIDE]) -> bool {
    let image = IMAGE_BASE.load(Ordering::Relaxed);
    if image == 0 { return false; }
    type Set = unsafe extern "sysv64" fn(usize, *const u8, *const u8, *const u8);
    let set: Set = unsafe { std::mem::transmute(image + SET_TABLE_RVA) };
    guest::exec::with_guest_fs(|| unsafe {
        set(lua_state, table.as_ptr(), key.as_ptr(), value.as_ptr());
    });
    true
}

/// Pushes `text` and returns its cell. The string stays on the stack so it
/// remains a GC root until the caller's next call resets the frame.
fn push_text(lua_state: usize, text: &str) -> Option<[u8; TVALUE_STRIDE]> {
    let top = read_ptr(lua_state + LS_TOP).filter(|&p| plausible_ptr(p))?;
    if crate::native::fs::push_bytes(lua_state, text.as_bytes()) != 1 { return None; }
    read_cell(top)
}

fn argument_cell(lua_state: usize, index: usize) -> Option<[u8; TVALUE_STRIDE]> {
    let base = read_ptr(lua_state + LS_BASE).filter(|&p| plausible_ptr(p))?;
    let top = read_ptr(lua_state + LS_TOP)?;
    let slot = base.checked_add(index.checked_sub(1)?.checked_mul(TVALUE_STRIDE)?)?;
    if slot >= top { return None; }
    read_cell(slot)
}

fn argument_count(lua_state: usize) -> Option<usize> {
    let base = read_ptr(lua_state + LS_BASE).filter(|&p| plausible_ptr(p))?;
    let top = read_ptr(lua_state + LS_TOP)?;
    if top < base || (top - base) % TVALUE_STRIDE != 0 { return None; }
    let count = (top - base) / TVALUE_STRIDE;
    (count <= MAX_SIGNAL_RESULTS).then_some(count)
}

fn result_cell(lua_state: usize, index: usize) -> Option<[u8; TVALUE_STRIDE]> {
    let base = read_ptr(lua_state + LS_BASE)?;
    read_cell(base + index * TVALUE_STRIDE)
}

fn result_boolean(lua_state: usize, index: usize) -> bool {
    result_cell(lua_state, index).is_some_and(|cell| cell_tag(&cell) == TAG_BOOLEAN && cell[0] != 0)
}

fn push_one(lua_state: usize, cell: &[u8; TVALUE_STRIDE]) -> usize {
    if append_cell(lua_state, cell) { 1 } else { 0 }
}

/// Calls `closure` with `arguments`, leaving the results at the frame base.
fn call_lua(lua_state: usize, closure: usize,
    arguments: &[[u8; TVALUE_STRIDE]]) -> Result<usize, usize> {
    let Some(base) = read_ptr(lua_state + LS_BASE).filter(|&p| plausible_ptr(p)) else { return Err(0); };
    let Some(last) = read_ptr(lua_state + LS_STACK_LAST) else { return Err(0); };
    // yieldable_call shifts the arguments up one slot to insert the closure.
    let Some(required) = arguments.len().checked_add(1)
        .and_then(|count| count.checked_mul(TVALUE_STRIDE))
        .and_then(|bytes| base.checked_add(bytes)) else { return Err(0); };
    if required > last { return Err(0); }
    for (index, cell) in arguments.iter().enumerate() {
        if !write_raw(base + index * TVALUE_STRIDE, cell) { return Err(0); }
    }
    if !write_ptr(lua_state + LS_TOP, base + arguments.len() * TVALUE_STRIDE) { return Err(0); }
    let count = crate::native::newcclosure::yieldable_call(lua_state, closure);
    if count == usize::MAX { return Err(usize::MAX); }
    if count == crate::native::newcclosure::runtime_error_address() { return Err(count); }
    Ok(count)
}

fn raise_text(lua_state: usize, message: &str) -> usize {
    let _ = crate::native::fs::push_bytes(lua_state, message.as_bytes());
    crate::native::newcclosure::runtime_error_address()
}

fn publish_function(lua_state: usize, name: &str, closure: usize) -> bool {
    let Ok(name) = std::ffi::CString::new(name) else { return false; };
    let image = IMAGE_BASE.load(Ordering::Relaxed);
    if image == 0 || !append_cell(lua_state, &function_cell(closure)) { return false; }
    let set: unsafe extern "sysv64" fn(usize, i32, *const c_char) =
        unsafe { std::mem::transmute(image + SET_FIELD_RVA) };
    guest::exec::with_guest_fs(|| unsafe { set(lua_state, LUA_GLOBALSINDEX, name.as_ptr()); });
    true
}

fn upvalue_cell(closure: usize, index: usize) -> Option<[u8; TVALUE_STRIDE]> {
    let offset = C_UPREFS.checked_add(index.checked_mul(TVALUE_STRIDE)?)?;
    read_cell(closure.checked_add(offset)?)
}

fn upvalue_number(closure: usize, index: usize) -> Option<f64> {
    let cell = upvalue_cell(closure, index)?;
    if cell_tag(&cell) != TAG_NUMBER { return None; }
    Some(f64::from_bits(u64::from_le_bytes(cell[..8].try_into().ok()?)))
}

fn kind_from_number(value: f64) -> Option<u64> {
    if !value.is_finite() || value < 0.0 || value.fract() != 0.0
        || value > u64::MAX as f64 { return None; }
    Some(value as u64)
}

fn current_closure(lua_state: usize) -> Option<usize> {
    let call_info = read_ptr(lua_state + LS_CALL_INFO)?;
    let slot = read_ptr(call_info + 0x10).filter(|&p| plausible_ptr(p))?;
    let stack = read_ptr(lua_state + LS_STACK)?;
    let top = read_ptr(lua_state + LS_TOP)?;
    if slot < stack || slot >= top || (slot - stack) % TVALUE_STRIDE != 0 { return None; }
    if read_u32(slot + 12)? != TAG_FUNCTION { return None; }
    read_ptr(slot).filter(|&p| plausible_ptr(p))
}

/// Roots `cell` in the keepalive table so the guest GC keeps it alive.
fn keep_cell(lua_state: usize, cell: &[u8; TVALUE_STRIDE]) -> bool {
    let table = KEEPALIVE.load(Ordering::Acquire);
    if table == 0 { return false; }
    let key = cell_f64(NEXT_KEEPALIVE_KEY.fetch_add(1, Ordering::Relaxed) as f64);
    set_table_value(lua_state, &table_cell(table), &key, cell)
}

fn keep_closure(lua_state: usize, closure: usize) -> bool {
    keep_cell(lua_state, &function_cell(closure))
}

fn build_closure(lua_state: usize, name: &std::ffi::CStr, kind: u64,
    extra: &[[u8; TVALUE_STRIDE]]) -> Option<usize> {
    let image = IMAGE_BASE.load(Ordering::Relaxed);
    let continuation = crate::native::newcclosure::yieldable_continuation();
    if image == 0 || continuation == 0 { return None; }
    let slot = read_ptr(lua_state + LS_TOP).filter(|&p| plausible_ptr(p))?;
    let last = read_ptr(lua_state + LS_STACK_LAST)?;
    let mut top = slot;
    for cell in std::iter::once(cell_f64(kind as f64)).chain(extra.iter().copied()) {
        if top.checked_add(TVALUE_STRIDE)? > last { return None; }
        if !write_raw(top, &cell) || !write_ptr(lua_state + LS_TOP, top + TVALUE_STRIDE) { return None; }
        top += TVALUE_STRIDE;
    }
    guest::exec::with_guest_fs(|| unsafe {
        let push: unsafe extern "sysv64" fn(usize,
            unsafe extern "sysv64" fn(usize) -> i32, *const c_char, i32, usize) =
            std::mem::transmute(image + PUSH_CCLOSURE_RVA);
        push(lua_state, synapse_signal_forward, name.as_ptr(),
            (1 + extra.len()) as i32, continuation);
    });
    read_ptr(slot).filter(|&p| plausible_ptr(p))
}

fn create_weak_key_table(image: usize, lua_state: usize) -> Option<usize> {
    type Create = unsafe extern "sysv64" fn(usize, i32, i32);
    type SetField = unsafe extern "sysv64" fn(usize, i32, *const c_char);
    type SetMetatable = unsafe extern "sysv64" fn(usize, i32) -> i32;
    let create: Create = unsafe { std::mem::transmute(image + CREATE_TABLE_RVA) };
    let set_field: SetField = unsafe { std::mem::transmute(image + SET_FIELD_RVA) };
    let set_metatable: SetMetatable = unsafe { std::mem::transmute(image + SET_METATABLE_RVA) };
    let top = read_ptr(lua_state + LS_TOP)?;
    let built = (|| -> Option<()> {
        guest::exec::with_guest_fs(|| unsafe {
            create(lua_state, 0, 0);
            create(lua_state, 0, 0);
        });
        if crate::native::fs::push_bytes(lua_state, b"k") != 1 { return None; }
        guest::exec::with_guest_fs(|| unsafe {
            set_field(lua_state, -2, c"__mode".as_ptr());
            set_metatable(lua_state, -2);
        });
        Some(())
    })();
    let _ = write_ptr(lua_state + LS_TOP, top);
    built.and(read_ptr(top).filter(|&p| is_table_object(p)))
}

fn callback_message(text_ok: bool, text: Option<&str>) -> String {
    if text_ok { text.map(str::to_owned).unwrap_or_else(|| "unknown error".into()) }
    else { "unknown error".into() }
}

fn traceback_or_message(message: &str, traced: Option<&str>) -> String {
    match traced {
        Some(traced) if !traced.is_empty() => traced.to_owned(),
        _ => message.to_owned(),
    }
}

fn caller_is_executor(ok: bool, value: Option<(u32, bool)>) -> bool {
    ok && value.is_some_and(|(tag, truth)| tag & TAG_MASK == TAG_BOOLEAN && truth)
}

fn report_signal_callback(lua_state: usize) -> Result<usize, usize> {
    let failure = argument_cell(lua_state, 1).unwrap_or_else(nil_cell);
    let pcall = global_function(lua_state, "pcall");
    let tostring = global_function(lua_state, "tostring");
    let (text_ok, text) = match (pcall, tostring) {
        (Some(pcall), Some(tostring)) => {
            let count = call_lua(lua_state, pcall, &[function_cell(tostring), failure])?;
            let ok = count >= 1 && result_boolean(lua_state, 0);
            let text = if count >= 2 { result_cell(lua_state, 1).and_then(|cell| string_bytes(&cell)) } else { None };
            (ok, text)
        }
        _ => (false, None),
    };
    let message = callback_message(text_ok, text.as_deref());
    let mut trace = message.clone();
    if let Some(traceback) = global_table(lua_state, "debug").and_then(|table| table_field_function(table, "traceback")) {
        if let Some(pcall) = pcall {
            if let Some(message_cell) = push_text(lua_state, &message) {
                let count = call_lua(lua_state, pcall,
                    &[function_cell(traceback), message_cell, cell_f64(2.0)])?;
                let ok = count >= 1 && result_boolean(lua_state, 0);
                let traced = if count >= 2 { result_cell(lua_state, 1).and_then(|cell| string_bytes(&cell)) } else { None };
                trace = traceback_or_message(&message, ok.then_some(traced.as_deref()).flatten());
            }
        }
    }
    let environment = match global_function(lua_state, "getgenv") {
        Some(getgenv) => {
            let count = call_lua(lua_state, getgenv, &[])?;
            if count >= 1 { result_cell(lua_state, 0).filter(|cell| cell_tag(cell) == TAG_TABLE).map(|cell| cell_address(&cell)) } else { None }
        }
        None => None,
    };
    let report = environment
        .and_then(|environment| lookup_string_field(environment, "__synx_report_error_raw"))
        .filter(|(_, tag)| tag & TAG_MASK == TAG_FUNCTION)
        .map(|(value, _)| value);
    if let Some(report) = report {
        if let Some(pcall) = pcall {
            if let (Some(kind), Some(source), Some(message_cell), Some(trace_cell)) =
                (push_text(lua_state, "runtime"), push_text(lua_state, "Synapse X User Script"),
                    push_text(lua_state, &message), push_text(lua_state, &trace)) {
                let _ = call_lua(lua_state, pcall,
                    &[function_cell(report), kind, source, message_cell, trace_cell])?;
            }
        }
    } else if let (Some(pcall), Some(warn)) = (pcall, global_function(lua_state, "warn")) {
        let text = format!("[Synapse X] Runtime Error\n{trace}");
        if let Some(text_cell) = push_text(lua_state, &text) {
            let _ = call_lua(lua_state, pcall, &[function_cell(warn), text_cell])?;
        }
    }
    match push_text(lua_state, &message) {
        Some(_) => Ok(1),
        None => Ok(0),
    }
}

fn executor_caller(lua_state: usize) -> Result<bool, usize> {
    let Some(caller) = global_function(lua_state, "checkcaller") else { return Ok(false); };
    let Some(pcall) = global_function(lua_state, "pcall") else { return Ok(false); };
    let count = call_lua(lua_state, pcall, &[function_cell(caller)])?;
    let ok = count >= 1 && result_boolean(lua_state, 0);
    let value = if count >= 2 {
        result_cell(lua_state, 1).map(|cell| (u32::from_le_bytes(cell[12..16].try_into().unwrap()), cell[0] != 0))
    } else { None };
    Ok(caller_is_executor(ok, value))
}

/// What guard_signal_callback does for one argument, kept pure for tests.
#[derive(Debug, PartialEq, Eq)]
enum GuardAction { PassThrough, Reuse(usize), Create }

fn guard_action(is_function: bool, cached: Option<usize>) -> GuardAction {
    if !is_function { GuardAction::PassThrough }
    else { cached.map_or(GuardAction::Create, GuardAction::Reuse) }
}

fn guard_api(lua_state: usize) -> Result<usize, usize> {
    let callback = argument_cell(lua_state, 1).unwrap_or_else(nil_cell);
    let guarded_table = GUARDED_CALLBACKS.load(Ordering::Acquire);
    let original_table = ORIGINAL_CALLBACKS.load(Ordering::Acquire);
    let cached = if cell_tag(&callback) == TAG_FUNCTION && guarded_table != 0 {
        lookup_object_field(guarded_table, cell_address(&callback), TAG_FUNCTION)
            .filter(|(_, tag)| tag & TAG_MASK != TAG_NIL)
            .map(|(value, _)| value)
    } else { None };
    match guard_action(cell_tag(&callback) == TAG_FUNCTION, cached) {
        GuardAction::PassThrough => return Ok(push_one(lua_state, &callback)),
        GuardAction::Reuse(value) => return Ok(push_one(lua_state, &function_cell(value))),
        GuardAction::Create => {}
    }
    if guarded_table == 0 || original_table == 0 { return Ok(0); }
    let Some(guarded) = build_closure(lua_state, c"signal guard", KIND_GUARD_WRAPPER, &[callback]) else {
        return Ok(0);
    };
    // The weak-keyed table holds the guarded closure as a strong value, so it
    // lives exactly as long as the callback key, like the Lua tables did.
    let guarded_cell = function_cell(guarded);
    set_table_value(lua_state, &table_cell(guarded_table), &callback, &guarded_cell);
    set_table_value(lua_state, &table_cell(original_table), &guarded_cell, &callback);
    Ok(1)
}

fn guard_wrapper(lua_state: usize, closure: usize) -> Result<usize, usize> {
    let Some(callback) = upvalue_cell(closure, 1) else { return Ok(0); };
    let Some(xpcall) = global_function(lua_state, "xpcall") else { return Ok(0); };
    let report = REPORT_CLOSURE.load(Ordering::Acquire);
    if report == 0 { return Ok(0); }
    let count = argument_count(lua_state).unwrap_or(0);
    let mut arguments = Vec::with_capacity(count + 2);
    arguments.push(function_cell(cell_address(&callback)));
    arguments.push(function_cell(report));
    for index in 1..=count {
        match argument_cell(lua_state, index) {
            Some(cell) => arguments.push(cell),
            None => break,
        }
    }
    call_lua(lua_state, xpcall, &arguments)
}

fn field_cell(table: usize, name: &str) -> Option<[u8; TVALUE_STRIDE]> {
    lookup_string_field(table, name).map(|(value, tag)| cell_from(value, tag))
}

fn field_boolean(table: usize, name: &str) -> bool {
    field_cell(table, name).is_some_and(|cell| cell_tag(&cell) == TAG_BOOLEAN && cell[0] != 0)
}

fn boolean_field(table: usize, name: &str) -> Option<bool> {
    field_cell(table, name)
        .filter(|cell| cell_tag(cell) == TAG_BOOLEAN)
        .map(|cell| cell[0] != 0)
}

fn set_field_value(lua_state: usize, table: usize, name: &str,
    value: &[u8; TVALUE_STRIDE]) -> bool {
    let Some(top) = read_ptr(lua_state + LS_TOP) else { return false; };
    let Some(key) = push_text(lua_state, name) else { return false; };
    let ok = set_table_value(lua_state, &table_cell(table), &key, value);
    let _ = write_ptr(lua_state + LS_TOP, top);
    ok
}

fn create_table(lua_state: usize, array: i32, hash: i32) -> Option<usize> {
    let image = IMAGE_BASE.load(Ordering::Relaxed);
    if image == 0 { return None; }
    type Create = unsafe extern "sysv64" fn(usize, i32, i32);
    let create: Create = unsafe { std::mem::transmute(image + CREATE_TABLE_RVA) };
    guest::exec::with_guest_fs(|| unsafe { create(lua_state, array, hash); });
    read_ptr(lua_state + LS_TOP)
        .and_then(|top| top.checked_sub(TVALUE_STRIDE))
        .and_then(read_ptr)
}

fn pop_cells(lua_state: usize, count: usize) -> bool {
    let Some(top) = read_ptr(lua_state + LS_TOP) else { return false; };
    let Some(reduced) = top.checked_sub(count.saturating_mul(TVALUE_STRIDE)) else {
        return false;
    };
    write_ptr(lua_state + LS_TOP, reduced)
}

/// Per-invocation scratch values rooted in the keepalive table. Entries survive
/// a yield (the drop never runs) but a fresh id per invocation prevents reuse.
struct Scratch {
    lua_state: usize,
    id: u64,
    table: usize,
}

impl Scratch {
    fn new(lua_state: usize) -> Option<Self> {
        let keepalive = KEEPALIVE.load(Ordering::Acquire);
        if keepalive == 0 { return None; }
        let id = NEXT_KEEPALIVE_KEY.fetch_add(1, Ordering::Relaxed);
        let table = create_table(lua_state, 0, 8)?;
        if !set_table_value(lua_state, &table_cell(keepalive), &cell_f64(id as f64),
            &table_cell(table)) {
            return None;
        }
        let _ = pop_cells(lua_state, 1);
        Some(Self { lua_state, id, table })
    }

    fn put(&self, slot: usize, cell: &[u8; TVALUE_STRIDE]) -> bool {
        set_table_value(self.lua_state, &table_cell(self.table), &cell_f64(slot as f64), cell)
    }

    fn get(&self, slot: usize) -> Option<[u8; TVALUE_STRIDE]> {
        lookup_number_field(self.table, slot).map(|(value, tag)| cell_from(value, tag))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let keepalive = KEEPALIVE.load(Ordering::Acquire);
        if keepalive != 0 {
            set_table_value(self.lua_state, &table_cell(keepalive),
                &cell_f64(self.id as f64), &nil_cell());
        }
    }
}

fn method_name(method: u64) -> Option<&'static str> {
    match method {
        METHOD_DISABLE => Some("Disable"),
        METHOD_ENABLE => Some("Enable"),
        METHOD_DISCONNECT => Some("Disconnect"),
        METHOD_FIRE => Some("Fire"),
        METHOD_DEFER => Some("Defer"),
        _ => None,
    }
}

fn set_method(lua_state: usize, connection: usize, method: u64, state: usize) -> bool {
    let Some(name) = method_name(method) else { return false; };
    let Some(closure) = build_closure(lua_state, c"signal connection method", KIND_CONNECTION,
        &[cell_f64(method as f64), table_cell(state)]) else {
        return false;
    };
    let value = function_cell(closure);
    let ok = set_field_value(lua_state, connection, name, &value);
    let _ = pop_cells(lua_state, 1);
    ok
}

fn number_is(cell: &[u8; TVALUE_STRIDE], wanted: f64) -> bool {
    cell_tag(cell) == TAG_NUMBER
        && f64::from_bits(u64::from_le_bytes(cell[..8].try_into().unwrap())) == wanted
}

fn number_nonzero(cell: Option<&[u8; TVALUE_STRIDE]>) -> bool {
    match cell {
        Some(cell) if cell_tag(cell) == TAG_NUMBER =>
            f64::from_bits(u64::from_le_bytes(cell[..8].try_into().unwrap())) != 0.0,
        Some(cell) => cell_tag(cell) != TAG_NIL,
        None => false,
    }
}

/// Builds one connection object and its methods. The connection is left on the
/// stack; the caller roots it and restores the stack.
fn build_connection(lua_state: usize, row: usize, signal: &[u8; TVALUE_STRIDE],
    registry: usize) -> Option<(usize, [u8; TVALUE_STRIDE])> {
    let row_field = |index: usize| lookup_number_field(row, index).map(|(value, tag)| cell_from(value, tag));
    let foreign = row_field(3).is_some_and(|cell| cell_tag(&cell) == TAG_BOOLEAN && cell[0] != 0);
    let native = row_field(4).unwrap_or_else(nil_cell);
    let waiter = row_field(6).is_some_and(|cell| number_is(&cell, 1.0));
    let node = row_field(7).unwrap_or_else(nil_cell);
    let thread_ref = row_field(1).unwrap_or_else(nil_cell);
    let function_ref = row_field(2).unwrap_or_else(nil_cell);
    let enabled = row_field(5).is_some_and(|cell| cell_tag(&cell) == TAG_BOOLEAN && cell[0] != 0);
    let thread = if !foreign && number_nonzero(Some(&thread_ref)) {
        registry_lookup(registry, &thread_ref)
    } else { None };
    let callback = if !foreign && number_nonzero(Some(&function_ref)) {
        registry_lookup(registry, &function_ref)
    } else { None };
    let lua_connection = number_nonzero(Some(&thread_ref)) && number_nonzero(Some(&function_ref));
    let public_callback = callback.filter(|cell| cell_tag(cell) == TAG_FUNCTION).map(|cell| {
        let original_table = ORIGINAL_CALLBACKS.load(Ordering::Acquire);
        let mapped = if original_table != 0 {
            lookup_object_field(original_table, cell_address(&cell), TAG_FUNCTION)
        } else { None };
        match mapped {
            Some((value, tag)) if tag & TAG_MASK == TAG_FUNCTION => cell_from(value, tag),
            _ => cell,
        }
    });
    let public_thread = thread.filter(|cell| cell_tag(cell) == TAG_THREAD);

    let connection = create_table(lua_state, 0, 8)?;
    if !set_field_value(lua_state, connection, "Enabled", &cell_boolean(enabled)) { return None; }
    if !set_field_value(lua_state, connection, "ForeignState", &cell_boolean(foreign)) { return None; }
    if !set_field_value(lua_state, connection, "LuaConnection", &cell_boolean(lua_connection)) { return None; }
    if !set_field_value(lua_state, connection, "Function", public_callback.as_ref().unwrap_or(&nil_cell())) { return None; }
    if !set_field_value(lua_state, connection, "Thread", public_thread.as_ref().unwrap_or(&nil_cell())) { return None; }

    let state = create_table(lua_state, 0, 10)?;
    for (name, value) in [
        ("signal", *signal),
        ("native", native),
        ("node", node),
        ("thread", public_thread.unwrap_or_else(nil_cell)),
        // Fire/Defer invoke the registered closure, not the public original:
        // the guarded wrapper is what reports callback errors.
        ("callback", callback.unwrap_or_else(nil_cell)),
        ("waiter", cell_boolean(waiter)),
        ("foreign", cell_boolean(foreign)),
        ("disconnected", cell_boolean(false)),
    ] {
        if !set_field_value(lua_state, state, name, &value) { return None; }
    }
    if waiter {
        for method in [METHOD_DISABLE, METHOD_ENABLE, METHOD_DISCONNECT, METHOD_FIRE, METHOD_DEFER] {
            if !set_method(lua_state, connection, method, state) { return None; }
        }
    } else {
        for method in [METHOD_DISABLE, METHOD_ENABLE, METHOD_DISCONNECT] {
            if !set_method(lua_state, connection, method, state) { return None; }
        }
        if public_callback.is_some() {
            for method in [METHOD_FIRE, METHOD_DEFER] {
                if !set_method(lua_state, connection, method, state) { return None; }
            }
        }
    }
    Some((connection, node))
}

/// Numeric index following `__index` tables, for the registry's sandboxed view.
fn index_number_chain(table: usize, index: usize) -> Option<(usize, u32)> {
    let mut current = table;
    for _ in 0..MAX_GLOBAL_CHAIN {
        if let Some(found) = lookup_number_field(current, index) { return Some(found); }
        if !is_table_object(current) { return None; }
        let metatable = read_ptr(current + TABLE_METATABLE_OFFSET).filter(|&p| is_table_object(p))?;
        match lookup_string_field(metatable, "__index") {
            Some((next, tag)) if tag & TAG_MASK == TAG_TABLE && is_table_object(next) => current = next,
            _ => return None,
        }
    }
    None
}

fn registry_lookup(registry: usize, reference: &[u8; TVALUE_STRIDE]) -> Option<[u8; TVALUE_STRIDE]> {
    if cell_tag(reference) != TAG_NUMBER { return None; }
    let value = f64::from_bits(u64::from_le_bytes(reference[..8].try_into().unwrap()));
    if !value.is_finite() || value <= 0.0 || value.fract() != 0.0 || value > u32::MAX as f64 {
        return None;
    }
    index_number_chain(registry, value as usize).map(|(pointer, tag)| cell_from(pointer, tag))
}

fn getconnections_full(lua_state: usize) -> Result<usize, usize> {
    const UNVERIFIED: &str = "getconnections: this signal class is not verified in this build";
    let Some(signal) = argument_cell(lua_state, 1) else { return Err(raise_text(lua_state, UNVERIFIED)); };
    let Some(scratch) = Scratch::new(lua_state) else { return Ok(0); };
    // Root the signal before the first call overwrites the argument slot.
    if !scratch.put(3, &signal) { return Ok(0); }
    let Some(raw_get) = global_function(lua_state, "__synx_signal_connections_raw") else {
        return Err(raise_text(lua_state, UNVERIFIED));
    };
    let _ = call_lua(lua_state, raw_get, &[signal])?;
    let Some(raw_cell) = result_cell(lua_state, 0) else { return Err(raise_text(lua_state, UNVERIFIED)); };
    if cell_tag(&raw_cell) != TAG_TABLE { return Err(raise_text(lua_state, UNVERIFIED)); }
    let raw = cell_address(&raw_cell);
    if !scratch.put(1, &raw_cell) { return Ok(0); }
    let Some(getreg) = global_function(lua_state, "getreg") else { return Ok(0); };
    let _ = call_lua(lua_state, getreg, &[])?;
    let Some(registry_cell) = result_cell(lua_state, 0) else { return Ok(0); };
    if cell_tag(&registry_cell) != TAG_TABLE { return Ok(0); }
    let registry = cell_address(&registry_cell);
    if !scratch.put(2, &registry_cell) { return Ok(0); }
    let Some(result_table) = create_table(lua_state, 8, 0) else { return Ok(0); };
    if !scratch.put(4, &table_cell(result_table)) { return Ok(0); }
    let _ = pop_cells(lua_state, 1);
    let mut rows = 0usize;
    while rows < MAX_CONNECTIONS && lookup_number_field(raw, rows + 1).is_some() { rows += 1; }
    let nodes_table = CONNECTION_NODES.load(Ordering::Acquire);
    let saved = read_ptr(lua_state + LS_BASE).unwrap_or(0);
    let mut written = 0usize;
    for index in 1..=rows {
        let Some((row, tag)) = lookup_number_field(raw, index) else { break; };
        if tag & TAG_MASK != TAG_TABLE || !is_table_object(row) { break; }
        let built = build_connection(lua_state, row, &signal, registry);
        if let Some((connection, node)) = built {
            written += 1;
            let key = cell_f64(written as f64);
            set_table_value(lua_state, &table_cell(result_table), &key, &table_cell(connection));
            if nodes_table != 0 {
                set_table_value(lua_state, &table_cell(nodes_table),
                    &table_cell(connection), &node);
            }
        }
        let _ = write_ptr(lua_state + LS_TOP, saved);
        if built.is_none() { break; }
    }
    let Some(result) = scratch.get(4) else { return Ok(0); };
    Ok(push_one(lua_state, &result))
}

fn call_global_first(lua_state: usize, name: &str,
    arguments: &[[u8; TVALUE_STRIDE]]) -> Result<Option<[u8; TVALUE_STRIDE]>, usize> {
    let Some(function) = global_function(lua_state, name) else { return Ok(None); };
    let count = call_lua(lua_state, function, arguments)?;
    Ok((count >= 1).then(|| result_cell(lua_state, 0)).flatten())
}

fn truthy(cell: Option<[u8; TVALUE_STRIDE]>) -> bool {
    cell.is_some_and(|cell| cell_tag(&cell) != TAG_NIL && !(cell_tag(&cell) == TAG_BOOLEAN && cell[0] == 0))
}

fn pack_arguments(lua_state: usize, first: usize) -> Option<usize> {
    let count = argument_count(lua_state)?;
    let kept = count.saturating_sub(first.saturating_sub(1));
    let table = create_table(lua_state, kept as i32, 0)?;
    for index in first..=count {
        let cell = argument_cell(lua_state, index)?;
        set_table_value(lua_state, &table_cell(table), &cell_f64((index - first + 1) as f64), &cell);
    }
    set_field_value(lua_state, table, "n", &cell_f64(kept as f64));
    Some(table)
}

fn unpack_arguments(table: usize) -> Vec<[u8; TVALUE_STRIDE]> {
    let Some(count_cell) = field_cell(table, "n") else { return Vec::new(); };
    if cell_tag(&count_cell) != TAG_NUMBER { return Vec::new(); }
    let count = f64::from_bits(u64::from_le_bytes(count_cell[..8].try_into().unwrap()));
    if !count.is_finite() || count < 0.0 || count.fract() != 0.0 || count > MAX_SIGNAL_RESULTS as f64 {
        return Vec::new();
    }
    // table.unpack keeps embedded nils, so holes become explicit nil cells
    // instead of being skipped.
    (1..=count as usize).map(|index| lookup_number_field(table, index)
        .map(|(value, tag)| cell_from(value, tag)).unwrap_or_else(nil_cell)).collect()
}

fn state_boolean(state: usize, name: &str) -> bool {
    field_boolean(state, name)
}

fn state_cell(state: usize, name: &str) -> Option<[u8; TVALUE_STRIDE]> {
    field_cell(state, name)
}

fn mark_disconnected(lua_state: usize, self_table: usize, state: usize) {
    set_field_value(lua_state, state, "disconnected", &cell_boolean(true));
    set_field_value(lua_state, self_table, "Enabled", &cell_boolean(false));
}

fn connection_method(lua_state: usize, closure: usize) -> Result<usize, usize> {
    let Some(method) = upvalue_number(closure, 1).and_then(kind_from_number) else { return Ok(0); };
    let Some(state_value) = upvalue_cell(closure, 2) else { return Ok(0); };
    if cell_tag(&state_value) != TAG_TABLE { return Ok(0); }
    let state = cell_address(&state_value);
    let Some(self_cell) = argument_cell(lua_state, 1) else { return Ok(0); };
    if cell_tag(&self_cell) != TAG_TABLE { return Ok(0); }
    let self_table = cell_address(&self_cell);
    // Calls below overwrite the argument slot; keep the connection reachable
    // through the state table that the method closures own.
    set_field_value(lua_state, state, "self", &self_cell);
    let signal = state_cell(state, "signal").unwrap_or_else(nil_cell);
    let native = state_cell(state, "native").unwrap_or_else(nil_cell);
    let node = state_cell(state, "node").unwrap_or_else(nil_cell);
    let waiter = state_boolean(state, "waiter");
    match method {
        METHOD_DISABLE => {
            if state_boolean(state, "disconnected") { return Ok(0); }
            if waiter {
                let ok = cell_tag(&node) == TAG_NUMBER
                    && truthy(call_global_first(lua_state, "__synx_signal_setenabled_node_raw",
                        &[signal, node, cell_boolean(false)])?);
                if !ok { return Err(raise_text(lua_state, "connection could not be disabled")); }
            } else {
                if cell_tag(&native) == TAG_NIL {
                    return Err(raise_text(lua_state, "connection has no verified native handle"));
                }
                let ok = truthy(call_global_first(lua_state, "__synx_signal_setenabled_raw",
                    &[signal, native, cell_boolean(false)])?);
                if !ok { return Err(raise_text(lua_state, "connection could not be disabled")); }
            }
            set_field_value(lua_state, self_table, "Enabled", &cell_boolean(false));
            Ok(0)
        }
        METHOD_ENABLE => {
            if state_boolean(state, "disconnected") {
                return Err(raise_text(lua_state, "disconnected connection cannot be enabled"));
            }
            if waiter {
                let ok = cell_tag(&node) == TAG_NUMBER
                    && truthy(call_global_first(lua_state, "__synx_signal_setenabled_node_raw",
                        &[signal, node, cell_boolean(true)])?);
                if !ok { return Err(raise_text(lua_state, "connection could not be enabled")); }
            } else {
                if cell_tag(&native) == TAG_NIL {
                    return Err(raise_text(lua_state, "connection has no verified native handle"));
                }
                let ok = truthy(call_global_first(lua_state, "__synx_signal_setenabled_raw",
                    &[signal, native, cell_boolean(true)])?);
                if !ok { return Err(raise_text(lua_state, "connection could not be enabled")); }
            }
            set_field_value(lua_state, self_table, "Enabled", &cell_boolean(true));
            Ok(0)
        }
        METHOD_DISCONNECT => {
            if state_boolean(state, "disconnected") { return Ok(0); }
            if waiter {
                if cell_tag(&node) == TAG_NUMBER {
                    let _ = call_global_first(lua_state, "__synx_signal_detach_wait_raw",
                        &[signal, node])?;
                }
                mark_disconnected(lua_state, self_table, state);
                return Ok(0);
            }
            if cell_tag(&native) == TAG_NIL {
                return Err(raise_text(lua_state, "connection has no verified native handle"));
            }
            let current = call_global_first(lua_state, "__synx_signal_connections_raw", &[signal])?;
            let Some(current) = current.filter(|cell| cell_tag(cell) == TAG_TABLE) else {
                return Err(raise_text(lua_state, "connection membership could not be verified"));
            };
            let mut linked = false;
            for index in 1..=MAX_CONNECTIONS {
                let Some((item, tag)) = lookup_number_field(cell_address(&current), index) else { break; };
                if tag & TAG_MASK != TAG_TABLE { break; }
                if lookup_number_field(item, 4).is_some_and(|(value, tag)|
                    tag & TAG_MASK == TAG_USERDATA && value == cell_address(&native)) {
                    linked = true;
                    break;
                }
            }
            if linked {
                let ok = truthy(call_global_first(lua_state, "__synx_signal_setenabled_raw",
                    &[signal, native, cell_boolean(true)])?);
                if !ok { return Err(raise_text(lua_state, "connection could not be disconnected")); }
                call_object_method(lua_state, &native, "Disconnect")?;
            }
            mark_disconnected(lua_state, self_table, state);
            Ok(0)
        }
        METHOD_FIRE | METHOD_DEFER if waiter => {
            if state_boolean(state, "disconnected") || !field_boolean(self_table, "Enabled")
                || field_boolean(self_table, "ForeignState") { return Ok(0); }
            let Some(target) = field_cell(self_table, "Thread").filter(|cell| cell_tag(cell) == TAG_THREAD)
                else { return Ok(0); };
            // The detach call overwrites the argument slots, so the varargs are
            // packed and rooted first, exactly where the Lua version packed them.
            let Some(scratch) = Scratch::new(lua_state) else { return Ok(0); };
            let Some(packed) = pack_arguments(lua_state, 2) else { return Ok(0); };
            if !scratch.put(1, &table_cell(packed)) { return Ok(0); }
            let ok = cell_tag(&node) == TAG_NUMBER
                && truthy(call_global_first(lua_state, "__synx_signal_detach_wait_raw",
                    &[signal, node])?);
            if !ok { return Err(raise_text(lua_state, "waiter could not be detached")); }
            mark_disconnected(lua_state, self_table, state);
            let Some(arguments) = scratch.get(1).filter(|cell| cell_tag(cell) == TAG_TABLE)
                else { return Ok(0); };
            if method == METHOD_FIRE {
                let Some(spawn) = raw_task_spawn(lua_state) else { return Ok(0); };
                let mut call_arguments = vec![target];
                call_arguments.extend(unpack_arguments(cell_address(&arguments)));
                let _ = call_lua(lua_state, spawn, &call_arguments)?;
                Ok(0)
            } else {
                let Some(task) = global_table(lua_state, "task") else { return Ok(0); };
                let Some(defer) = table_field_function(task, "defer") else { return Ok(0); };
                let saved = read_ptr(lua_state + LS_TOP).unwrap_or(0);
                let outcome = (|| -> Result<(), usize> {
                    let Some(deferred) = build_closure(lua_state, c"signal deferred spawn",
                        KIND_DEFERRED_SPAWN, &[target, arguments]) else {
                        return Ok(());
                    };
                    let _ = call_lua(lua_state, defer, &[function_cell(deferred)])?;
                    Ok(())
                })();
                outcome?;
                let _ = write_ptr(lua_state + LS_TOP, saved);
                Ok(0)
            }
        }
        METHOD_FIRE => {
            let Some(callback) = state_cell(state, "callback").filter(|cell| cell_tag(cell) == TAG_FUNCTION)
                else { return Ok(0); };
            let count = argument_count(lua_state).unwrap_or(1);
            let mut arguments = Vec::with_capacity(count.saturating_sub(1));
            for index in 2..=count {
                if let Some(cell) = argument_cell(lua_state, index) { arguments.push(cell); }
            }
            call_lua(lua_state, cell_address(&callback), &arguments)
        }
        METHOD_DEFER => {
            let Some(callback) = state_cell(state, "callback").filter(|cell| cell_tag(cell) == TAG_FUNCTION)
                else { return Ok(0); };
            let Some(task) = global_table(lua_state, "task") else { return Ok(0); };
            let Some(defer) = table_field_function(task, "defer") else { return Ok(0); };
            let count = argument_count(lua_state).unwrap_or(1);
            let mut arguments = vec![function_cell(cell_address(&callback))];
            for index in 2..=count {
                if let Some(cell) = argument_cell(lua_state, index) { arguments.push(cell); }
            }
            call_lua(lua_state, defer, &arguments)
        }
        _ => Ok(0),
    }
}

fn call_object_method(lua_state: usize, object: &[u8; TVALUE_STRIDE],
    name: &str) -> Result<(), usize> {
    let Some(getrawmetatable) = global_function(lua_state, "getrawmetatable") else { return Ok(()); };
    let _ = call_lua(lua_state, getrawmetatable, &[*object])?;
    let Some(metatable_cell) = result_cell(lua_state, 0).filter(|cell| cell_tag(cell) == TAG_TABLE) else {
        return Ok(());
    };
    let metatable = cell_address(&metatable_cell);
    let method = match lookup_string_field(metatable, "__index") {
        Some((value, tag)) if tag & TAG_MASK == TAG_FUNCTION => {
            let Some(name_cell) = push_text(lua_state, name) else { return Ok(()); };
            let _ = call_lua(lua_state, value, &[*object, name_cell])?;
            result_cell(lua_state, 0)
        }
        Some((value, tag)) if tag & TAG_MASK == TAG_TABLE =>
            lookup_string_field(value, name).map(|(value, tag)| cell_from(value, tag)),
        _ => None,
    };
    if let Some(method) = method.filter(|cell| cell_tag(cell) == TAG_FUNCTION) {
        let _ = call_lua(lua_state, cell_address(&method), &[*object])?;
        return Ok(());
    }
    // Some userdata only implement namecall: the method name travels in
    // lua_State::namecall instead of as an argument.
    let Some((namecall, tag)) = lookup_string_field(metatable, "__namecall") else { return Ok(()); };
    if tag & TAG_MASK != TAG_FUNCTION { return Ok(()); }
    let Some(top) = read_ptr(lua_state + LS_TOP) else { return Ok(()); };
    let Some(name_cell) = push_text(lua_state, name) else { return Ok(()); };
    let name_pointer = cell_address(&name_cell);
    let Some(scratch) = Scratch::new(lua_state) else { return Ok(()); };
    if !scratch.put(1, &name_cell) { return Ok(()); }
    let old = read_ptr(lua_state + LS_NAMECALL).unwrap_or(0);
    if !write_ptr(lua_state + LS_NAMECALL, name_pointer) { return Ok(()); }
    let outcome = call_lua(lua_state, namecall, &[*object]);
    let _ = write_ptr(lua_state + LS_NAMECALL, old);
    // A yield or an error owns the stack from here; only a normal return can
    // drop the method-name string.
    outcome?;
    let _ = write_ptr(lua_state + LS_TOP, top);
    Ok(())
}

fn raw_task_spawn(lua_state: usize) -> Option<usize> {
    let saved = RAW_TASK_SPAWN.load(Ordering::Acquire);
    if saved != 0 { return Some(saved); }
    global_table(lua_state, "task").and_then(|task| table_field_function(task, "spawn"))
}

fn deferred_spawn(lua_state: usize, closure: usize) -> Result<usize, usize> {
    let Some(target) = upvalue_cell(closure, 1).filter(|cell| cell_tag(cell) == TAG_THREAD) else {
        return Ok(0);
    };
    let Some(arguments) = upvalue_cell(closure, 2).filter(|cell| cell_tag(cell) == TAG_TABLE) else {
        return Ok(0);
    };
    let Some(spawn) = raw_task_spawn(lua_state) else { return Ok(0); };
    let mut values = vec![target];
    values.extend(unpack_arguments(cell_address(&arguments)));
    let _ = call_lua(lua_state, spawn, &values)?;
    Ok(0)
}

const ACTOR_SIGNAL_DISPATCH_SOURCE: &str = "\
local packed = table.pack(...)
local nodes = packed[1]
local registry = getreg()
for _, node in ipairs(nodes) do
    local tref, fref, waiter, enabled, same = __synx_signal_node_refs_raw(node)
    if same == true and enabled == true then
        if waiter == true then
            if type(tref) == \"number\" and __synx_signal_detach_node_raw(node) then
                local target = registry[tref]
                if type(target) == \"thread\" then
                    task.spawn(target, table.unpack(packed, 2, packed.n))
                end
            end
        elseif type(fref) == \"number\" then
            local callback = registry[fref]
            if type(callback) == \"function\" then
                task.spawn(callback, table.unpack(packed, 2, packed.n))
            end
        end
    end
end
";

fn dispatch_foreign(lua_state: usize, signal: &[u8; TVALUE_STRIDE], connections: usize,
    arguments: usize) -> Result<(), usize> {
    if global_function(lua_state, "__synx_signal_owner_actor_raw").is_none() { return Ok(()); }
    let Some(getgenv) = global_function(lua_state, "getgenv") else { return Ok(()); };
    let _ = call_lua(lua_state, getgenv, &[])?;
    let Some(environment) = result_cell(lua_state, 0).filter(|cell| cell_tag(cell) == TAG_TABLE)
        else { return Ok(()); };
    let environment = cell_address(&environment);
    // `rawget(environment, "run_on_actor") or run_on_actor`: nil and false
    // fall through, any other non-function value wins and then fails the type
    // check, exactly like the Lua expression.
    let runner = match lookup_string_field(environment, "run_on_actor") {
        Some((value, tag)) if tag & TAG_MASK == TAG_FUNCTION => Some(value),
        Some((value, tag)) if tag & TAG_MASK == TAG_BOOLEAN && value == 0 =>
            global_function(lua_state, "run_on_actor"),
        Some((_, tag)) if tag & TAG_MASK == TAG_NIL =>
            global_function(lua_state, "run_on_actor"),
        Some(_) => None,
        None => global_function(lua_state, "run_on_actor"),
    };
    let Some(runner) = runner else { return Ok(()); };
    let Some(raw_owner) = global_function(lua_state, "__synx_signal_owner_actor_raw") else {
        return Ok(());
    };
    let Some(pcall) = global_function(lua_state, "pcall") else { return Ok(()); };
    let Some(type_of) = global_function(lua_state, "typeof") else { return Ok(()); };
    let Some(scratch) = Scratch::new(lua_state) else { return Ok(()); };
    let Some(passes) = create_table(lua_state, 0, 8) else { return Ok(()); };
    if !scratch.put(10, &table_cell(passes)) { return Ok(()); }
    let _ = pop_cells(lua_state, 1);
    let nodes_table = CONNECTION_NODES.load(Ordering::Acquire);
    let mut order: Vec<([u8; TVALUE_STRIDE], Vec<[u8; TVALUE_STRIDE]>)> = Vec::new();
    for index in 1..=MAX_CONNECTIONS {
        let Some((connection, tag)) = lookup_number_field(connections, index) else { break; };
        if tag & TAG_MASK != TAG_TABLE { break; }
        if !field_boolean(connection, "Enabled") || !field_boolean(connection, "ForeignState") {
            continue;
        }
        if nodes_table == 0 { continue; }
        let Some((node, node_tag)) = lookup_object_field(nodes_table, connection, TAG_TABLE)
            else { continue; };
        if node_tag & TAG_MASK != TAG_NUMBER { continue; }
        let node = cell_from(node, node_tag);
        let _ = call_lua(lua_state, pcall, &[function_cell(raw_owner), *signal, node])?;
        if !result_boolean(lua_state, 0) { continue; }
        let Some(actor) = result_cell(lua_state, 1) else { continue; };
        let _ = call_lua(lua_state, type_of, &[actor])?;
        if result_cell(lua_state, 0).and_then(|cell| string_bytes(&cell)).as_deref() != Some("Instance") {
            continue;
        }
        let key = cell_address(&actor);
        let position = order.iter().position(|(saved, _)| cell_address(saved) == key);
        let index = match position {
            Some(index) => index,
            None => {
                // Root the actor as a strong key while the insert may rehash.
                if !append_cell(lua_state, &actor) {
                    return Ok(());
                }
                let rooted_actor = read_ptr(lua_state + LS_TOP)
                    .and_then(|top| top.checked_sub(TVALUE_STRIDE))
                    .and_then(read_cell)
                    .unwrap_or(actor);
                let inserted = set_table_value(lua_state, &table_cell(passes),
                    &rooted_actor, &cell_boolean(true));
                let _ = pop_cells(lua_state, 1);
                if !inserted { return Ok(()); }
                order.push((actor, Vec::new()));
                order.len() - 1
            }
        };
        order[index].1.push(node);
    }
    let values = unpack_arguments(arguments);
    for (actor, nodes) in order {
        let Some(nodes_table) = create_table(lua_state, nodes.len() as i32, 0) else { return Ok(()); };
        for (index, node) in nodes.iter().enumerate() {
            set_table_value(lua_state, &table_cell(nodes_table), &cell_f64((index + 1) as f64), node);
        }
        let Some(pass) = create_table(lua_state, (values.len() + 1) as i32, 0) else { return Ok(()); };
        set_table_value(lua_state, &table_cell(pass), &cell_f64(1.0), &table_cell(nodes_table));
        for (index, value) in values.iter().enumerate() {
            set_table_value(lua_state, &table_cell(pass), &cell_f64((index + 2) as f64), value);
        }
        let pass_count = values.len() + 1;
        set_field_value(lua_state, pass, "n", &cell_f64(pass_count as f64));
        if !scratch.put(11, &table_cell(pass)) { return Ok(()); }
        // The pass is rooted now; the nodes table was copied into it.
        let _ = pop_cells(lua_state, 2);
        let Some(source) = push_text(lua_state, ACTOR_SIGNAL_DISPATCH_SOURCE) else { return Ok(()); };
        let mut call_arguments = vec![function_cell(runner), actor, source];
        call_arguments.extend(unpack_arguments(pass));
        let _ = call_lua(lua_state, pcall, &call_arguments)?;
    }
    Ok(())
}

/// `connection.Enabled == true and connection.ForeignState == false`, with a
/// missing or non-boolean ForeignState treated as not local.
fn local_connection(enabled: bool, foreign: Option<bool>) -> bool {
    enabled && foreign == Some(false)
}

fn firesignal_full(lua_state: usize) -> Result<usize, usize> {
    let signal = argument_cell(lua_state, 1).unwrap_or_else(nil_cell);
    // Varargs live in the argument slots a call overwrites, so pack and root
    // them before the typeof validation call.
    let Some(scratch) = Scratch::new(lua_state) else { return Ok(0); };
    if !scratch.put(3, &signal) { return Ok(0); }
    let Some(arguments) = pack_arguments(lua_state, 2) else { return Ok(0); };
    if !scratch.put(1, &table_cell(arguments)) { return Ok(0); }
    let Some(type_of) = global_function(lua_state, "typeof") else { return Ok(0); };
    let _ = call_lua(lua_state, type_of, &[signal])?;
    let kind = result_cell(lua_state, 0).and_then(|cell| string_bytes(&cell));
    if kind.as_deref() != Some("RBXScriptSignal") {
        return Err(raise_text(lua_state, "firesignal expects an RBXScriptSignal"));
    }
    let saved = read_ptr(lua_state + LS_BASE).unwrap_or(0);
    let outcome = (|| -> Result<(), usize> {
        let Some(getconnections) = global_function(lua_state, "getconnections") else { return Ok(()); };
        let _ = call_lua(lua_state, getconnections, &[signal])?;
        let Some(connections) = result_cell(lua_state, 0).filter(|cell| cell_tag(cell) == TAG_TABLE)
            else { return Ok(()); };
        if !scratch.put(2, &connections) { return Ok(()); }
        let connections = cell_address(&connections);
        let values = unpack_arguments(arguments);
        let Some(pcall) = global_function(lua_state, "pcall") else { return Ok(()); };
        let task = global_table(lua_state, "task");
        for index in 1..=MAX_CONNECTIONS {
            let Some((connection, tag)) = lookup_number_field(connections, index) else { break; };
            if tag & TAG_MASK != TAG_TABLE { break; }
            if !local_connection(field_boolean(connection, "Enabled"),
                boolean_field(connection, "ForeignState")) {
                continue;
            }
            let function = field_cell(connection, "Function");
            if let Some(function) = function.filter(|cell| cell_tag(cell) == TAG_FUNCTION) {
                if let Some(spawn) = task.and_then(|task| table_field_function(task, "spawn")) {
                    let mut call_arguments = vec![function];
                    call_arguments.extend(values.iter().copied());
                    let _ = call_lua(lua_state, spawn, &call_arguments)?;
                }
            } else if field_cell(connection, "Thread").is_some_and(|cell| cell_tag(&cell) == TAG_THREAD) {
                let fire = field_cell(connection, "Fire").filter(|cell| cell_tag(cell) == TAG_FUNCTION);
                if let Some(fire) = fire {
                    let mut call_arguments = vec![function_cell(cell_address(&fire)), table_cell(connection)];
                    call_arguments.extend(values.iter().copied());
                    let _ = call_lua(lua_state, pcall, &call_arguments)?;
                }
            }
        }
        dispatch_foreign(lua_state, &signal, connections, arguments)
    })();
    outcome?;
    let _ = write_ptr(lua_state + LS_TOP, saved);
    Ok(0)
}

fn guarded_method(method: Option<&str>) -> bool {
    matches!(method, Some("Connect" | "Once" | "ConnectParallel"))
}

fn namecall_guard(lua_state: usize, closure: usize) -> Result<usize, usize> {
    let Some(state) = upvalue_cell(closure, 1).filter(|cell| support::cell_tag(cell) == TAG_TABLE)
        else { return Ok(0); };
    let state = support::cell_address(&state);
    let Some(original) = support::lookup_string_field(state, "original").map(|(value, tag)| support::cell_from(value, tag)).filter(|cell| support::cell_tag(cell) == TAG_FUNCTION)
        else { return Ok(0); };
    let Some(packed) = pack_arguments(lua_state, 1) else { return Ok(0); };
    if !keep_cell(lua_state, &table_cell(packed)) { return Ok(0); }
    let method = support::global_function(lua_state, "getnamecallmethod")
        .map(|function| support::call_lua(lua_state, function, &[]))
        .transpose()?
        .filter(|&count| count >= 1)
        .and_then(|_| support::result_cell(lua_state, 0))
        .and_then(|cell| support::string_value(&cell));
    let guard_method = guarded_method(method.as_deref());
    let executor = match support::global_function(lua_state, "__synx_signal_executor_caller_raw") {
        Some(function) => match support::call_lua(lua_state, function, &[]) {
            Ok(count) => count >= 1 && support::truthy(support::result_cell(lua_state, 0)),
            Err(address) if address == usize::MAX => return Err(address),
            Err(_) => false,
        },
        None => false,
    };
    if guard_method && executor {
        let argument = support::lookup_number_field(packed, 2)
            .map(|(value, tag)| support::cell_from(value, tag));
        if let Some(argument) = argument.filter(|cell| support::cell_tag(cell) == TAG_FUNCTION) {
            if let Some(guard) = support::global_function(lua_state, "__synx_signal_guard_callback_raw") {
                let count = support::call_lua(lua_state, guard, &[argument])?;
                if count >= 1 {
                    if let Some(replacement) = support::result_cell(lua_state, 0) {
                        support::set_table_value(lua_state, &support::table_cell(packed),
                            &support::number_cell(2.0), &replacement);
                    }
                }
            }
        }
    }
    let values = unpack_arguments(packed);
    support::call_lua(lua_state, support::cell_address(&original), &values)
}

fn install_signal_guard(lua_state: usize) -> Result<(), usize> {
    crate::logging::trace::info("signal guard: start");
    let Some(game) = support::global_value(lua_state, "game") else { return Ok(()); };
    let Some(service_name) = support::push_text(lua_state, "RunService") else { return Ok(()); };
    let run_service = match support::call_object(lua_state, &game, "GetService", &[service_name]) {
        Ok(count) if count >= 1 => support::result_cell(lua_state, 0),
        _ => None,
    };
    let Some(run_service) = run_service else { return Ok(()); };
    crate::logging::trace::info("signal guard: got RunService");
    let Ok(Some(sample)) = support::index_object(lua_state, &run_service, "Heartbeat")
        else { return Ok(()); };
    crate::logging::trace::info("signal guard: got Heartbeat");
    let (Some(getrawmetatable), Some(pcall)) =
        (support::script_global_function(lua_state, "getrawmetatable"),
            support::global_function(lua_state, "pcall")) else { return Ok(()); };
    let count = match support::call_lua(lua_state, pcall,
        &[support::function_cell(getrawmetatable), sample]) {
        Ok(count) => count,
        Err(_) => return Ok(()),
    };
    crate::logging::trace::info(&format!("signal guard: getrawmetatable count={count}"));
    if count < 2 || !support::result_boolean(lua_state, 0) { return Ok(()); }
    let Some(metatable) = support::result_cell(lua_state, 1).filter(|cell| support::cell_tag(cell) == 6)
        else { return Ok(()); };
    let metatable = support::cell_address(&metatable);
    if support::lookup_string_field(metatable, "__namecall")
        .is_none_or(|(_, tag)| tag & support::TAG_MASK != TAG_FUNCTION) { return Ok(()); }
    crate::logging::trace::info("signal guard: metatable has __namecall");
    let (Some(hook), Some(_getnamecall)) =
        (support::script_global_function(lua_state, "hookmetamethod"),
            support::script_global_function(lua_state, "getnamecallmethod")) else { return Ok(()); };
    let Some(state) = support::create_table(lua_state, 0, 2) else { return Ok(()); };
    if !keep_cell(lua_state, &table_cell(state)) { return Ok(()); }
    let Some(replacement) = build_closure(lua_state, c"signal namecall guard", KIND_NAMECALL_GUARD,
        &[table_cell(state)]) else { return Ok(()); };
    let Some(method_name) = support::push_text(lua_state, "__namecall") else { return Ok(()); };
    crate::logging::trace::info(&format!("signal guard: calling hookmetamethod hook={hook:#x} replacement={replacement:#x}"));
    let count = match support::call_lua(lua_state, pcall,
        &[support::function_cell(hook), sample, method_name, support::function_cell(replacement)]) {
        Ok(count) => count,
        Err(_) => return Ok(()),
    };
    crate::logging::trace::info(&format!("signal guard: hookmetamethod returned count={count}"));
    let hooked = count >= 1 && support::result_boolean(lua_state, 0);
    let previous = if count >= 2 { support::result_cell(lua_state, 1) } else { None };
    if hooked && previous.as_ref().is_some_and(|cell| support::cell_tag(cell) == TAG_FUNCTION) {
        let previous = previous.unwrap();
        let _ = support::set_field_value(lua_state, state,
            "original", &previous);
        return Ok(());
    }
    crate::logging::trace::info("signal guard: hookmetamethod fallback");
    let Some(environment) = support::global_function(lua_state, "getgenv")
        .map(|function| support::call_lua(lua_state, function, &[]))
        .transpose()?
        .filter(|&count| count >= 1)
        .and_then(|_| support::result_cell(lua_state, 0))
        .filter(|cell| support::cell_tag(cell) == 6) else { return Ok(()); };
    let report = support::lookup_string_field(support::cell_address(&environment), "__synx_report_error_raw")
        .filter(|(_, tag)| tag & support::TAG_MASK == TAG_FUNCTION)
        .map(|(value, _)| value);
    if let Some(report) = report {
        let previous_cell = previous.unwrap_or_else(nil_cell);
        let text = match support::global_function(lua_state, "tostring") {
            Some(tostring) => match support::call_lua(lua_state, tostring, &[previous_cell]) {
                Ok(count) if count >= 1 => support::result_cell(lua_state, 0)
                    .and_then(|cell| support::string_value(&cell)).unwrap_or_default(),
                _ => String::new(),
            },
            None => String::new(),
        };
        let message = format!("signal callback guard unavailable: {text}");
        if let (Some(kind), Some(source), Some(message_cell), Some(empty)) =
            (support::push_text(lua_state, "internal"), support::push_text(lua_state, "Synapse X Executor"),
                support::push_text(lua_state, &message), support::push_text(lua_state, "")) {
            let _ = support::call_lua(lua_state, pcall,
                &[support::function_cell(report), kind, source, message_cell, empty]);
        }
    }
    Ok(())
}

unsafe extern "sysv64" fn install_signal_guard_native(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let _ = install_signal_guard(lua_state);
    0
}

fn typeof_is(lua_state: usize, value: &[u8; TVALUE_STRIDE], expected: &str)
    -> Result<bool, usize> {
    let Some(type_of) = global_function(lua_state, "typeof") else { return Ok(false); };
    let count = call_lua(lua_state, type_of, &[*value])?;
    Ok(count >= 1 && result_cell(lua_state, 0)
        .and_then(|cell| string_bytes(&cell)).as_deref() == Some(expected))
}

fn table_method(lua_state: usize, table: usize, name: &str)
    -> Result<Option<[u8; TVALUE_STRIDE]>, usize> {
    if let Some((value, tag)) = lookup_string_field(table, name) {
        if tag & TAG_MASK != TAG_NIL { return Ok(Some(cell_from(value, tag))); }
    }
    let Some(metatable) = read_ptr(table + TABLE_METATABLE_OFFSET).filter(|&p| is_table_object(p))
        else { return Ok(None); };
    match lookup_string_field(metatable, "__index") {
        Some((value, tag)) if tag & TAG_MASK == TAG_FUNCTION => {
            let Some(name_cell) = push_text(lua_state, name) else { return Ok(None); };
            let count = call_lua(lua_state, value, &[table_cell(table), name_cell])?;
            Ok((count >= 1).then(|| result_cell(lua_state, 0)).flatten())
        }
        Some((value, tag)) if tag & TAG_MASK == TAG_TABLE =>
            Ok(lookup_string_field(value, name).map(|(value, tag)| cell_from(value, tag))),
        _ => Ok(None),
    }
}

fn call_table_method(lua_state: usize, table: usize, name: &str,
    extra: &[[u8; TVALUE_STRIDE]]) -> Result<(), usize> {
    let Some(method) = table_method(lua_state, table, name)? else {
        return Err(raise_text(lua_state, &format!("attempt to call a nil value (method '{name}')")));
    };
    if cell_tag(&method) != TAG_FUNCTION {
        return Err(raise_text(lua_state, &format!("attempt to call a nil value (method '{name}')")));
    }
    let mut arguments = vec![table_cell(table)];
    arguments.extend_from_slice(extra);
    let _ = call_lua(lua_state, cell_address(&method), &arguments)?;
    Ok(())
}

fn connection_argument(lua_state: usize, message: &str) -> Result<usize, usize> {
    match argument_cell(lua_state, 1).filter(|cell| cell_tag(cell) == TAG_TABLE) {
        Some(cell) => Ok(cell_address(&cell)),
        None => Err(raise_text(lua_state, message)),
    }
}

fn getconnection_api(lua_state: usize) -> Result<usize, usize> {
    let signal = argument_cell(lua_state, 1).unwrap_or_else(nil_cell);
    let Some(scratch) = Scratch::new(lua_state) else { return Ok(0); };
    if !scratch.put(1, &signal) { return Ok(0); }
    if !typeof_is(lua_state, &signal, "RBXScriptSignal")? {
        return Err(raise_text(lua_state, "getconnection expects an RBXScriptSignal"));
    }
    let Some(index_cell) = argument_cell(lua_state, 2).filter(|cell| cell_tag(cell) == TAG_NUMBER)
        else { return Err(raise_text(lua_state, "getconnection expects a connection index")); };
    let index = f64::from_bits(u64::from_le_bytes(index_cell[..8].try_into().unwrap())).floor();
    if !index.is_finite() || index < 1.0 || index > usize::MAX as f64 {
        return Ok(push_nil(lua_state) as usize);
    }
    let Some(getconnections) = global_function(lua_state, "getconnections") else {
        return Ok(push_nil(lua_state) as usize);
    };
    let Some(signal) = scratch.get(1) else { return Ok(push_nil(lua_state) as usize); };
    let _ = call_lua(lua_state, getconnections, &[signal])?;
    let Some(connections) = result_cell(lua_state, 0).filter(|cell| cell_tag(cell) == TAG_TABLE)
        else { return Ok(push_nil(lua_state) as usize); };
    match lookup_number_field(cell_address(&connections), index as usize) {
        Some((value, tag)) => Ok(push_one(lua_state, &cell_from(value, tag))),
        None => Ok(push_nil(lua_state) as usize),
    }
}

fn connection_enabled_api(lua_state: usize) -> Result<usize, usize> {
    let connection = connection_argument(lua_state,
        "isconnectionenabled expects a connection table")?;
    Ok(push_boolean(lua_state, field_boolean(connection, "Enabled")) as usize)
}

fn set_connection_enabled_api(lua_state: usize) -> Result<usize, usize> {
    let connection = connection_argument(lua_state,
        "setconnectionenabled expects a connection table")?;
    let Some(enabled) = argument_cell(lua_state, 2).filter(|cell| cell_tag(cell) == TAG_BOOLEAN)
        else { return Err(raise_text(lua_state, "setconnectionenabled expects a boolean")); };
    let method = if enabled[0] != 0 { "Enable" } else { "Disable" };
    call_table_method(lua_state, connection, method, &[])?;
    Ok(0)
}

fn lua_connection_api(lua_state: usize) -> Result<usize, usize> {
    let connection = connection_argument(lua_state, "isluaconnection expects a connection table")?;
    Ok(push_boolean(lua_state, field_boolean(connection, "LuaConnection")) as usize)
}

fn game_connection_api(lua_state: usize) -> Result<usize, usize> {
    let connection = connection_argument(lua_state,
        "isgamescriptconnection expects a connection table")?;
    Ok(push_boolean(lua_state, field_boolean(connection, "ForeignState")) as usize)
}

fn connection_thread_api(lua_state: usize) -> Result<usize, usize> {
    let connection = connection_argument(lua_state,
        "getconnectionthread expects a connection table")?;
    match field_cell(connection, "Thread") {
        Some(cell) => Ok(push_one(lua_state, &cell)),
        None => Ok(push_nil(lua_state) as usize),
    }
}

fn connection_function_api(lua_state: usize) -> Result<usize, usize> {
    let connection = connection_argument(lua_state,
        "getconnectionfunction expects a connection table")?;
    let raw = argument_cell(lua_state, 2).is_some_and(|cell| {
        let tag = cell_tag(&cell);
        tag != TAG_NIL && !(tag == TAG_BOOLEAN && cell[0] == 0)
    });
    let function = field_cell(connection, "Function").unwrap_or_else(nil_cell);
    if raw || cell_tag(&function) != TAG_NIL {
        return Ok(push_one(lua_state, &function));
    }
    Ok(push_nil(lua_state) as usize)
}

fn waiting_connection_api(lua_state: usize) -> Result<usize, usize> {
    let connection = connection_argument(lua_state,
        "iswaitingconnection expects a connection table")?;
    let thread = field_cell(connection, "Thread").filter(|cell| cell_tag(cell) == TAG_THREAD);
    let Some(thread) = thread else { return Ok(push_boolean(lua_state, false) as usize); };
    let Some(coroutine) = global_table(lua_state, "coroutine") else {
        return Ok(push_boolean(lua_state, false) as usize);
    };
    let Some(status) = table_field_function(coroutine, "status") else {
        return Ok(push_boolean(lua_state, false) as usize);
    };
    let count = call_lua(lua_state, status, &[thread])?;
    let suspended = count >= 1 && result_cell(lua_state, 0)
        .and_then(|cell| string_bytes(&cell)).as_deref() == Some("suspended");
    Ok(push_boolean(lua_state, suspended) as usize)
}

fn fire_connections_api(lua_state: usize, replicate: bool, defer: bool,
    validation: &str) -> Result<usize, usize> {
    let signal = argument_cell(lua_state, 1).unwrap_or_else(nil_cell);
    let Some(scratch) = Scratch::new(lua_state) else { return Ok(0); };
    if !scratch.put(1, &signal) { return Ok(0); }
    let Some(arguments) = pack_arguments(lua_state, 2) else { return Ok(0); };
    if !scratch.put(2, &table_cell(arguments)) { return Ok(0); }
    if !typeof_is(lua_state, &signal, "RBXScriptSignal")? {
        return Err(raise_text(lua_state, validation));
    }
    let values = unpack_arguments(arguments);
    if replicate {
        if let Some(can_replicate) = global_function(lua_state, "cansignalreplicate") {
            let count = call_lua(lua_state, can_replicate, &[signal])?;
            let accepted = count >= 1 && result_cell(lua_state, 0)
                .is_some_and(|cell| cell_tag(&cell) != TAG_NIL
                    && !(cell_tag(&cell) == TAG_BOOLEAN && cell[0] == 0));
            if accepted {
                if let Some(replicatesignal) = global_function(lua_state, "replicatesignal") {
                    let mut call_arguments = vec![signal];
                    call_arguments.extend(values.iter().copied());
                    let _ = call_lua(lua_state, replicatesignal, &call_arguments)?;
                }
                return Ok(0);
            }
        }
    }
    let Some(getconnections) = global_function(lua_state, "getconnections") else { return Ok(0); };
    let Some(signal) = scratch.get(1) else { return Ok(0); };
    let _ = call_lua(lua_state, getconnections, &[signal])?;
    let Some(connections) = result_cell(lua_state, 0).filter(|cell| cell_tag(cell) == TAG_TABLE)
        else { return Ok(0); };
    let connections = cell_address(&connections);
    let Some(task) = global_table(lua_state, "task") else { return Ok(0); };
    let Some(callback) = table_field_function(task, if defer { "defer" } else { "spawn" })
        else { return Ok(0); };
    for index in 1..=MAX_CONNECTIONS {
        let Some((connection, tag)) = lookup_number_field(connections, index) else { break; };
        if tag & TAG_MASK != TAG_TABLE { break; }
        let function = field_cell(connection, "Function");
        let Some(function) = function.filter(|cell| cell_tag(cell) == TAG_FUNCTION) else { continue; };
        let mut call_arguments = vec![function];
        call_arguments.extend(values.iter().copied());
        let _ = call_lua(lua_state, callback, &call_arguments)?;
    }
    Ok(0)
}

unsafe extern "sysv64" fn signal_forward_inner(lua_state: usize) -> usize {
    let _fs = FsRestore::new();
    let Some(closure) = current_closure(lua_state) else { return 0; };
    let Some(kind) = upvalue_number(closure, 0).and_then(kind_from_number) else { return 0; };
    let outcome = match kind {
        KIND_REPORT => report_signal_callback(lua_state),
        KIND_GUARD_API => guard_api(lua_state),
        KIND_GUARD_WRAPPER => guard_wrapper(lua_state, closure),
        KIND_EXECUTOR_CALLER => executor_caller(lua_state)
            .map(|value| if push_boolean(lua_state, value) == 1 { 1 } else { 0 }),
        KIND_CONNECTION => connection_method(lua_state, closure),
        KIND_GETCONNECTIONS => getconnections_full(lua_state),
        KIND_FIRESIGNAL => firesignal_full(lua_state),
        KIND_DEFERRED_SPAWN => deferred_spawn(lua_state, closure),
        KIND_GETCONNECTION => getconnection_api(lua_state),
        KIND_CONNECTION_ENABLED => connection_enabled_api(lua_state),
        KIND_SET_CONNECTION_ENABLED => set_connection_enabled_api(lua_state),
        KIND_LUA_CONNECTION => lua_connection_api(lua_state),
        KIND_GAME_CONNECTION => game_connection_api(lua_state),
        KIND_CONNECTION_THREAD => connection_thread_api(lua_state),
        KIND_CONNECTION_FUNCTION => connection_function_api(lua_state),
        KIND_WAITING_CONNECTION => waiting_connection_api(lua_state),
        KIND_CFIRESIGNAL => fire_connections_api(lua_state, true, false,
            "cfiresignal expects an RBXScriptSignal"),
        KIND_DEFERSIGNAL => fire_connections_api(lua_state, false, true,
            "defersignal expects an RBXScriptSignal"),
        KIND_NAMECALL_GUARD => namecall_guard(lua_state, closure),
        _ => Ok(0),
    };
    match outcome {
        Ok(count) => count,
        Err(address) => address,
    }
}

pub fn register() -> Result<(), String> {
    let snapshot = guest::exec::ready_snapshot()?;
    IMAGE_BASE.store(snapshot.image_base, Ordering::Relaxed);
    if let Some(globals) = read_ptr(snapshot.lua_state + LS_GLOBALS).filter(|&p| is_table_object(p)) {
        EXECUTOR_GLOBALS.store(globals, Ordering::Release);
    }
    // The wrapper captures task.spawn before the task proxy is installed, so
    // waiter dispatch must keep the raw spawn rather than the guarded proxy.
    if let Some(spawn) = global_table(snapshot.lua_state, "task")
        .and_then(|task| table_field_function(task, "spawn")) {
        RAW_TASK_SPAWN.store(spawn, Ordering::Release);
    }
    guest::exec::with_guest_fs(|| unsafe {
        let push: unsafe extern "sysv64" fn(usize, unsafe extern "sysv64" fn(usize) -> i32,
            *const c_char, i32, usize) = std::mem::transmute(snapshot.image_base + PUSH_CCLOSURE_RVA);
        let set: unsafe extern "sysv64" fn(usize, i32, *const c_char) =
            std::mem::transmute(snapshot.image_base + SET_FIELD_RVA);
        push(snapshot.lua_state, getconnections_raw,
            c"__synx_signal_connections_raw".as_ptr(), 0, 0);
        set(snapshot.lua_state, LUA_GLOBALSINDEX, c"__synx_signal_connections_raw".as_ptr());
        push(snapshot.lua_state, signal_layout_raw,
            c"__synx_signal_layout_raw".as_ptr(), 0, 0);
        set(snapshot.lua_state, LUA_GLOBALSINDEX, c"__synx_signal_layout_raw".as_ptr());
        push(snapshot.lua_state, setconnectionenabled_raw,
            c"__synx_signal_setenabled_raw".as_ptr(), 0, 0);
        set(snapshot.lua_state, LUA_GLOBALSINDEX, c"__synx_signal_setenabled_raw".as_ptr());
        push(snapshot.lua_state, setconnectionenabled_node_raw,
            c"__synx_signal_setenabled_node_raw".as_ptr(), 0, 0);
        set(snapshot.lua_state, LUA_GLOBALSINDEX, c"__synx_signal_setenabled_node_raw".as_ptr());
        push(snapshot.lua_state, detach_wait_raw,
            c"__synx_signal_detach_wait_raw".as_ptr(), 0, 0);
        set(snapshot.lua_state, LUA_GLOBALSINDEX, c"__synx_signal_detach_wait_raw".as_ptr());
        push(snapshot.lua_state, owner_actor_raw,
            c"__synx_signal_owner_actor_raw".as_ptr(), 0, 0);
        set(snapshot.lua_state, LUA_GLOBALSINDEX, c"__synx_signal_owner_actor_raw".as_ptr());
        push(snapshot.lua_state, install_signal_guard_native,
            c"__synx_signal_guard_install_raw".as_ptr(), 0, 0);
        set(snapshot.lua_state, LUA_GLOBALSINDEX, c"__synx_signal_guard_install_raw".as_ptr());
    });
    let lua_state = snapshot.lua_state;
    let image = snapshot.image_base;
    let keepalive = guest::exec::with_guest_fs(|| unsafe {
        type Create = unsafe extern "sysv64" fn(usize, i32, i32);
        let create: Create = std::mem::transmute(image + CREATE_TABLE_RVA);
        create(lua_state, 0, 0);
        read_ptr(lua_state + LS_TOP)
            .and_then(|top| top.checked_sub(TVALUE_STRIDE))
            .and_then(read_ptr)
    }).ok_or("signal keepalive table is unavailable")?;
    KEEPALIVE.store(keepalive, Ordering::Release);
    guest::exec::with_guest_fs(|| unsafe {
        let set: unsafe extern "sysv64" fn(usize, i32, *const c_char) =
            std::mem::transmute(image + SET_FIELD_RVA);
        set(lua_state, LUA_GLOBALSINDEX, c"__synx_signal_keepalive".as_ptr());
    });
    for (slot, name) in [(0usize, "guarded callback"), (1, "original callback"),
        (2, "connection node")] {
        let table = create_weak_key_table(image, lua_state)
            .ok_or_else(|| format!("signal {name} table is unavailable"))?;
        // Root it while the keepalive insert can still trigger a collection.
        if !append_cell(lua_state, &table_cell(table))
            || !keep_cell(lua_state, &table_cell(table)) {
            return Err(format!("signal {name} table could not be rooted"));
        }
        let _ = pop_cells(lua_state, 1);
        match slot {
            0 => GUARDED_CALLBACKS.store(table, Ordering::Release),
            1 => ORIGINAL_CALLBACKS.store(table, Ordering::Release),
            _ => CONNECTION_NODES.store(table, Ordering::Release),
        }
    }
    let top = read_ptr(lua_state + LS_TOP).ok_or("signal registration stack is unavailable")?;
    let report = build_closure(lua_state, c"signal callback report", KIND_REPORT, &[])
        .ok_or("signal callback report closure is unavailable")?;
    REPORT_CLOSURE.store(report, Ordering::Release);
    if !keep_closure(lua_state, report) { return Err("signal callback report could not be rooted".into()); }
    let _guard = build_closure(lua_state, c"guard_signal_callback", KIND_GUARD_API, &[])
        .ok_or("signal callback guard is unavailable")?;
    let _caller = build_closure(lua_state, c"executor_caller", KIND_EXECUTOR_CALLER, &[])
        .ok_or("signal executor caller is unavailable")?;
    let _connections = build_closure(lua_state, c"getconnections", KIND_GETCONNECTIONS, &[])
        .ok_or("signal getconnections is unavailable")?;
    let _firesignal = build_closure(lua_state, c"firesignal", KIND_FIRESIGNAL, &[])
        .ok_or("signal firesignal is unavailable")?;
    guest::exec::with_guest_fs(|| unsafe {
        let set: unsafe extern "sysv64" fn(usize, i32, *const c_char) =
            std::mem::transmute(image + SET_FIELD_RVA);
        set(lua_state, LUA_GLOBALSINDEX, c"firesignal".as_ptr());
        set(lua_state, LUA_GLOBALSINDEX, c"getconnections".as_ptr());
        set(lua_state, LUA_GLOBALSINDEX, c"__synx_signal_executor_caller_raw".as_ptr());
        set(lua_state, LUA_GLOBALSINDEX, c"__synx_signal_guard_callback_raw".as_ptr());
    });
    for (kind, names) in [
        (KIND_GETCONNECTION, &["getconnection", "get_connection"][..]),
        (KIND_CONNECTION_ENABLED, &["isconnectionenabled", "is_connection_enabled"]),
        (KIND_SET_CONNECTION_ENABLED, &["setconnectionenabled", "set_connection_enabled"]),
        (KIND_LUA_CONNECTION, &["isluaconnection", "is_lua_connection"]),
        (KIND_GAME_CONNECTION, &["isgamescriptconnection", "is_game_script_connection"]),
        (KIND_CONNECTION_THREAD, &["getconnectionthread", "get_connection_thread"]),
        (KIND_CONNECTION_FUNCTION, &["getconnectionfunction", "get_connection_function"]),
        (KIND_WAITING_CONNECTION, &["iswaitingconnection", "is_waiting_connection"]),
        (KIND_CFIRESIGNAL, &["cfiresignal", "c_fire_signal"]),
        (KIND_DEFERSIGNAL, &["defersignal"]),
    ] {
        let closure = build_closure(lua_state, c"signal extension", kind, &[])
            .ok_or("signal extension closure is unavailable")?;
        let _ = pop_cells(lua_state, 1);
        for name in names {
            if !publish_function(lua_state, name, closure) {
                return Err(format!("signal extension {name} could not be installed"));
            }
        }
    }
    let _ = write_ptr(lua_state + LS_TOP, top);
    Ok(())
}

            
           
                 
           
                                                   
                                                                                               
                                                                                                               
                                                                                                 
     
           
                                  
                                                                                                                                    
                                      
     
           
                                                   
                                                                         
                                                                                         
                                                                                      
                                                                          
                                                                  
                                                                                  
                                                                                                         
                                                                                              
                                                                                 
     
 

/// Signal, touch and prompt forwards.
///
/// Startup stage `signal_api`; the shared prelude state is in scope.
pub(crate) const PRELUDE_API_SOURCE: &str = r#"publish("getconnections", function(signal)
    return synx.native("getconnections", signal)
end)

publish("firesignal", function(signal, ...)
    if synx.has("firesignal") then
        return synx.native("firesignal", signal, ...)
    end


    local connections = getconnections(signal)
    local arguments = table.pack(...)
    for _, connection in ipairs(connections) do
        if type(connection) == "table" and connection.Enabled == true
            and connection.ForeignState == false and type(connection.Function) == "function" then
            task.spawn(connection.Function, table.unpack(arguments, 1, arguments.n))
        end
    end
end)

publish("replicatesignal", function(signal, ...)
    return synx.native("replicatesignal", signal, ...)
end)

publish("firetouchinterest", function(part, target, toggle)
    assert(type(toggle) == "boolean" or toggle == 0 or toggle == 1,
        "firetouchinterest toggle must be a boolean, 0, or 1")

    return synx.native("firetouchinterest", part, target, toggle)
end)

publish("fireproximityprompt", function(prompt)
    if typeof(prompt) ~= "Instance" or not prompt:IsA("ProximityPrompt") then
        error("fireproximityprompt expects a ProximityPrompt", 2)
    end
    return synx.native("fireproximityprompt", prompt)
end)"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn namecall_guard_only_wraps_connect_methods() {
        assert!(guarded_method(Some("Connect")));
        assert!(guarded_method(Some("Once")));
        assert!(guarded_method(Some("ConnectParallel")));
        assert!(!guarded_method(Some("Fire")));
        assert!(!guarded_method(Some("")));
        assert!(!guarded_method(None));
    }

    #[test]
    fn kind_decoding_rejects_non_numeric_upvalues() {
        for kind in [KIND_REPORT, KIND_GUARD_API, KIND_GUARD_WRAPPER, KIND_EXECUTOR_CALLER,
            KIND_CONNECTION, KIND_GETCONNECTIONS, KIND_FIRESIGNAL, KIND_DEFERRED_SPAWN] {
            assert_eq!(kind_from_number(kind as f64), Some(kind));
        }
        assert_eq!(kind_from_number(0.5), None);
        assert_eq!(kind_from_number(-1.0), None);
        assert_eq!(kind_from_number(f64::NAN), None);
        assert_eq!(kind_from_number(f64::INFINITY), None);
        assert_eq!(kind_from_number(f64::MAX), None);
    }

    #[test]
    fn cell_tags_ignore_variant_bits() {
        let tagged = cell_from(0x1234, TAG_NUMBER | 0x40);
        assert_eq!(cell_tag(&tagged), TAG_NUMBER);
        assert_eq!(cell_address(&tagged), 0x1234);
        assert_eq!(cell_tag(&nil_cell()), TAG_NIL);
        assert_eq!(cell_tag(&function_cell(7)), TAG_FUNCTION);
        assert_eq!(cell_tag(&table_cell(9)), TAG_TABLE);
    }

    #[test]
    fn callback_message_falls_back_exactly_like_the_lua_expression() {
        assert_eq!(callback_message(true, Some("boom")), "boom");
        assert_eq!(callback_message(true, None), "unknown error");
        assert_eq!(callback_message(false, Some("ignored")), "unknown error");
    }

    #[test]
    fn traceback_replacement_requires_a_nonempty_string() {
        assert_eq!(traceback_or_message("boom", Some("trace")), "trace");
        assert_eq!(traceback_or_message("boom", Some("")), "boom");
        assert_eq!(traceback_or_message("boom", None), "boom");
    }

    #[test]
    fn executor_caller_matches_the_lua_truth_test() {
        assert!(caller_is_executor(true, Some((TAG_BOOLEAN, true))));
        assert!(!caller_is_executor(true, Some((TAG_BOOLEAN, false))));
        assert!(!caller_is_executor(false, Some((TAG_BOOLEAN, true))));
        assert!(!caller_is_executor(true, Some((TAG_NUMBER, true))));
        assert!(!caller_is_executor(true, None));
    }

    #[test]
    fn connection_method_names_cover_the_wrapper_branches() {
        assert_eq!(method_name(METHOD_DISABLE), Some("Disable"));
        assert_eq!(method_name(METHOD_ENABLE), Some("Enable"));
        assert_eq!(method_name(METHOD_DISCONNECT), Some("Disconnect"));
        assert_eq!(method_name(METHOD_FIRE), Some("Fire"));
        assert_eq!(method_name(METHOD_DEFER), Some("Defer"));
        assert_eq!(method_name(0), None);
        assert_eq!(method_name(99), None);
    }

    #[test]
    fn guard_actions_match_the_cache_branches() {
        assert_eq!(guard_action(false, None), GuardAction::PassThrough);
        assert_eq!(guard_action(false, Some(9)), GuardAction::PassThrough);
        assert_eq!(guard_action(true, Some(9)), GuardAction::Reuse(9));
        assert_eq!(guard_action(true, None), GuardAction::Create);
    }

    #[test]
    fn firesignal_only_touches_local_enabled_connections() {
        assert!(local_connection(true, Some(false)));
        assert!(!local_connection(true, Some(true)));
        assert!(!local_connection(true, None));
        assert!(!local_connection(false, Some(false)));
    }

    #[test]
    fn truthiness_matches_lua() {
        assert!(!truthy(None));
        assert!(!truthy(Some(nil_cell())));
        assert!(!truthy(Some(cell_boolean(false))));
        assert!(truthy(Some(cell_boolean(true))));
        assert!(truthy(Some(cell_f64(0.0))));
        assert!(truthy(Some(cell_f64(f64::NAN))));
    }

    #[test]
    fn number_row_checks_match_lua_equality() {
        assert!(number_is(&cell_f64(1.0), 1.0));
        assert!(!number_is(&cell_f64(2.0), 1.0));
        assert!(!number_is(&cell_from(0, TAG_BOOLEAN), 1.0));
        assert!(number_nonzero(Some(&cell_f64(3.0))));
        assert!(!number_nonzero(Some(&cell_f64(0.0))));
        assert!(!number_nonzero(Some(&nil_cell())));
        assert!(!number_nonzero(None));
    }
}
/// Former `-- @wrapper signal.WRAPPER` block, now owned by this module.
pub(crate) const WRAPPER_SOURCE: &str = r#"-- getconnections, firesignal and the callback guard live in native::signal.
__synx_signal_guard_install_raw()"#;

#[cfg(test)]
mod wrapper_tests {
    use super::WRAPPER_SOURCE;

    #[test]
    fn wrapper_installs_the_native_namecall_guard() {
        let statements: Vec<&str> = WRAPPER_SOURCE.lines().map(str::trim)
            .filter(|line| !line.is_empty() && !line.starts_with("--")).collect();
        assert_eq!(statements, ["__synx_signal_guard_install_raw()"]);
        assert!(!WRAPPER_SOURCE.contains("hookmetamethod"),
            "the guard lives in native::signal, not in the staged source");
        crate::scripts::luau::compile(WRAPPER_SOURCE).expect("signal wrapper source compiles");
    }
}