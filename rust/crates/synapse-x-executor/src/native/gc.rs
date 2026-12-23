                                                                       

use std::arch::asm;
use std::collections::HashSet;
use std::ffi::c_char;
use std::sync::atomic::{AtomicUsize, Ordering};

use guest::layout::{LS_BASE, LS_GLOBAL, LS_STACK, LS_TOP, TAG_BOOLEAN, TAG_FUNCTION, TAG_TABLE,
    TAG_THREAD, TVALUE_STRIDE};
use guest::memory::{plausible_ptr, read_ptr, read_raw, read_u32, read_u8, write_ptr};

const GC_PAGES: usize = 0x330;
const CURRENT_WHITE: usize = 0x2a;
const CREATE_TABLE_RVA: usize = 0x236_5184;
const SET_TABLE_RVA: usize = 0x236_4756;
const PUSH_VALUE_RVA: usize = 0x236_45cc;
const PUSH_CCLOSURE_RVA: usize = 0x236_554f;
const SET_FIELD_RVA: usize = 0x236_4694;
const LUA_GLOBALSINDEX: i32 = -10002;
const LUA_REGISTRYINDEX: i32 = -10000;
const TAG_USERDATA: u8 = 8;
const MAX_PAGES: usize = 8192;
const MAX_OBJECTS: usize = 2_000_000;
// Large strings/userdata get dedicated pages; scan only object headers there.
const MAX_PAGE_BYTES: usize = 512 * 1024 * 1024;
const MAX_FULL_PAGE_BYTES: usize = 65536;
const MAX_ENUMERATION_ATTEMPTS: usize = 3;
static IMAGE_BASE: AtomicUsize = AtomicUsize::new(0);
static FAILURE_LOGS: AtomicUsize = AtomicUsize::new(0);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WalkFailure {
    White, PageList, PagePointer, PageCycle, PageHeader, PageLink,
    PageLayout, PageBlocks, PageOccupancy, TooManyObjects,
    VisitorRejected, WhiteChanged,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PushFailure {
    Global, Stack, Top, RestoreTop, Count(WalkFailure),
    Capacity, Create, ResultSlot, Fill(WalkFailure), FillCapacity,
    FillResultSlot, FillSet,
}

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

fn selected(tag: u8, tables: bool) -> bool {
    matches!(tag, 7..=10) || (tables && tag == TAG_TABLE as u8)
}

fn live(marked: u8, white: u8) -> bool {
    marked & 0x0b != ((white ^ 3) & 3)
}

fn walk(global: usize, tables: bool, mut visit: impl FnMut(usize, u8) -> bool) -> Result<usize, WalkFailure> {
    let white = read_u8(global + CURRENT_WHITE).ok_or(WalkFailure::White)? & 3;
    let mut page = read_ptr(global + GC_PAGES).ok_or(WalkFailure::PageList)?;
    let mut prior = 0usize;
    let mut seen = HashSet::new();
    let mut total = 0usize;
    while page != 0 {
        if !plausible_ptr(page) { return Err(WalkFailure::PagePointer); }
        if seen.len() >= MAX_PAGES { return Err(WalkFailure::PageCycle); }
        if !seen.insert(page) { return Err(WalkFailure::PageCycle); }
        let mut header = [0u8; 0x40];
        if !read_raw(page, &mut header) { return Err(WalkFailure::PageHeader); }
        let ptr = |offset: usize| usize::from_le_bytes(header[offset..offset + 8].try_into().unwrap());
        let u32_at = |offset: usize| u32::from_le_bytes(header[offset..offset + 4].try_into().unwrap()) as usize;
        if ptr(0) != prior { return Err(WalkFailure::PageLink); }
        let size = u32_at(0x20);
        let block = u32_at(0x24);
        let free_next = i32::from_le_bytes(header[0x30..0x34].try_into().unwrap()) as isize;
        let busy = u32_at(0x34);
        if !(0x40..=MAX_PAGE_BYTES).contains(&size) || !(16..=size - 0x40).contains(&block)
            || free_next < -(block as isize) || free_next as usize > size && free_next >= 0 {
            return Err(WalkFailure::PageLayout);
        }
        let count = (size - 0x40) / block;
        let first = ((free_next + block as isize) / block as isize) as usize;
        if first > count || busy > count - first { return Err(WalkFailure::PageLayout); }
        if count > MAX_OBJECTS { return Err(WalkFailure::TooManyObjects); }
        let blocks = if size <= MAX_FULL_PAGE_BYTES {
            let mut bytes = vec![0u8; count * block];
            if !read_raw(page + 0x40, &mut bytes) { return Err(WalkFailure::PageBlocks); }
            Some(bytes)
        } else { None };
        let mut occupied = 0usize;
        for index in first..count {
            let offset = index * block;
            let object = page.checked_add(0x40).and_then(|p| p.checked_add(offset))
                .filter(|&p| plausible_ptr(p)).ok_or(WalkFailure::PagePointer)?;
            let mut object_header = [0u8; 3];
            if let Some(blocks) = blocks.as_ref() {
                object_header.copy_from_slice(&blocks[offset..offset + 3]);
            } else if !read_raw(object, &mut object_header) {
                return Err(WalkFailure::PageBlocks);
            }
            let [_, tag, marked] = object_header;
            if tag == 0 { continue; }
            occupied += 1;
            if selected(tag, tables) && live(marked, white) {
                total += 1;
                if total > MAX_OBJECTS { return Err(WalkFailure::TooManyObjects); }
                if !visit(object, tag) { return Err(WalkFailure::VisitorRejected); }
            }
        }
        if occupied != busy { return Err(WalkFailure::PageOccupancy); }
        prior = page;
        page = ptr(8);
    }
                                                            
    if read_u8(global + CURRENT_WHITE).ok_or(WalkFailure::White)? & 3 != white {
        return Err(WalkFailure::WhiteChanged);
    }
    Ok(total)
}

pub(crate) fn visit_objects(global: usize, visit: impl FnMut(usize, u8) -> bool) -> Result<(), String> {
    walk(global, false, visit).map(|_| ()).map_err(|reason| format!("GC object walk: {reason:?}"))
}

/// Snapshots the selected GC objects in walk order. The returned pointers are
/// only valid while the caller keeps them reachable (a rooted Lua table).
pub(crate) fn snapshot_objects(lua_state: usize, tables: bool) -> Result<Vec<(usize, u8)>, String> {
    let global = read_ptr(lua_state + LS_GLOBAL).filter(|&p| plausible_ptr(p))
        .ok_or_else(|| "GC global state is unavailable".to_string())?;
    let mut values = Vec::new();
    walk(global, tables, |object, tag| { values.push((object, tag)); true })
        .map_err(|reason| format!("GC object walk: {reason:?}"))?;
    Ok(values)
}

unsafe extern "sysv64" fn getgc(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let Some(base) = read_ptr(lua_state + LS_BASE) else { return 0; };
    let Some(top_before) = read_ptr(lua_state + LS_TOP) else { return 0; };
    let tables = top_before >= base + TVALUE_STRIDE
        && read_u32(base + 12) == Some(TAG_BOOLEAN)
        && read_u8(base) == Some(1);
    push_matching(lua_state, tables, |_, _| true)
}

                                                                               
                                                                  
pub(crate) fn push_matching(lua_state: usize, tables: bool, matches: impl Fn(usize, u8) -> bool) -> i32 {
    let image = IMAGE_BASE.load(Ordering::Relaxed);
    if image == 0 { return 0; }
    type Create = unsafe extern "sysv64" fn(usize, i32, i32);
    type Set = unsafe extern "sysv64" fn(usize, *const u8, *const u8, *const u8);
    let create: Create = unsafe { std::mem::transmute(image + CREATE_TABLE_RVA) };
    let set: Set = unsafe { std::mem::transmute(image + SET_TABLE_RVA) };
    let (status, failures) = push_matching_with_diagnostics(lua_state, tables, matches, |capacity| {
        guest::exec::with_guest_fs(|| unsafe { create(lua_state, capacity as i32, 0); });
        true
    }, |slot, index, object, tag| {
        let mut key = [0u8; TVALUE_STRIDE];
        key[..8].copy_from_slice(&(index as f64).to_bits().to_le_bytes());
        key[12..16].copy_from_slice(&3u32.to_le_bytes());
        let mut value = [0u8; TVALUE_STRIDE];
        value[..8].copy_from_slice(&object.to_le_bytes());
        value[12..16].copy_from_slice(&(tag as u32).to_le_bytes());
        guest::exec::with_guest_fs(|| unsafe { set(lua_state, slot as *const u8, key.as_ptr(), value.as_ptr()); });
        true
    });
    if status == 0 && FAILURE_LOGS.fetch_add(1, Ordering::Relaxed) < 16 {
        crate::logging::trace::warn(&format!("native GC enumeration failed (tables={tables}): {failures:?}"));
    }
    status
}

fn stack_slot(lua_state: usize, offset: usize) -> Option<usize> {
    read_ptr(lua_state + LS_STACK).filter(|&p| plausible_ptr(p))?.checked_add(offset)
        .filter(|&p| plausible_ptr(p))
}

fn restore_result_slot(lua_state: usize, offset: usize) -> bool {
    stack_slot(lua_state, offset).is_some_and(|slot| write_ptr(lua_state + LS_TOP, slot))
}

fn result_slot(lua_state: usize, offset: usize) -> Option<usize> {
    let slot = stack_slot(lua_state, offset)?;
    (read_ptr(lua_state + LS_TOP) == slot.checked_add(TVALUE_STRIDE)
        && read_u32(slot + 12) == Some(TAG_TABLE)).then_some(slot)
}

                                                                            
                                                                             
                                                                          
            
                                                                                          
                                      
                                                              
                                                                             
 

fn push_matching_with_diagnostics(lua_state: usize, tables: bool, matches: impl Fn(usize, u8) -> bool,
    mut create: impl FnMut(usize) -> bool,
    mut set: impl FnMut(usize, usize, usize, u8) -> bool) -> (i32, Vec<PushFailure>) {
    let mut failures = Vec::with_capacity(MAX_ENUMERATION_ATTEMPTS);
    let Some(global) = read_ptr(lua_state + LS_GLOBAL).filter(|&p| plausible_ptr(p))
        else { return (0, vec![PushFailure::Global]); };
    let Some(stack) = read_ptr(lua_state + LS_STACK).filter(|&p| plausible_ptr(p))
        else { return (0, vec![PushFailure::Stack]); };
    let Some(offset) = read_ptr(lua_state + LS_TOP).and_then(|top| top.checked_sub(stack))
        .filter(|offset| offset % TVALUE_STRIDE == 0) else { return (0, vec![PushFailure::Top]); };
    for _ in 0..MAX_ENUMERATION_ATTEMPTS {
        if !restore_result_slot(lua_state, offset) {
            failures.push(PushFailure::RestoreTop);
            return (0, failures);
        }
        let mut count = 0usize;
        if let Err(reason) = walk(global, tables, |object, tag| {
            if matches(object, tag) { count += 1; }
            true
        }) {
            failures.push(PushFailure::Count(reason));
            continue;
        }
        if count >= i32::MAX as usize || !create(count + 1) {
            let _ = restore_result_slot(lua_state, offset);
            failures.push(if count >= i32::MAX as usize {
                PushFailure::Capacity
            } else { PushFailure::Create });
            return (0, failures);
        }
        if result_slot(lua_state, offset).is_none() {
            let _ = restore_result_slot(lua_state, offset);
            failures.push(PushFailure::ResultSlot);
            return (0, failures);
        }
        let mut index = 0usize;
        let mut fill_failure = None;
        let result = walk(global, tables, |object, tag| {
            if !matches(object, tag) { return true; }
            index += 1;
            if index > count + 1 {
                fill_failure = Some(PushFailure::FillCapacity);
                return false;
            }
            let Some(slot) = result_slot(lua_state, offset) else {
                fill_failure = Some(PushFailure::FillResultSlot);
                return false;
            };
            if !set(slot, index, object, tag) {
                fill_failure = Some(PushFailure::FillSet);
                return false;
            }
            true
        });
        match result {
            Ok(_) => return (1, failures),
            Err(reason) => failures.push(fill_failure.unwrap_or(PushFailure::Fill(reason))),
        }
    }
    let _ = restore_result_slot(lua_state, offset);
    (0, failures)
}

pub(crate) unsafe extern "sysv64" fn getreg(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let image = IMAGE_BASE.load(Ordering::Relaxed);
    if image == 0 { return 0; }
    let Some(top_before) = read_ptr(lua_state + LS_TOP) else { return 0; };
    let push: unsafe extern "sysv64" fn(usize, i32) =
        unsafe { std::mem::transmute(image + PUSH_VALUE_RVA) };
    guest::exec::with_guest_fs(|| unsafe { push(lua_state, LUA_REGISTRYINDEX); });
    if read_ptr(lua_state + LS_TOP) == top_before.checked_add(TVALUE_STRIDE)
        && read_u32(top_before + 12) == Some(TAG_TABLE) {
        return 1;
    }
    let _ = write_ptr(lua_state + LS_TOP, top_before);
    0
}

unsafe extern "sysv64" fn gc_functions_raw(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    push_matching(lua_state, false, |_, tag| tag == TAG_FUNCTION as u8)
}

unsafe extern "sysv64" fn gc_threads_raw(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    push_matching(lua_state, false, |_, tag| tag == TAG_THREAD as u8)
}

unsafe extern "sysv64" fn gc_instances_candidate_raw(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    push_matching(lua_state, false, |_, tag| tag == TAG_USERDATA)
}

fn push_value_list(lua_state: usize, values: &[(usize, u8)]) -> i32 {
    let image = IMAGE_BASE.load(Ordering::Relaxed);
    if image == 0 { return 0; }
    let Some(stack) = read_ptr(lua_state + LS_STACK).filter(|&p| plausible_ptr(p)) else { return 0; };
    let Some(offset) = read_ptr(lua_state + LS_TOP)
        .and_then(|top| top.checked_sub(stack))
        .filter(|offset| offset % TVALUE_STRIDE == 0) else { return 0; };
    if !restore_result_slot(lua_state, offset) { return 0; }
    type Create = unsafe extern "sysv64" fn(usize, i32, i32);
    type Set = unsafe extern "sysv64" fn(usize, *const u8, *const u8, *const u8);
    let create: Create = unsafe { std::mem::transmute(image + CREATE_TABLE_RVA) };
    let set: Set = unsafe { std::mem::transmute(image + SET_TABLE_RVA) };
    let capacity = values.len().saturating_add(1).min(i32::MAX as usize) as i32;
    guest::exec::with_guest_fs(|| unsafe { create(lua_state, capacity, 0); });
    let Some(slot) = result_slot(lua_state, offset) else {
        let _ = restore_result_slot(lua_state, offset);
        return 0;
    };
    let mut key = [0u8; TVALUE_STRIDE];
    key[..8].copy_from_slice(&1_f64.to_bits().to_le_bytes());
    key[12..16].copy_from_slice(&3u32.to_le_bytes());
    let mut value = [0u8; TVALUE_STRIDE];
    for (index, &(object, tag)) in values.iter().enumerate() {
        key[..8].copy_from_slice(&(((index + 1) as f64).to_bits()).to_le_bytes());
        value[..8].copy_from_slice(&object.to_le_bytes());
        value[12..16].copy_from_slice(&(tag as u32).to_le_bytes());
        guest::exec::with_guest_fs(|| unsafe {
            set(lua_state, slot as *const u8, key.as_ptr(), value.as_ptr());
        });
    }
    1
}

unsafe extern "sysv64" fn gc_environments_raw(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let Some(global) = read_ptr(lua_state + LS_GLOBAL).filter(|&p| plausible_ptr(p)) else { return 0; };
    let mut seen = HashSet::new();
    let mut values = Vec::new();
    if walk(global, false, |object, tag| {
        if tag == TAG_FUNCTION as u8 && read_u8(object + 3) == Some(0) {
            if let Some(environment) = read_ptr(object + 0x10).filter(|&p| plausible_ptr(p)
                && read_u8(p + 1) == Some(TAG_TABLE as u8)) {
                if seen.insert(environment) {
                    values.push((environment, TAG_TABLE as u8));
                }
            }
        }
        true
    }).is_err() { return 0; }
    push_value_list(lua_state, &values)
}

pub fn register() -> Result<(), String> {
    let snapshot = guest::exec::ready_snapshot()?;
    IMAGE_BASE.store(snapshot.image_base, Ordering::Relaxed);
    guest::exec::with_guest_fs(|| unsafe {
        let push: unsafe extern "sysv64" fn(usize, unsafe extern "sysv64" fn(usize) -> i32, *const c_char, i32, usize) =
            std::mem::transmute(snapshot.image_base + PUSH_CCLOSURE_RVA);
        let set: unsafe extern "sysv64" fn(usize, i32, *const c_char) =
            std::mem::transmute(snapshot.image_base + SET_FIELD_RVA);
        for (name, callback) in [
            (c"getgc", getgc as unsafe extern "sysv64" fn(usize) -> i32),
            (c"getreg", getreg),
            (c"__synx_gc_functions_raw", gc_functions_raw),
            (c"__synx_gc_threads_raw", gc_threads_raw),
            (c"__synx_gc_instances_candidate_raw", gc_instances_candidate_raw),
            (c"__synx_gc_environments_raw", gc_environments_raw),
        ] {
            push(snapshot.lua_state, callback, name.as_ptr(), 0, 0);
            set(snapshot.lua_state, LUA_GLOBALSINDEX, name.as_ptr());
        }
    });
    Ok(())
}

            
           
                 
                                   

                   
                               
                                        
                              
                                        
                                         
                               
                               
                                 
                     
     

                 
                                                                 
                                                                              
         
                          
                                                                                                
                                                                               
                                                                                 
                                                                
                                                                                       
                                                                                              
                                                                                                 
                                                                                     
                                                                        
                                                                      
                                                                         
                            
              
         
                                                                 
                                               
                                
                               
                                                                                 
                                                                                       
         
                                                                                   
                                           
                                      
                                                       
                                                                                                                        
                                               
                                                               
                                                                    
                                                                 
                                                                                    
                
         
                                                                                      
                                                                 
                               
                                                               
                                                          
                                                
                                
                
         
     
           
                              
                                           
                                            
                                          
                                    
                                   
     

           
                                     
                                   
                                                                 
                                                               
                                                                  
                                                              
                       
                       
                                                    
                                                    
                                                                      
                                  
                                                                          
                                
                   
                                  
                                                                                    
                                                              
                                                                                                              
     

           
                                                                           
                                             
                                        
                                                                  
                                                                                                                                 
                                                                                      
                              
                             
                                              
                                                                                                           
                                                                                       
                                                                                             
     

           
                                                       
                                             
                                        
                                                                
                                                                     
                                                                                          
                             
                                           
                                           
                                                                                              
                                                                                                                 
     

           
                                                                          
                                             
                                        
                                                                
                                                                    
                                                                                          
                             
                                                 
                                                                                       
                                                                                              
     

           
                                                                     
                                             
                                                                              
                                        
                                  
                                                                                                  
                                                                                          
                                                           
                                                                                                      
     

           
                                                                    
                                              
                                                                               
                                             
                                                                                 
                                                                                   
                               
                              
                                                                                 
                                       

                                               
                                               
                                                                                  
                                                                                     
                                
                              
                                                                                   
     

           
                                                                    
                                             
                                        
                                                                             
                                                                                  
                              
                                                            
     

           
                                                        
                                             
                                                          
                                               
                                                      
                
                                            
     
 

/// getreg/getgc/filtergc forwards.
///
/// Startup stage `gc_api`; the shared prelude state is in scope.
pub(crate) const PRELUDE_API_SOURCE: &str = r#"publish("getreg", function()
    return synx.native("getreg")
end)

publish("getgc", function(include_tables)
    local result = synx.native("getgc", include_tables == true)
    if type(result) == "table" then setmetatable(result, { __mode = "v" }) end
    return result
end)


publish("filtergc", function(...) return synx.native("filtergc", ...) end)"#;
