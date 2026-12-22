                                                            
   
                                                                         
                                                                               
                                                                             
                                                                              

use std::{arch::asm, ffi::c_char};
use guest::{layout::{LS_BASE, LS_NAMECALL, LS_TOP, TAG_BOOLEAN, TAG_NIL, TAG_STRING,
    TSTRING_DATA, TSTRING_LEN, TVALUE_STRIDE}, memory::{plausible_ptr, read_ptr, read_u8,
    read_u32, write_ptr, write_raw}};

const NAMECALL_SLOT: usize = LS_NAMECALL;
const PUSH_CCLOSURE_RVA: usize = 0x236_554f;
const SET_FIELD_RVA: usize = 0x236_4694;
const LUA_GLOBALSINDEX: i32 = -10002;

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

pub(crate) fn current_method(lua_state: usize) -> Option<usize> {
    let text = read_ptr(lua_state + NAMECALL_SLOT).filter(|&p| plausible_ptr(p))?;
                                                                           
                                                                            
    if read_u8(text + 1) != Some(TAG_STRING as u8) { return None; }
    let len = read_u32(text + TSTRING_LEN)? as usize;
    if len != 0 && read_u8(text.checked_add(TSTRING_DATA)?.checked_add(len - 1)?).is_none() {
        return None;
    }
    Some(text)
}

fn push_method(lua_state: usize, method: Option<usize>) -> i32 {
    let Some(top) = read_ptr(lua_state + LS_TOP).filter(|&p| plausible_ptr(p)) else { return 0; };
    let mut cell = [0u8; TVALUE_STRIDE];
    if let Some(text) = method {
        cell[..8].copy_from_slice(&text.to_le_bytes());
        cell[12..16].copy_from_slice(&TAG_STRING.to_le_bytes());
    } else {
        cell[12..16].copy_from_slice(&TAG_NIL.to_le_bytes());
    }
    if write_raw(top, &cell) && write_ptr(lua_state + LS_TOP, top + TVALUE_STRIDE) { 1 } else { 0 }
}

unsafe extern "sysv64" fn getnamecallmethod(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    push_method(lua_state, current_method(lua_state))
}

fn push_bool(lua_state: usize, value: bool) -> i32 {
    let Some(top) = read_ptr(lua_state + LS_TOP).filter(|&p| plausible_ptr(p)) else { return 0; };
    let mut cell = [0u8; TVALUE_STRIDE];
    cell[..8].copy_from_slice(&(value as u64).to_le_bytes());
    cell[12..16].copy_from_slice(&TAG_BOOLEAN.to_le_bytes());
    if write_raw(top, &cell) && write_ptr(lua_state + LS_TOP, top + TVALUE_STRIDE) { 1 } else { 0 }
}

unsafe extern "sysv64" fn setnamecallmethod(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let changed = (|| {
        let base = read_ptr(lua_state + LS_BASE).filter(|&p| plausible_ptr(p))?;
        let top = read_ptr(lua_state + LS_TOP)?;
        if top < base.checked_add(TVALUE_STRIDE)? || read_u32(base + 12)? != TAG_STRING {
            return Some(false);
        }
        let text = read_ptr(base).filter(|&p| plausible_ptr(p)
            && read_u8(p + 1) == Some(TAG_STRING as u8))?;
        Some(write_ptr(lua_state + NAMECALL_SLOT, text))
    })().unwrap_or(false);
    push_bool(lua_state, changed)
}

pub fn register() -> Result<(), String> {
    let snapshot = guest::exec::ready_snapshot()?;
    guest::exec::with_guest_fs(|| unsafe {
        let push: unsafe extern "sysv64" fn(usize, unsafe extern "sysv64" fn(usize) -> i32,
            *const c_char, i32, usize) = std::mem::transmute(snapshot.image_base + PUSH_CCLOSURE_RVA);
        let set: unsafe extern "sysv64" fn(usize, i32, *const c_char) =
            std::mem::transmute(snapshot.image_base + SET_FIELD_RVA);
        push(snapshot.lua_state, getnamecallmethod, c"getnamecallmethod".as_ptr(), 0, 0);
        set(snapshot.lua_state, LUA_GLOBALSINDEX, c"getnamecallmethod".as_ptr());
        push(snapshot.lua_state, setnamecallmethod, c"__synx_setnamecallmethod_raw".as_ptr(), 0, 0);
        set(snapshot.lua_state, LUA_GLOBALSINDEX, c"__synx_setnamecallmethod_raw".as_ptr());
    });
    Ok(())
}

            
           
                 
           
                                     
                                  
                               
     

           
                                                                    
                                                      
                                   
                                        
                                   
                                                 
                                               
                                                                      
                                            
                                                                                      
                                                                                              
         
                    
                                                                  
     
 
