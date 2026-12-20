                                                                      
   
                                                                          
                                                                             
                                                                            

use std::arch::asm;
use std::ffi::c_char;

use guest::layout::{EXTRA_IDENTITY, LS_BASE, LS_EXTRA_SPACE, LS_TOP, TAG_BOOLEAN, TAG_NIL, TAG_NUMBER, TVALUE_STRIDE};
use guest::memory::{plausible_ptr, read_ptr, read_raw, read_u32, write_ptr, write_raw};

const LUA_GLOBALSINDEX: i32 = -10002;
const PUSH_CCLOSURE_RVA: usize = 0x236_554f;
const SET_FIELD_RVA: usize = 0x236_4694;
const EXTRA_IDENTITY_OFFSET: usize = EXTRA_IDENTITY;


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

unsafe extern "sysv64" fn getthreadidentity(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let Some(extra) = read_ptr(lua_state + LS_EXTRA_SPACE).filter(|&ptr| plausible_ptr(ptr)) else { return 0; };
    let Some(identity) = read_u32(extra + EXTRA_IDENTITY_OFFSET) else { return 0; };
    let Some(top) = read_ptr(lua_state + LS_TOP).filter(|&ptr| plausible_ptr(ptr)) else { return 0; };
    let mut cell = [0u8; TVALUE_STRIDE];
    cell[..8].copy_from_slice(&(identity as f64).to_bits().to_le_bytes());
    cell[12..].copy_from_slice(&TAG_NUMBER.to_le_bytes());
    if write_raw(top, &cell) && write_ptr(lua_state + LS_TOP, top + TVALUE_STRIDE) { 1 } else { 0 }
}

fn push_cell(lua_state: usize, value: u64, tag: u32) -> i32 {
    let Some(top) = read_ptr(lua_state + LS_TOP).filter(|&ptr| plausible_ptr(ptr)) else { return 0; };
    let mut cell = [0u8; TVALUE_STRIDE];
    cell[..8].copy_from_slice(&value.to_le_bytes());
    cell[12..16].copy_from_slice(&tag.to_le_bytes());
    if write_raw(top, &cell) && write_ptr(lua_state + LS_TOP, top + TVALUE_STRIDE) { 1 } else { 0 }
}

fn identity_arg(lua_state: usize) -> Result<u32, String> {
    let base = read_ptr(lua_state + LS_BASE).filter(|&ptr| plausible_ptr(ptr))
        .ok_or("identity argument is unavailable")?;
    let top = read_ptr(lua_state + LS_TOP).ok_or("identity argument is unavailable")?;
    if top < base + TVALUE_STRIDE || read_u32(base + 12) != Some(TAG_NUMBER) {
        return Err("identity must be a number".into());
    }
    let mut raw = [0u8; 8];
    if !read_raw(base, &mut raw) { return Err("identity argument is unreadable".into()); }
    let value = f64::from_le_bytes(raw);
    if !value.is_finite() || value.fract() != 0.0 || !(2.0..=8.0).contains(&value) {
        return Err("identity must be an integer from 2 to 8".into());
    }
    Ok(value as u32)
}

unsafe extern "sysv64" fn setthreadidentity_raw(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let outcome = identity_arg(lua_state)
        .and_then(|identity| guest::exec::set_thread_identity(lua_state, identity));
    match outcome {
        Ok(()) => push_cell(lua_state, 1, TAG_BOOLEAN),
        Err(reason) => {
            if push_cell(lua_state, 0, TAG_NIL) == 0 { return 0; }
            if crate::native::fs::push_bytes(lua_state, reason.as_bytes()) == 1 { 2 } else { 1 }
        }
    }
}

pub fn register() -> Result<(), String> {
    let snapshot = guest::exec::ready_snapshot()?;
    guest::exec::with_guest_fs(|| unsafe {
        let push: unsafe extern "sysv64" fn(usize, unsafe extern "sysv64" fn(usize) -> i32, *const c_char, i32, usize) =
            std::mem::transmute(snapshot.image_base + PUSH_CCLOSURE_RVA);
        let set: unsafe extern "sysv64" fn(usize, i32, *const c_char) =
            std::mem::transmute(snapshot.image_base + SET_FIELD_RVA);
        for name in [c"getthreadidentity", c"getidentity", c"getthreadcontext"] {
            push(snapshot.lua_state, getthreadidentity, name.as_ptr(), 0, 0);
            set(snapshot.lua_state, LUA_GLOBALSINDEX, name.as_ptr());
        }
        push(snapshot.lua_state, setthreadidentity_raw,
            c"__synapse_setthreadidentity_raw".as_ptr(), 0, 0);
        set(snapshot.lua_state, LUA_GLOBALSINDEX, c"__synapse_setthreadidentity_raw".as_ptr());
        Ok(())
    })
}

            
           
                 

           
                                              
                                                                                                                     
     

           
                                                              
                                                           
                                                           
                                    
                                             
                                                                    
                                                                             
                                                                                    
                                                     
                                                                           
                                                                                                    
                                                                                     
                                                                                          
                                                                                            
         
     

           
                                                
                                                                                                                                    
     
 
