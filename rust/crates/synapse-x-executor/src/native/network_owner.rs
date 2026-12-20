                                                 
   
                                                                       
                                                                         
                                                                           

use std::{arch::asm, ffi::c_char, sync::atomic::{AtomicUsize, Ordering}};

use guest::{Guest, layout::{INSTANCE_CLASS_DESCRIPTOR, INSTANCE_PARENT,
    INSTANCE_PRIMITIVE, LS_BASE, LS_GLOBAL, LS_TOP, TAG_BOOLEAN, TAG_NIL,
    TVALUE_STRIDE}, memory::{plausible_ptr, read_ptr, read_raw, read_u8,
    read_u32, write_ptr, write_raw}};

const PUSH_CCLOSURE_RVA: usize = 0x236_554f;
const SET_FIELD_RVA: usize = 0x236_4694;
const LUA_GLOBALSINDEX: i32 = -10002;

                                                                         
                                                            
const PART_ASSEMBLY_RVA: usize = 0x624_e522;
const PART_GET_NETWORK_OWNER_RVA: usize = 0x5d2_40ea;
const NETWORK_CLIENT_VTABLE_RVA: usize = 0x731_26f8;
const MIGRATION_FLAG_RVA: usize = 0x73d_1848;
const ASSEMBLY_OWNER_ID_LEGACY: usize = 0x1dc;
const ASSEMBLY_OWNER_ID_MIGRATED: usize = 0x258;
const NETWORK_CLIENT_PEER_ID: usize = 0xac8;
const UNASSIGNED_PEER_ID: u32 = u32::MAX;
const CLASS_PARENT: usize = 0x1b8;
const DESCRIPTOR_CLASS_NAME: usize = 0x08;
const MAX_ANCESTORS: usize = 64;
const INSTANCE_SELF_REF: usize = 0x08;
const USERDATA_INSTANCE: usize = 0x10;
const USERDATA_LENGTH: usize = 0x04;
const TAG_USERDATA: u32 = 8;
const TAG_THREAD: u8 = 9;

const PART_ASSEMBLY_PREFIX: [u8; 24] = [
    0x55, 0x48, 0x89, 0xe5, 0x53, 0x50, 0x48, 0x8b,
    0x5f, 0x48, 0x48, 0x85, 0xdb, 0x74, 0x10, 0x48,
    0x83, 0xc3, 0xf0, 0x48, 0x89, 0xdf, 0xe8, 0xa9,
];
const GET_NETWORK_OWNER_PREFIX: [u8; 24] = [
    0x55, 0x48, 0x89, 0xe5, 0x41, 0x57, 0x41, 0x56,
    0x41, 0x54, 0x53, 0x48, 0x81, 0xec, 0xe0, 0x00,
    0x00, 0x00, 0x49, 0x89, 0xf6, 0x48, 0x89, 0xfb,
];

static IMAGE_BASE: AtomicUsize = AtomicUsize::new(0);
static DATA_MODEL: AtomicUsize = AtomicUsize::new(0);
static GLOBAL_STATE: AtomicUsize = AtomicUsize::new(0);
static CACHED_MODEL: AtomicUsize = AtomicUsize::new(0);
static CACHED_CLIENT: AtomicUsize = AtomicUsize::new(0);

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

fn verified_code(image: usize, rva: usize, expected: &[u8]) -> bool {
    let mut actual = vec![0u8; expected.len()];
    image.checked_add(rva).is_some_and(|address| read_raw(address, &mut actual))
        && actual == expected
}

fn build_verified(image: usize) -> bool {
    plausible_ptr(image)
        && verified_code(image, PART_ASSEMBLY_RVA, &PART_ASSEMBLY_PREFIX)
        && verified_code(image, PART_GET_NETWORK_OWNER_RVA, &GET_NETWORK_OWNER_PREFIX)
        && image.checked_add(MIGRATION_FLAG_RVA).and_then(read_u8).is_some()
}

fn is_base_part(guest: &Guest, instance: usize) -> bool {
    if !guest.is_instance(instance) { return false; }
    let mut class = read_ptr(instance + INSTANCE_CLASS_DESCRIPTOR);
    let mut seen = [0usize; MAX_ANCESTORS];
    for depth in 0..MAX_ANCESTORS {
        let Some(descriptor) = class.filter(|&p| plausible_ptr(p)) else { return false; };
        if seen[..depth].contains(&descriptor) { return false; }
        seen[depth] = descriptor;
        let Some(name_object) = read_ptr(descriptor + DESCRIPTOR_CLASS_NAME) else { return false; };
        let mut name = String::new();
        if !guest.read_std_string(name_object, &mut name) { return false; }
        if name == "BasePart" { return true; }
        class = read_ptr(descriptor + CLASS_PARENT);
    }
    false
}

fn matches_assigned_peer(owner: u32, client: u32) -> bool {
    client != UNASSIGNED_PEER_ID && owner == client
}

fn slot(lua_state: usize, index: usize) -> Option<usize> {
    let base = read_ptr(lua_state + LS_BASE).filter(|&p| plausible_ptr(p))?;
    let top = read_ptr(lua_state + LS_TOP)?;
    if top < base || (top - base) % TVALUE_STRIDE != 0 { return None; }
    let cell = base.checked_add(index.checked_mul(TVALUE_STRIDE)?)?;
    (cell.checked_add(TVALUE_STRIDE)? <= top).then_some(cell)
}

fn instance_arg(lua_state: usize, guest: &Guest) -> Result<usize, String> {
    let cell = slot(lua_state, 0).ok_or("BasePart argument is required")?;
    if read_u32(cell + 12) != Some(TAG_USERDATA) {
        return Err("first argument must be a BasePart".into());
    }
    let userdata = read_ptr(cell).filter(|&p| plausible_ptr(p))
        .ok_or("first argument must be a BasePart")?;
    if read_u8(userdata + 1) != Some(TAG_USERDATA as u8)
        || read_u32(userdata + USERDATA_LENGTH).is_none_or(|n| n < 16)
        || read_ptr(userdata + USERDATA_INSTANCE + 8).filter(|&p| plausible_ptr(p)).is_none() {
        return Err("first argument must be a BasePart".into());
    }
    let instance = read_ptr(userdata + USERDATA_INSTANCE)
        .filter(|&p| plausible_ptr(p)).ok_or("first argument must be a BasePart")?;
    is_base_part(guest, instance).then_some(instance)
        .ok_or_else(|| "first argument must be a BasePart".into())
}

fn valid_client(guest: &Guest, image: usize, model: usize, client: usize) -> bool {
    guest.is_instance(client)
        && image.checked_add(NETWORK_CLIENT_VTABLE_RVA).is_some_and(|vtable|
            read_ptr(client) == Some(vtable))
        && read_ptr(client + INSTANCE_PARENT) == Some(model)
}

fn client_for(guest: &Guest, image: usize, model: usize) -> Option<usize> {
    let cached = if CACHED_MODEL.load(Ordering::Acquire) == model {
        CACHED_CLIENT.load(Ordering::Acquire)
    } else { 0 };
    if valid_client(guest, image, model, cached) { return Some(cached); }
    let found = guest.find_child_by_class(model, "NetworkClient");
    if valid_client(guest, image, model, found) {
        CACHED_CLIENT.store(found, Ordering::Release);
        CACHED_MODEL.store(model, Ordering::Release);
        Some(found)
    } else {
        CACHED_CLIENT.store(0, Ordering::Release);
        CACHED_MODEL.store(0, Ordering::Release);
        None
    }
}

fn invoke(lua_state: usize) -> Result<bool, String> {
    let image = IMAGE_BASE.load(Ordering::Acquire);
    if image == 0 || read_u8(lua_state + 1) != Some(TAG_THREAD)
        || read_ptr(lua_state + LS_GLOBAL) != Some(GLOBAL_STATE.load(Ordering::Acquire)) {
        return Err("network ownership session is unavailable".into());
    }
    let mut guest = Guest::new();
    if !guest.attach_at(image) || guest.data_model() != DATA_MODEL.load(Ordering::Acquire) {
        return Err("game image changed".into());
    }
    let instance = instance_arg(lua_state, &guest)?;
    let Some(primitive) = read_ptr(instance + INSTANCE_PRIMITIVE)
        .filter(|&p| plausible_ptr(p)) else { return Ok(false); };
    let assembly: Result<usize, u32> = guest::exec::with_guest_fs(||
        elixir_win::guard::guarded(|| unsafe {
            let call: unsafe extern "sysv64" fn(usize) -> usize =
                std::mem::transmute(image + PART_ASSEMBLY_RVA);
            Ok(call(primitive))
        }, Err));
    let assembly = assembly.map_err(|code|
        format!("part assembly lookup faulted ({code:#x})"))?;
    if !plausible_ptr(assembly) { return Ok(false); }
    let migration = read_u8(image + MIGRATION_FLAG_RVA)
        .ok_or("network ownership migration flag is unreadable")?;
    let offset = if migration != 0 { ASSEMBLY_OWNER_ID_MIGRATED }
        else { ASSEMBLY_OWNER_ID_LEGACY };
    let owner = read_u32(assembly + offset)
        .ok_or("part assembly owner ID is unreadable")?;
    let model = guest.data_model();
    if !guest.is_instance(model) { return Err("DataModel is unavailable".into()); }
    let client = client_for(&guest, image, model)
        .ok_or("NetworkClient is unavailable")?;
    let peer = read_u32(client + NETWORK_CLIENT_PEER_ID)
        .filter(|&id| id != UNASSIGNED_PEER_ID)
        .ok_or("NetworkClient has no assigned peer ID")?;
    Ok(matches_assigned_peer(owner, peer))
}

fn push_cell(lua_state: usize, value: u64, tag: u32) -> i32 {
    let Some(top) = read_ptr(lua_state + LS_TOP).filter(|&p| plausible_ptr(p)) else { return 0; };
    let mut cell = [0u8; TVALUE_STRIDE];
    cell[..8].copy_from_slice(&value.to_le_bytes());
    cell[12..16].copy_from_slice(&tag.to_le_bytes());
    if write_raw(top, &cell) && write_ptr(lua_state + LS_TOP, top + TVALUE_STRIDE) { 1 } else { 0 }
}

fn result(lua_state: usize, outcome: Result<bool, String>) -> i32 {
    match outcome {
        Ok(value) => push_cell(lua_state, u64::from(value), TAG_BOOLEAN),
        Err(reason) => {
            if push_cell(lua_state, 0, TAG_NIL) == 0 { return 0; }
            if crate::native::fs::push_bytes(lua_state, reason.as_bytes()) == 1 { 2 } else { 1 }
        }
    }
}

unsafe extern "sysv64" fn isnetworkowner(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    result(lua_state, invoke(lua_state))
}

pub fn register() -> Result<(), String> {
    let snapshot = guest::exec::ready_snapshot()?;
    if !build_verified(snapshot.image_base) {
        return Err("network ownership layout is not verified for this game build".into());
    }
    let global = read_ptr(snapshot.lua_state + LS_GLOBAL)
        .filter(|&p| plausible_ptr(p))
        .ok_or("network ownership global state is unavailable")?;
    let mut guest = Guest::new();
    if !guest.attach_at(snapshot.image_base) {
        return Err("network ownership DataModel is unavailable".into());
    }
    IMAGE_BASE.store(snapshot.image_base, Ordering::Release);
    DATA_MODEL.store(guest.data_model(), Ordering::Release);
    GLOBAL_STATE.store(global, Ordering::Release);
    CACHED_MODEL.store(0, Ordering::Release);
    CACHED_CLIENT.store(0, Ordering::Release);
    guest::exec::with_guest_fs(|| unsafe {
        let push: unsafe extern "sysv64" fn(usize, unsafe extern "sysv64" fn(usize) -> i32,
            *const c_char, i32, usize) =
            std::mem::transmute(snapshot.image_base + PUSH_CCLOSURE_RVA);
        let set: unsafe extern "sysv64" fn(usize, i32, *const c_char) =
            std::mem::transmute(snapshot.image_base + SET_FIELD_RVA);
        push(snapshot.lua_state, isnetworkowner, c"isnetworkowner".as_ptr(), 0, 0);
        set(snapshot.lua_state, LUA_GLOBALSINDEX, c"isnetworkowner".as_ptr());
    });
    Ok(())
}

            
           
                 

                                                           
                                                                        
     

           
                                                           
                                 
                                    
                                    
                                        
                                      
                                      
                          
                                                     
                          
                                                     
                                                                           
                                                                           
                                                             
                                                          
                                                                
                                                                              
                                                                  
                                                  
                                                   
                                                                   
     

           
                                            
                                                     
                                                  
                                                                                
     

           
                                                    
                                                                             
                                    
     
 
