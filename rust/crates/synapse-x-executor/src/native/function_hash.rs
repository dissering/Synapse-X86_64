                                                                                    
   
                                                                           
                                                                               

use std::arch::asm;
use std::ffi::c_char;
use std::sync::atomic::{AtomicUsize, Ordering};

use guest::layout::{LS_BASE, LS_TOP, TAG_FUNCTION, TSTRING_DATA, TSTRING_LEN, TVALUE_STRIDE, USER_MAX_ADDRESS};
use guest::memory::{plausible_ptr, read_ptr, read_raw, read_u8, read_u32, read_window, write_ptr, write_raw};

use crate::native::crypto;

const PUSH_CCLOSURE_RVA: usize = 0x236_554f;
const SET_FIELD_RVA: usize = 0x236_4694;
const PUSH_LSTRING_RVA: usize = 0x236_4f3d;
const LUA_GLOBALSINDEX: i32 = -10002;
const CLOSURE_IS_C: usize = 0x03;
const CLOSURE_PROTO: usize = 0x18;
const PROTO_CONSTANTS: usize = 0x60;
const PROTO_CODE: usize = 0x68;
const PROTO_SIZECODE: usize = 0xb4;
const PROTO_SIZEK: usize = 0xa8;
const MAX_CODE_WORDS: usize = 1_000_000;
const MAX_CONSTANTS: usize = 262_144;
const MAX_BYTES: usize = 4 * 1024 * 1024;
const TAG_NIL: u32 = 0;
const TAG_BOOLEAN: u32 = 1;
const TAG_NUMBER: u32 = 3;
const TAG_STRING: u32 = 5;
const MAX_VALUE_TAG: u32 = 12;

static IMAGE_BASE: AtomicUsize = AtomicUsize::new(0);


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

fn checked_address(base: usize, offset: usize, length: usize) -> Option<usize> {
    if !plausible_ptr(base) { return None; }
    let address = base.checked_add(offset)?;
    let end = address.checked_add(length)?;
    (end <= USER_MAX_ADDRESS).then_some(address)
}

fn read_field_ptr(base: usize, offset: usize) -> Option<usize> {
    read_ptr(checked_address(base, offset, 8)?)
}

fn read_field_u32(base: usize, offset: usize) -> Option<u32> {
    read_u32(checked_address(base, offset, 4)?)
}

struct Serializer { bytes: Vec<u8> }
impl Serializer {
    fn new() -> Self { Self { bytes: Vec::with_capacity(512) } }

    fn append(&mut self, part: &[u8]) -> Result<(), String> {
        if part.len() > MAX_BYTES - self.bytes.len() {
            return Err("function bytecode exceeds the 4 MiB hash bound".into());
        }
        self.bytes.extend_from_slice(part);
        Ok(())
    }

    fn memory_bytes(&mut self, address: usize, count: usize) -> Result<(), String> {
        if count == 0 { return Ok(()); }
        let Some(end) = address.checked_add(count) else {
            return Err("function bytecode range is invalid or too large".into());
        };
        if !plausible_ptr(address) || end > USER_MAX_ADDRESS
            || count > MAX_BYTES - self.bytes.len() {
            return Err("function bytecode range is invalid or too large".into());
        }
        let observed = read_window(address, count);
        if observed.len() != count { return Err("function bytecode range is unreadable".into()); }
        self.append(&observed)
    }

    fn constant(&mut self, slot: usize) -> Result<(), String> {
        let mut cell = [0u8; TVALUE_STRIDE];
        if !plausible_ptr(slot) || !read_raw(slot, &mut cell) {
            return Err("function constant is unreadable".into());
        }
        let tag = u32::from_le_bytes(cell[12..16].try_into().unwrap());
        if tag > MAX_VALUE_TAG { return Err("function constant tag is invalid".into()); }
        self.append(&[tag as u8])?;
        if tag != TAG_STRING {
            if tag == TAG_NIL || (tag != TAG_BOOLEAN && tag != TAG_NUMBER) {
                self.append(&[0u8; 8])
            } else {
                self.append(&cell[..8])
            }
        } else {
            let string = usize::from_le_bytes(cell[..8].try_into().unwrap());
            let length = read_field_u32(string, TSTRING_LEN)
                .ok_or("function string constant length is invalid")? as usize;
            if length > MAX_BYTES - self.bytes.len() {
                return Err("function string constant length is invalid".into());
            }
            let address = checked_address(string, TSTRING_DATA, length)
                .ok_or("function string constant address is invalid")?;
            self.memory_bytes(address, length)
        }
    }

    fn proto(&mut self, address: usize) -> Result<(), String> {
        if !plausible_ptr(address) { return Err("function Proto address is invalid".into()); }
        let sizek = read_field_u32(address, PROTO_SIZEK)
            .ok_or("function Proto arrays are invalid")? as usize;
        let constants = read_field_ptr(address, PROTO_CONSTANTS)
            .ok_or("function Proto arrays are invalid")?;
        let sizecode = read_field_u32(address, PROTO_SIZECODE)
            .ok_or("function Proto arrays are invalid")? as usize;
        let code = read_field_ptr(address, PROTO_CODE)
            .ok_or("function Proto arrays are invalid")?;
        if sizek > MAX_CONSTANTS || sizecode == 0 || sizecode > MAX_CODE_WORDS
            || (sizek != 0 && !plausible_ptr(constants)) || !plausible_ptr(code) {
            return Err("function Proto arrays are invalid".into());
        }
        for index in 0..sizek {
            let slot = constants.checked_add(index * TVALUE_STRIDE)
                .filter(|&slot| slot <= USER_MAX_ADDRESS - TVALUE_STRIDE)
                .ok_or("function constant array exceeds address bounds")?;
            self.constant(slot)?;
        }
        self.memory_bytes(code, sizecode * 4)
    }
}

fn function_proto_argument(lua_state: usize, operation: &str) -> Result<usize, String> {
    let expected = || format!("{operation} expects a Lua function");
    let base = read_field_ptr(lua_state, LS_BASE).ok_or_else(expected)?;
    let top = read_field_ptr(lua_state, LS_TOP).ok_or_else(expected)?;
    if !plausible_ptr(base) || top < base.saturating_add(TVALUE_STRIDE)
        || read_field_u32(base, 12) != Some(TAG_FUNCTION) {
        return Err(expected());
    }
    let closure = read_field_ptr(base, 0).ok_or("function closure is unreadable")?;
    let is_c = read_u8(checked_address(closure, CLOSURE_IS_C, 1)
        .ok_or("function closure is unreadable")?)
        .ok_or("function closure is unreadable")?;
    if is_c != 0 { return Err(format!("{operation} does not accept C closures")); }
    read_field_ptr(closure, CLOSURE_PROTO).ok_or("function Proto is unreadable".into())
}

fn serialize_argument(lua_state: usize, operation: &str) -> Result<Vec<u8>, String> {
    let proto = function_proto_argument(lua_state, operation)?;
    let mut serializer = Serializer::new();
    serializer.proto(proto)?;
    Ok(serializer.bytes)
}

fn push_string(lua_state: usize, value: &[u8]) -> i32 {
    let image = IMAGE_BASE.load(Ordering::Acquire);
    if !plausible_ptr(image) { return 0; }
    let push: unsafe extern "sysv64" fn(usize, *const u8, usize) =
        unsafe { std::mem::transmute(image + PUSH_LSTRING_RVA) };
    guest::exec::with_guest_fs(|| unsafe { push(lua_state, value.as_ptr(), value.len()); });
    1
}

fn push_nil(lua_state: usize) -> i32 {
    let Some(top) = read_ptr(lua_state + LS_TOP).filter(|&top| plausible_ptr(top)) else { return 0; };
    let Some(next) = top.checked_add(TVALUE_STRIDE) else { return 0; };
    if write_raw(top, &[0u8; TVALUE_STRIDE]) && write_ptr(lua_state + LS_TOP, next) { 1 } else { 0 }
}

fn result(lua_state: usize, value: Result<Vec<u8>, String>) -> i32 {
    match value {
        Ok(bytes) => push_string(lua_state, &bytes),
        Err(message) => {
            if push_nil(lua_state) != 1 { return 0; }
            if push_string(lua_state, message.as_bytes()) == 1 { 2 } else { 1 }
        }
    }
}

fn invoke(lua_state: usize, bytecode: bool) -> i32 {
    let _fs = FsRestore::new();
    let value = std::panic::catch_unwind(|| {
        let operation = if bytecode { "getfunctionbytecode" } else { "getfunctionhash" };
        let base = read_ptr(lua_state + LS_BASE);
        let top = read_ptr(lua_state + LS_TOP);
        let count = base.zip(top).and_then(|(base, top)| top.checked_sub(base))
            .filter(|bytes| bytes % TVALUE_STRIDE == 0)
            .map(|bytes| bytes / TVALUE_STRIDE);
        if count != Some(1) {
            return Err(format!("{operation} expects one Lua function"));
        }
        let bytes = serialize_argument(lua_state, operation)?;
        if bytecode { Ok(bytes) }
        else { crypto::hash_bytes(&bytes, "sha384").map(String::into_bytes) }
    }).unwrap_or_else(|_| Err(if bytecode {
        "function bytecode inspection failed".into()
    } else { "function hash failed".into() }));
    result(lua_state, value)
}

unsafe extern "sysv64" fn hash_raw(lua_state: usize) -> i32 { invoke(lua_state, false) }
unsafe extern "sysv64" fn bytecode_raw(lua_state: usize) -> i32 { invoke(lua_state, true) }

pub fn register() -> Result<(), String> {
    let snapshot = guest::exec::ready_snapshot()?;
    if !plausible_ptr(snapshot.image_base) || !plausible_ptr(snapshot.lua_state) {
        return Err("invalid build 25104 function hash callback state".into());
    }
    IMAGE_BASE.store(snapshot.image_base, Ordering::Release);
    guest::exec::with_guest_fs(|| unsafe {
        let push: unsafe extern "sysv64" fn(usize, unsafe extern "sysv64" fn(usize) -> i32,
            *const c_char, i32, usize) =
            std::mem::transmute(snapshot.image_base + PUSH_CCLOSURE_RVA);
        let set: unsafe extern "sysv64" fn(usize, i32, *const c_char) =
            std::mem::transmute(snapshot.image_base + SET_FIELD_RVA);
        for (name, callback) in [
            (c"__synx_getfunctionhash_raw", hash_raw as unsafe extern "sysv64" fn(usize) -> i32),
            (c"__synx_getfunctionbytecode_raw", bytecode_raw as unsafe extern "sysv64" fn(usize) -> i32),
        ] {
            push(snapshot.lua_state, callback, name.as_ptr(), 0, 0);
            set(snapshot.lua_state, LUA_GLOBALSINDEX, name.as_ptr());
        }
    });
    Ok(())
}

            
           
                 

                    
                               
                                 
                                
                            
     
                  
                          
                                    
                                           
                                             
                                            
                                                         
              
                                                               
                                                                                       
                                                     
                                                                                  
                                                                                                   
                                                                                             
                                                                         
                                                                                 
                                                                                                         
                                                                                 
                                                                                              
                                                                                     
                   
         
                                                                 
     

           
                                                      
                                                                                                             
                                   
                                    
                                               
                                                 
                                               
                                                                                     
                          
                                                                                                                
                                          
                                             
                                                  
     

           
                                                
                                         
                                                         
                                                          
                                                                   
                                                         
                                                  
                                                                        
                                                                   
     

           
                                                                    
                                     
                                    
                                                
                                      
                                   
                                                                          
                                 
                                                                                          
                                                                                  
                                                                      
                                                 
                                                             
                                                                                                      
                                  
                                                                              
                                                                  
     
 

/// Former `-- @wrapper function_hash.WRAPPER` block, now owned by this module.
pub(crate) const WRAPPER_SOURCE: &str = r#"local provider = __synx_getfunctionhash_raw
local bytecode_provider = __synx_getfunctionbytecode_raw
local natives = rawget(getgenv(), "__synx_natives")
assert(type(provider) == "function" and type(bytecode_provider) == "function"
    and type(natives) == "table", "function hash provider registration failed")
rawset(natives, "getfunctionhash", provider)
rawset(natives, "getfunctionbytecode", bytecode_provider)
function getfunctionhash(fn)
    return assert(provider(fn))
end
function getfunctionbytecode(fn)
    return assert(bytecode_provider(fn))
end"#;