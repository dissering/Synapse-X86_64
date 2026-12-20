                                           
   
                                                                            
                                                                             

use std::arch::asm;
use std::ffi::{c_char, CString};

use guest;
use guest::layout::{LS_BASE, LS_TOP, TAG_FUNCTION, TVALUE_STRIDE};
use guest::memory::{plausible_ptr, read_ptr, read_u8, read_u32, write_ptr, write_raw};

const PUSH_CCLOSURE_RVA: usize = 0x236_554f;
const SET_FIELD_RVA: usize = 0x236_4694;
const LUA_GLOBALSINDEX: i32 = -10002;
const CLOSURE_IS_C: usize = 3;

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

fn closure_is_c(lua_state: usize) -> Option<bool> {
    let base = read_ptr(lua_state + LS_BASE)?;
    let top = read_ptr(lua_state + LS_TOP)?;
    if top < base + TVALUE_STRIDE || read_u32(base + 12)? != TAG_FUNCTION { return None; }
    let closure = read_ptr(base)?;
    if !plausible_ptr(closure) { return None; }
    match read_u8(closure + CLOSURE_IS_C)? {
        0 => Some(false), 1 => Some(true), _ => None,
    }
}

fn push_bool(lua_state: usize, value: bool) -> i32 {
    let Some(top) = read_ptr(lua_state + LS_TOP) else { return 0; };
    let mut cell = [0u8; TVALUE_STRIDE];
    cell[..8].copy_from_slice(&(value as u64).to_le_bytes());
    cell[12..].copy_from_slice(&1u32.to_le_bytes());
    if write_raw(top, &cell) && write_ptr(lua_state + LS_TOP, top + TVALUE_STRIDE) { 1 } else { 0 }
}

unsafe extern "sysv64" fn iscclosure(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    push_bool(lua_state, closure_is_c(lua_state) == Some(true))
}
unsafe extern "sysv64" fn islclosure(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    push_bool(lua_state, closure_is_c(lua_state) == Some(false))
}

pub fn register() -> Result<(), String> {
    let snapshot = guest::exec::ready_snapshot()?;
    guest::exec::with_guest_fs(|| unsafe {
        let push: unsafe extern "sysv64" fn(usize, unsafe extern "sysv64" fn(usize) -> i32, *const c_char, i32, usize) =
            std::mem::transmute(snapshot.image_base + PUSH_CCLOSURE_RVA);
        let set: unsafe extern "sysv64" fn(usize, i32, *const c_char) =
            std::mem::transmute(snapshot.image_base + SET_FIELD_RVA);
        for (name, callback) in [
            ("iscclosure", iscclosure as unsafe extern "sysv64" fn(usize) -> i32),
            ("islclosure", islclosure as unsafe extern "sysv64" fn(usize) -> i32),
        ] {
            let name = CString::new(name).map_err(|error| error.to_string())?;
            push(snapshot.lua_state, callback, name.as_ptr(), 0, 0);
            set(snapshot.lua_state, LUA_GLOBALSINDEX, name.as_ptr());
        }
        Ok(())
    })
}

            
           
                 
           
                                            
                                            
                                              
                                       
                                       
     
 
