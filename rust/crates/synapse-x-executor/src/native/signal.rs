                                                                          
                                                                             
                             
use std::{arch::asm, collections::{HashMap, HashSet}, ffi::c_char,
    sync::atomic::{AtomicUsize, Ordering}};

use guest::{layout::{LS_BASE, LS_GLOBAL, LS_STACK_LAST, LS_TOP, TAG_BOOLEAN, TAG_NIL,
    TAG_NUMBER, TAG_TABLE, TVALUE_STRIDE}, memory::{plausible_ptr, read_ptr, read_raw,
    read_u8, read_u32, write_ptr, write_raw}, Guest};

const PUSH_CCLOSURE_RVA: usize = 0x236_554f;
const SET_FIELD_RVA: usize = 0x236_4694;
const CREATE_TABLE_RVA: usize = 0x236_5184;
const SET_TABLE_RVA: usize = 0x236_4756;
const LUA_GLOBALSINDEX: i32 = -10002;
const TAG_USERDATA: u32 = 8;
const MAX_CONNECTIONS: usize = 256;
const WAIT_SLOT_VTABLE_RVA: usize = 0x704_0c08;
const NODE_UNLINK_RVA: usize = 0x214_53d4;
const MAX_REGISTRY_REF: u32 = 0x100_0000;
static IMAGE_BASE: AtomicUsize = AtomicUsize::new(0);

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

pub fn register() -> Result<(), String> {
    let snapshot = guest::exec::ready_snapshot()?;
    IMAGE_BASE.store(snapshot.image_base, Ordering::Relaxed);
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
    });
    Ok(())
}

            
           
                 
           
                                                   
                                                                                               
                                                                                                               
                                                                                                 
     
           
                                  
                                                                                                                                    
                                      
     
           
                                                   
                                                                         
                                                                                         
                                                                                      
                                                                          
                                                                  
                                                                                  
                                                                                                         
                                                                                              
                                                                                 
     
 
