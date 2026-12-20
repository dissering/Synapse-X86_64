                                                                            
                                                           
use std::{arch::asm, ffi::c_char};

use guest::{layout::{LS_BASE, LS_GLOBAL, LS_TOP, TAG_NUMBER, TVALUE_STRIDE},
    memory::{plausible_ptr, read_ptr, read_u8, read_u32, write_ptr, write_raw}, Guest};

const PUSH_CCLOSURE_RVA: usize = 0x236_554f;
const SET_FIELD_RVA: usize = 0x236_4694;
const LUA_GLOBALSINDEX: i32 = -10002;
const TAG_USERDATA: u32 = 8;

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

fn string_argument(lua_state: usize, index: usize) -> Option<String> {
    let base = read_ptr(lua_state + LS_BASE).filter(|&p| plausible_ptr(p))?;
    let top = read_ptr(lua_state + LS_TOP)?;
    let slot = base.checked_add(index.checked_sub(1)?.checked_mul(TVALUE_STRIDE)?)?;
    if top < slot + TVALUE_STRIDE || read_u32(slot + 12)? != 5 { return None; }
    let string = read_ptr(slot).filter(|&p| plausible_ptr(p))?;
    let length = read_u32(string + 0x14)? as usize;
    if length == 0 || length > 128 { return None; }
    let mut bytes = vec![0u8; length];
    guest::memory::read_raw(string + 0x18, &mut bytes).then_some(())?;
    String::from_utf8(bytes).ok()
}

fn extract_reference(lua_state: usize, instance: usize, descriptor: usize, adjust: usize) -> Option<u32> {
    let member = read_ptr(descriptor + 0x88)?;
    if !(0x20..=0x1000).contains(&member) || member % 8 != 0 { return None; }
    let base = instance.checked_sub(adjust)?;
    let holder = read_ptr(base.checked_add(member)?.checked_add(0x10)?).filter(|&p| plausible_ptr(p))?;
    let first = read_ptr(holder + 0x20).filter(|&p| plausible_ptr(p))?;
    let live = read_ptr(first + 0x18).filter(|&p| plausible_ptr(p))?;
    let owner_state = read_ptr(live + 0x48).filter(|&p| plausible_ptr(p))?;
    if read_ptr(owner_state + LS_GLOBAL)? != read_ptr(lua_state + LS_GLOBAL)? { return None; }
    let function_ref = read_u32(live + 0x54)?;
    (function_ref > 0 && function_ref < 0x1000000).then_some(function_ref)
}

fn callback_ref(lua_state: usize) -> Option<u32> {
    let base = read_ptr(lua_state + LS_BASE).filter(|&p| plausible_ptr(p))?;
    if read_u32(base + 12)? != TAG_USERDATA { return None; }
    let userdata = read_ptr(base).filter(|&p| plausible_ptr(p))?;
    if read_u8(userdata + 1)? != TAG_USERDATA as u8 { return None; }
    let instance = read_ptr(userdata + 0x10).filter(|&p| plausible_ptr(p))?;
    let guest = Guest::new();
    if !guest.is_instance(instance) { return None; }
    let property = string_argument(lua_state, 2).unwrap_or_else(|| "OnInvoke".into());
    let mut class_name = String::new();
    let instance_adjust = if guest.class_name(instance, &mut class_name)
        && class_name == "DataModel" && property == "OnClose" { 0x1f0 } else { 0 };
    let mut class = read_ptr(instance + 0x18).filter(|&p| plausible_ptr(p))?;
    for _ in 0..64 {
        if class == 0 || !plausible_ptr(class) { break; }
        let data = read_ptr(class + 0x160).filter(|&p| plausible_ptr(p));
        if let Some(data) = data {
            let declared = read_ptr(class + 0x168).unwrap_or(0).min(32).max(1);
            for index in 0..declared {
                let Some(descriptor) = read_ptr(data + index * 8).filter(|&p| plausible_ptr(p)) else { break; };
                if read_ptr(descriptor + 0x30) != Some(class) { continue; }
                let mut name = String::new();
                if read_ptr(descriptor + 8).is_some_and(|p| guest.read_std_string(p, &mut name))
                    && name == property {
                    if let Some(reference) = extract_reference(lua_state, instance, descriptor, instance_adjust) {
                        return Some(reference);
                    }
                }
            }
        }
        class = read_ptr(class + 0x1b8).unwrap_or(0);
    }
    None
}

unsafe extern "sysv64" fn getcallback_ref(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let Some(top) = read_ptr(lua_state + LS_TOP).filter(|&p| plausible_ptr(p)) else { return 0; };
    let mut value = [0u8; TVALUE_STRIDE];
    if let Some(reference) = callback_ref(lua_state) {
        value[..8].copy_from_slice(&(reference as f64).to_bits().to_le_bytes());
        value[12..16].copy_from_slice(&TAG_NUMBER.to_le_bytes());
    }
    if write_raw(top, &value) && write_ptr(lua_state + LS_TOP, top + TVALUE_STRIDE) { 1 } else { 0 }
}


pub fn register() -> Result<(), String> {
    let snapshot = guest::exec::ready_snapshot()?;
    guest::exec::with_guest_fs(|| unsafe {
        let push: unsafe extern "sysv64" fn(usize, unsafe extern "sysv64" fn(usize) -> i32,
            *const c_char, i32, usize) = std::mem::transmute(snapshot.image_base + PUSH_CCLOSURE_RVA);
        let set: unsafe extern "sysv64" fn(usize, i32, *const c_char) =
            std::mem::transmute(snapshot.image_base + SET_FIELD_RVA);
        push(snapshot.lua_state, getcallback_ref, c"__elixir_getcallback_ref".as_ptr(), 0, 0);
        set(snapshot.lua_state, LUA_GLOBALSINDEX, c"__elixir_getcallback_ref".as_ptr());
    });
    Ok(())
}

            
           
           
                                    
                                                                                                                                        
                                      
     
 
