                                                                            
                                                                           
                                                                               
   
                                                                          
                                                                                 
                                                                                  
                                                                                 
                                                                            
                                                                        

use std::{arch::asm, collections::{HashMap, HashSet}, ffi::c_char,
    sync::{Mutex, OnceLock, atomic::{AtomicU64, AtomicUsize, Ordering}}};
use guest::{Guest, abi::ThunkPage, layout::{INSTANCE_CLASS_DESCRIPTOR,
    INSTANCE_SELF_REF, LS_BASE, LS_GLOBAL, LS_TOP, TAG_BOOLEAN, TAG_NUMBER,
    TAG_TABLE, TVALUE_STRIDE}, memory::{plausible_ptr, read_ptr, read_raw,
    read_u8, read_u32, write_ptr, write_raw}};

const PRIMARY_OWNER: usize = 0x120;
const PRIMARY_STATE: usize = 0x128;
const SECONDARY_MAP: usize = 0x150;
const GLOBAL_REQUIRE_KEY: usize = 0xa8;
const MAX_CONTEXTS: usize = 4096;
const TAG_USERDATA: u32 = 8;
const TABLE_ARRAY_COUNT: usize = 0x08;
const TABLE_ARRAY_POINTER: usize = 0x18;
const MAX_BULK_ITEMS: usize = 500_000;
const BULK_CHUNK_ITEMS: usize = 1024;
const MAX_SCAN_SESSIONS: usize = 16;
const SET_TABLE_RVA: usize = 0x236_4756;
const PUSH_CCLOSURE_RVA: usize = 0x236_554f;
const SET_FIELD_RVA: usize = 0x236_4694;
const LUA_GLOBALSINDEX: i32 = -10002;

static IMAGE_BASE: AtomicUsize = AtomicUsize::new(0);
static GLOBAL_STATE: AtomicUsize = AtomicUsize::new(0);
static REQUIRE_CONTEXT: AtomicUsize = AtomicUsize::new(0);
static SESSION_GENERATION: AtomicU64 = AtomicU64::new(0);
static MODULE_DESCRIPTOR: AtomicUsize = AtomicUsize::new(0);
static SET_BRIDGE: Mutex<Option<(usize, ThunkPage, usize)>> = Mutex::new(None);
static SCANS: OnceLock<Mutex<HashMap<usize, ScanSession>>> = OnceLock::new();
fn scans() -> &'static Mutex<HashMap<usize, ScanSession>> {
    SCANS.get_or_init(|| Mutex::new(HashMap::new()))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ModuleState { NeverRequired, Uninitialized, Loading, Failed, Loaded }
impl ModuleState {
    fn label(self) -> &'static str {
        match self {
            Self::NeverRequired => "never_required", Self::Uninitialized => "uninitialized",
            Self::Loading => "loading", Self::Failed => "failed", Self::Loaded => "loaded",
        }
    }
}

fn state_at(address: usize) -> Result<ModuleState, &'static str> {
    match read_u8(address) {
        Some(0) => Ok(ModuleState::Uninitialized), Some(1) => Ok(ModuleState::Loading),
        Some(2) => Ok(ModuleState::Failed), Some(3) => Ok(ModuleState::Loaded),
        _ => Err("module require-state byte is invalid or unreadable"),
    }
}

fn module_state(module: usize, context: usize) -> Result<ModuleState, &'static str> {
    if !plausible_ptr(module) || !plausible_ptr(context) { return Err("invalid module or context"); }
    let owner = read_ptr(module + PRIMARY_OWNER).ok_or("module owner is unreadable")? & !7;
    if owner == 0 { return Ok(ModuleState::NeverRequired); }
    if owner == context { return state_at(module + PRIMARY_STATE); }
    if !plausible_ptr(owner) { return Err("module primary context is invalid"); }
    let map = read_ptr(module + SECONDARY_MAP).ok_or("module map is unreadable")? & !7;
    if map == 0 { return Ok(ModuleState::NeverRequired); }
    if !plausible_ptr(map) { return Err("module map is invalid"); }
    let count = read_ptr(map + 0x18).ok_or("module map count is unreadable")?;
    if count > MAX_CONTEXTS { return Err("module map exceeds supported bounds"); }
    let mut node = read_ptr(map + 0x10).ok_or("module map head is unreadable")?;
    let mut seen = HashSet::new();
    let mut seen_keys = HashSet::new();
    let mut found = None;
    while node != 0 {
        if !plausible_ptr(node) || seen.len() >= count || !seen.insert(node) {
            return Err("module map contains a cycle or inconsistent node count");
        }
        let key = read_ptr(node + 0x10).ok_or("module map key is unreadable")?;
        if !plausible_ptr(key) { return Err("module map context is invalid"); }
        if !seen_keys.insert(key) { return Err("module map contains duplicate contexts"); }
        if key == context {
            found = Some(state_at(node + 0x18)?);
        }
        node = read_ptr(node).ok_or("module map next node is unreadable")?;
    }
    if seen.len() != count { return Err("module map count does not match its nodes"); }
    Ok(found.unwrap_or(ModuleState::NeverRequired))
}

fn module_state_any_context(module: usize) -> Result<ModuleState, &'static str> {
    if !plausible_ptr(module) { return Err("invalid module or context"); }
    let owner = read_ptr(module + PRIMARY_OWNER).ok_or("module owner is unreadable")? & !7;
    if owner == 0 { return Ok(ModuleState::NeverRequired); }
    if !plausible_ptr(owner) { return Err("module primary context is invalid"); }
    let primary = state_at(module + PRIMARY_STATE)?;
    if primary == ModuleState::Loaded { return Ok(primary); }
    let map = read_ptr(module + SECONDARY_MAP).ok_or("module map is unreadable")? & !7;
    if map == 0 { return Ok(primary); }
    if !plausible_ptr(map) { return Err("module map is invalid"); }
    let count = read_ptr(map + 0x18).ok_or("module map count is unreadable")?;
    if count > MAX_CONTEXTS { return Err("module map exceeds supported bounds"); }
    let mut node = read_ptr(map + 0x10).ok_or("module map head is unreadable")?;
    let mut seen_nodes = HashSet::new();
    let mut seen_keys = HashSet::new();
    let mut found = primary;
    while node != 0 {
        if !plausible_ptr(node) || seen_nodes.len() >= count || !seen_nodes.insert(node) {
            return Err("module map contains a cycle or inconsistent node count");
        }
        let key = read_ptr(node + 0x10).ok_or("module map key is unreadable")?;
        if !plausible_ptr(key) { return Err("module map context is invalid"); }
        if !seen_keys.insert(key) { return Err("module map contains duplicate contexts"); }
        let state = state_at(node + 0x18)?;
        if state == ModuleState::Loaded { found = state; }
        node = read_ptr(node).ok_or("module map next node is unreadable")?;
    }
    if seen_nodes.len() != count { return Err("module map count does not match its nodes"); }
    Ok(found)
}

#[derive(Clone, Copy)]
struct InstanceUserdata { userdata: usize, instance: usize, descriptor: usize }

fn instance_userdata(cell: &[u8]) -> Option<InstanceUserdata> {
    if cell.len() != TVALUE_STRIDE || u32::from_le_bytes(cell[12..16].try_into().ok()?) != TAG_USERDATA {
        return None;
    }
    let userdata = usize::from_le_bytes(cell[..8].try_into().ok()?);
    if !plausible_ptr(userdata) || read_u8(userdata + 1)? != TAG_USERDATA as u8
        || read_u32(userdata + 4)? < 16 { return None; }
    let instance = read_ptr(userdata + 0x10).filter(|&p| plausible_ptr(p))?;
    let control = read_ptr(userdata + 0x18).filter(|&p| plausible_ptr(p))?;
    if control == 0 || read_ptr(instance + INSTANCE_SELF_REF) != Some(instance) { return None; }
    let descriptor = read_ptr(instance + INSTANCE_CLASS_DESCRIPTOR)
        .filter(|&p| plausible_ptr(p))?;
    Some(InstanceUserdata { userdata, instance, descriptor })
}

fn scan_module_slice(context: usize, descriptor: usize, values: &[u8],
    seen: &mut HashSet<usize>, any_context: bool) -> Result<Vec<usize>, String> {
    if !plausible_ptr(context) || !plausible_ptr(descriptor)
        || values.len() % TVALUE_STRIDE != 0
        || values.len() > BULK_CHUNK_ITEMS * TVALUE_STRIDE {
        return Err("invalid loaded-module scan slice".into());
    }
    let mut selected = Vec::new();
    for cell in values.chunks_exact(TVALUE_STRIDE) {
        let Some(candidate) = instance_userdata(cell) else { continue; };
        if candidate.descriptor != descriptor || !seen.insert(candidate.instance) { continue; }
        let state = if any_context { module_state_any_context(candidate.instance) }
            else { module_state(candidate.instance, context) };
        if state.map_err(str::to_string)? == ModuleState::Loaded {
            selected.push(candidate.userdata);
        }
    }
    Ok(selected)
}

#[derive(Clone, Copy)]
struct TableArray { slot: usize, table: usize, array: usize, capacity: usize }

fn argument(lua_state: usize, index: usize) -> Option<(usize, u32)> {
    if index == 0 { return None; }
    let base = read_ptr(lua_state + LS_BASE).filter(|&p| plausible_ptr(p))?;
    let top = read_ptr(lua_state + LS_TOP)?;
    let slot = base.checked_add((index - 1).checked_mul(TVALUE_STRIDE)?)?;
    if top < slot + TVALUE_STRIDE { return None; }
    Some((slot, read_u32(slot + 12)?))
}

fn argument_count(lua_state: usize) -> Option<usize> {
    let base = read_ptr(lua_state + LS_BASE).filter(|&p| plausible_ptr(p))?;
    let top = read_ptr(lua_state + LS_TOP)?;
    (top >= base && (top - base) % TVALUE_STRIDE == 0)
        .then_some((top - base) / TVALUE_STRIDE)
}

fn table_arg(lua_state: usize, index: usize) -> Option<TableArray> {
    let (slot, tag) = argument(lua_state, index)?;
    if tag != TAG_TABLE { return None; }
    let table = read_ptr(slot).filter(|&p| plausible_ptr(p))?;
    if read_u8(table + 1)? != TAG_TABLE as u8 { return None; }
    let capacity = read_u32(table + TABLE_ARRAY_COUNT)? as usize;
    if capacity > MAX_BULK_ITEMS { return None; }
    let array = read_ptr(table + TABLE_ARRAY_POINTER)?;
    if capacity > 0 && !plausible_ptr(array) { return None; }
    Some(TableArray { slot, table, array, capacity })
}

fn number_arg(lua_state: usize, index: usize) -> Option<f64> {
    let (slot, tag) = argument(lua_state, index)?;
    if tag != TAG_NUMBER { return None; }
    Some(f64::from_bits(read_ptr(slot)? as u64))
}

fn boolean_arg(lua_state: usize, index: usize) -> Option<bool> {
    let (slot, tag) = argument(lua_state, index)?;
    (tag == TAG_BOOLEAN).then(|| read_u8(slot).map(|byte| byte != 0))?
}

fn bounded_numbers(source: TableArray, output: TableArray,
    start: f64, count: f64, length: f64) -> Option<(usize, usize, usize)> {
    if !start.is_finite() || !count.is_finite() || !length.is_finite()
        || start.fract() != 0.0 || count.fract() != 0.0 || length.fract() != 0.0
        || length < 1.0 || length > MAX_BULK_ITEMS as f64
        || length > source.capacity as f64 || length > output.capacity as f64
        || start < 1.0 || start > length || count < 0.0 || count > length {
        return None;
    }
    Some((start as usize, count as usize, length as usize))
}

struct ScanSession {
    source: usize, next_index: usize, output_count: usize,
    generation: u64, any_context: bool, seen: HashSet<usize>,
}

struct FsRestore(usize);
impl FsRestore {
    fn new() -> Self {
        let mut base: usize;
        unsafe { asm!("rdfsbase {}", out(reg) base, options(nostack, preserves_flags)); }
        if base == 0 { base = elixir_win::guard::expected_guest_fs(); }
        Self(base)
    }
}
impl Drop for FsRestore {
    fn drop(&mut self) { unsafe { asm!("wrfsbase {}", in(reg) self.0, options(nostack, preserves_flags)); } }
}

fn query(lua_state: usize) -> Result<ModuleState, &'static str> {
    let base = read_ptr(lua_state + LS_BASE).ok_or("Lua stack is unreadable")?;
    let top = read_ptr(lua_state + LS_TOP).ok_or("Lua stack is unreadable")?;
    if top < base + TVALUE_STRIDE || read_u32(base + 12) != Some(TAG_USERDATA) {
        return Err("expected a ModuleScript");
    }
    let userdata = read_ptr(base).filter(|&p| plausible_ptr(p)).ok_or("invalid userdata")?;
    if read_u8(userdata + 1) != Some(TAG_USERDATA as u8)
        || read_u32(userdata + 4).is_none_or(|length| length < 8) { return Err("invalid Instance userdata"); }
    let module = read_ptr(userdata + 0x10).filter(|&p| plausible_ptr(p)).ok_or("invalid Instance pointer")?;
    let guest = guest::Guest::new();
    let mut class = String::new();
    if !guest.is_instance(module) || !guest.class_name(module, &mut class) || class != "ModuleScript" {
        return Err("expected a ModuleScript");
    }
    let global = read_ptr(lua_state + LS_GLOBAL).filter(|&p| plausible_ptr(p)).ok_or("missing VM global state")?;
    let key = read_ptr(global + GLOBAL_REQUIRE_KEY).filter(|&p| plausible_ptr(p)).ok_or("missing require context")?;
    if read_ptr(key + LS_GLOBAL) != Some(global) { return Err("require context belongs to another VM"); }
    module_state(module, key)
}

unsafe extern "sysv64" fn module_loaded_raw(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let result = query(lua_state);
    let Some(top) = read_ptr(lua_state + LS_TOP) else { return 0; };
    let mut cell = [0u8; TVALUE_STRIDE];
    let reason = match result {
        Ok(state) => {
            cell[..8].copy_from_slice(&u64::from(state == ModuleState::Loaded).to_le_bytes());
            cell[12..].copy_from_slice(&1u32.to_le_bytes());
            state.label()
        }
        Err(reason) => reason,
    };
    if !write_raw(top, &cell) || !write_ptr(lua_state + LS_TOP, top + TVALUE_STRIDE) { return 0; }
    if crate::native::fs::push_bytes(lua_state, reason.as_bytes()) == 1 { 2 } else { 1 }
}

                                                                              
pub fn register_candidate() -> Result<(), String> {
    let snapshot = guest::exec::ready_snapshot()?;
    guest::exec::with_guest_fs(|| unsafe {
        let push: unsafe extern "sysv64" fn(usize, unsafe extern "sysv64" fn(usize) -> i32, *const c_char, i32, usize) =
            std::mem::transmute(snapshot.image_base + 0x236_554f);
        let set: unsafe extern "sysv64" fn(usize, i32, *const c_char) =
            std::mem::transmute(snapshot.image_base + 0x236_4694);
        push(snapshot.lua_state, module_loaded_raw, c"__elixir_module_loaded_candidate_raw".as_ptr(), 0, 0);
        set(snapshot.lua_state, -10002, c"__elixir_module_loaded_candidate_raw".as_ptr());
    });
    Ok(())
}

fn set_table_bridge(image: usize) -> Result<usize, String> {
    let mut owner = SET_BRIDGE.lock().unwrap_or_else(|poison| poison.into_inner());
    if let Some((old_image, _, bridge)) = owner.as_ref() {
        if *old_image == image { return Ok(*bridge); }
    }
    let mut page = ThunkPage::new().ok_or("could not allocate loaded-module ABI bridge")?;
    let bridge = page.bridge4(image + SET_TABLE_RVA)
        .ok_or("could not emit loaded-module table ABI bridge")?;
    *owner = Some((image, page, bridge));
    Ok(bridge)
}

fn push_cell(lua_state: usize, value: u64, tag: u32) -> bool {
    let Some(top) = read_ptr(lua_state + LS_TOP).filter(|&p| plausible_ptr(p)) else { return false; };
    let mut cell = [0u8; TVALUE_STRIDE];
    cell[..8].copy_from_slice(&value.to_le_bytes());
    cell[12..16].copy_from_slice(&tag.to_le_bytes());
    write_raw(top, &cell) && write_ptr(lua_state + LS_TOP, top + TVALUE_STRIDE)
}

fn push_error(lua_state: usize, reason: &str) -> i32 {
    if !push_cell(lua_state, 0, 0) { return 0; }
    if crate::native::fs::push_bytes(lua_state, reason.as_bytes()) == 1 { 2 } else { 1 }
}

fn write_table_entry(lua_state: usize, output_slot: usize,
    index: usize, userdata: usize, bridge: usize) -> Result<(), String> {
    let mut key = [0u8; TVALUE_STRIDE];
    let mut value = [0u8; TVALUE_STRIDE];
    key[..8].copy_from_slice(&(index as f64).to_bits().to_le_bytes());
    key[12..16].copy_from_slice(&TAG_NUMBER.to_le_bytes());
    value[..8].copy_from_slice(&userdata.to_le_bytes());
    value[12..16].copy_from_slice(&TAG_USERDATA.to_le_bytes());
    let set: unsafe extern "system" fn(usize, usize, *const u8, *const u8) =
        unsafe { std::mem::transmute(bridge) };
    let outcome: Result<(), u32> = guest::exec::with_guest_fs(||
        elixir_win::guard::guarded(|| {
            unsafe { set(lua_state, output_slot, key.as_ptr(), value.as_ptr()); }
            Ok(())
        }, Err));
    outcome.map_err(|_| "loaded-module table write failed".into())
}

fn descriptor_from_slice(image: usize, values: &[u8]) -> usize {
    let cached = MODULE_DESCRIPTOR.load(Ordering::Acquire);
    if cached != 0 { return cached; }
    let mut guest = Guest::new();
    if !guest.attach_at(image) { return 0; }
    let mut checked = HashSet::new();
    for cell in values.chunks_exact(TVALUE_STRIDE) {
        let Some(candidate) = instance_userdata(cell) else { continue; };
        if !checked.insert(candidate.descriptor) { continue; }
        let mut class = String::new();
        if guest.class_name(candidate.instance, &mut class) && class == "ModuleScript" {
            MODULE_DESCRIPTOR.store(candidate.descriptor, Ordering::Release);
            return candidate.descriptor;
        }
    }
    0
}

fn bulk(lua_state: usize) -> Result<usize, String> {
    let image = IMAGE_BASE.load(Ordering::Acquire);
    let global = GLOBAL_STATE.load(Ordering::Acquire);
    let context = REQUIRE_CONTEXT.load(Ordering::Acquire);
    let generation = SESSION_GENERATION.load(Ordering::Acquire);
    if image == 0 || global == 0 || context == 0 || generation == 0
        || argument_count(lua_state) != Some(6)
        || read_ptr(lua_state + LS_GLOBAL) != Some(global) {
        return Err("loaded-module VM or arguments are invalid".into());
    }
    let source = table_arg(lua_state, 1)
        .ok_or("loaded-module table bounds are invalid")?;
    let output = table_arg(lua_state, 2)
        .ok_or("loaded-module table bounds are invalid")?;
    let start = number_arg(lua_state, 3)
        .ok_or("loaded-module table bounds are invalid")?;
    let count = number_arg(lua_state, 4)
        .ok_or("loaded-module table bounds are invalid")?;
    let length = number_arg(lua_state, 5)
        .ok_or("loaded-module table bounds are invalid")?;
    let any_context = boolean_arg(lua_state, 6)
        .ok_or("loaded-module table bounds are invalid")?;
    let (start, prior_count, length) = bounded_numbers(source, output,
        start, count, length).ok_or("loaded-module table bounds are invalid")?;
    let items = BULK_CHUNK_ITEMS.min(length - start + 1);
    let address = source.array.checked_add((start - 1).checked_mul(TVALUE_STRIDE)
        .ok_or("loaded-module source array is invalid")?)
        .ok_or("loaded-module source array is invalid")?;
    let mut values = vec![0u8; items * TVALUE_STRIDE];
    if !read_raw(address, &mut values) {
        return Err("loaded-module source array is unreadable".into());
    }
    let mut scans = scans().lock().unwrap_or_else(|poison| poison.into_inner());
    if start == 1 {
        if scans.len() >= MAX_SCAN_SESSIONS {
            if let Some(oldest) = scans.keys().next().copied() { scans.remove(&oldest); }
        }
        scans.remove(&output.table);
        scans.insert(output.table, ScanSession { source: source.table,
            next_index: 1, output_count: 0, generation, any_context,
            seen: HashSet::new() });
    }
    let current = scans.get_mut(&output.table)
        .ok_or("loaded-module scan cursor is invalid")?;
    if current.source != source.table || current.generation != generation
        || current.any_context != any_context || current.next_index != start
        || current.output_count != prior_count {
        scans.remove(&output.table);
        return Err("loaded-module scan cursor is invalid".into());
    }
    let descriptor = descriptor_from_slice(image, &values);
    if descriptor != 0 {
        let selected = match scan_module_slice(context, descriptor, &values,
            &mut current.seen, any_context) {
            Ok(selected) => selected,
            Err(error) => {
                scans.remove(&output.table);
                return Err(error);
            }
        };
        let bridge = SET_BRIDGE.lock().unwrap_or_else(|poison| poison.into_inner())
            .as_ref().map(|(_, _, bridge)| *bridge)
            .ok_or("loaded-module table bridge is unavailable")?;
        for userdata in selected {
            current.output_count += 1;
            if current.output_count > output.capacity {
                scans.remove(&output.table);
                return Err("loaded-module result exceeds table capacity".into());
            }
            if let Err(error) = write_table_entry(lua_state, output.slot,
                current.output_count, userdata, bridge) {
                scans.remove(&output.table);
                return Err(error);
            }
        }
    }
    current.next_index = start + items;
    let total = current.output_count;
    if current.next_index > length { scans.remove(&output.table); }
    Ok(total)
}

unsafe extern "sysv64" fn bulk_raw(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    match std::panic::catch_unwind(|| bulk(lua_state)) {
        Ok(Ok(count)) => if push_cell(lua_state, (count as f64).to_bits(), TAG_NUMBER) { 1 } else { 0 },
        Ok(Err(error)) => push_error(lua_state, &error),
        Err(_) => push_error(lua_state, "loaded-module native scan failed"),
    }
}

                                                                              
pub fn register() -> Result<(), String> {
    register_candidate()?;
    let snapshot = guest::exec::ready_snapshot()?;
    let global = read_ptr(snapshot.lua_state + LS_GLOBAL)
        .filter(|&p| plausible_ptr(p)).ok_or("loaded-module VM global is unavailable")?;
    let context = read_ptr(global + GLOBAL_REQUIRE_KEY)
        .filter(|&p| plausible_ptr(p)).ok_or("loaded-module require context is unavailable")?;
    if read_ptr(context + LS_GLOBAL) != Some(global) {
        return Err("loaded-module require context belongs to another VM".into());
    }
    let _bridge = set_table_bridge(snapshot.image_base)?;
    IMAGE_BASE.store(snapshot.image_base, Ordering::Release);
    GLOBAL_STATE.store(global, Ordering::Release);
    REQUIRE_CONTEXT.store(context, Ordering::Release);
    SESSION_GENERATION.store(snapshot.data_model_generation, Ordering::Release);
    MODULE_DESCRIPTOR.store(0, Ordering::Release);
    scans().lock().unwrap_or_else(|poison| poison.into_inner()).clear();
    guest::exec::with_guest_fs(|| unsafe {
        let push: unsafe extern "sysv64" fn(usize,
            unsafe extern "sysv64" fn(usize) -> i32, *const c_char, i32, usize) =
            std::mem::transmute(snapshot.image_base + PUSH_CCLOSURE_RVA);
        let set: unsafe extern "sysv64" fn(usize, i32, *const c_char) =
            std::mem::transmute(snapshot.image_base + SET_FIELD_RVA);
        push(snapshot.lua_state, bulk_raw,
            c"__elixir_getloadedmodules_bulk_raw".as_ptr(), 0, 0);
        set(snapshot.lua_state, LUA_GLOBALSINDEX,
            c"__elixir_getloadedmodules_bulk_raw".as_ptr());
    });
    Ok(())
}

            
           
                 
                                                            
                                                                         
     
           
                                                                   
                                 
                                            
                                      
                                               
                                                                               
                                                 
                                                                                             
                                                                                       
                                          
                                                                 
         
                                    
                                                     
     
           
                                                               
                                  
                                                 
                                     
                                      
                                
                                 
                                                     
                                                                   
                                      
                   
                                 
                    
                                         
                                                                                             
                                                
                                                                                                            
                                       
                                                                          
                    
                   
                                                                          
                                         
                                                                          
     

           
                                                             
                                  
                                                  
                                       
                                      
                                
                                 
                                                      
                                  
                                                                                              
                                                                                                     
                                                                   
                                      
                   
                                  
                                                                                                                
                          
                                                                                       
                                                                                                  
         
     

           
                                                    
                                  
                                                 
                                     
                                      
                                
                                       
                                                     
                                                               
                                       
                   
                                               
                                                                         
                                                                                                                   
     

           
                                                        
                                  
                                               
                                  
                                      
                                
                                 
                                                   
                                  
                                                                                                
                                                                   
                                      
                   
                                
                    
                                                                                                
                                                                                           
                    
                                                                                                
                                       
                                                                             
     

           
                                                           
                                  
                                             
                                     
                                      
                                         
                                                  
                                                        
                                                                                               
                                                    
                                                               
         
                                                 
                                  
                                            
                                                                                                   
                                            
                                                                
                                       
                                    
         
                                                 
                                                             
                                                                                      
                                                                                  
                                                                      
         
                                      
                                                                               
                                       
                                                                                
                                       
                                                               
                                   
                                  
                                                                               
                                        
     

           
                                                                 
                                                                             
                                                                                    
                                                                                      
                                       
                                               
                                                
                                                    
           
                                                                                   
         
     
 
