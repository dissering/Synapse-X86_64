                                                                            
                                                                         
                                                                       

use std::arch::asm;
use std::ffi::c_char;

use guest::layout::{LS_BASE, LS_TOP, TVALUE_STRIDE};
use guest::memory::{plausible_ptr, read_ptr, read_raw, read_u32, read_u8, write_ptr, write_raw};
use xxhash_rust::xxh32::xxh32;

use crate::native::fs;

const PUSH_CCLOSURE_RVA: usize = 0x236_554f;
const SET_FIELD_RVA: usize = 0x236_4694;
const LUA_GLOBALSINDEX: i32 = -10002;
const TAG_USERDATA: u32 = 8;
const UDATA_LENGTH: usize = 4;
const UDATA_INSTANCE: usize = 0x10;
const SCRIPT_SOURCE_ASSET: usize = 0x168;
const MODULE_SOURCE_ASSET: usize = 0x110;
const ASSET_CAPACITY: usize = 0x18;
const ASSET_LENGTH: usize = 0x20;
const ASSET_BYTES: usize = 0x28;
const MAX_BYTECODE: usize = 64 * 1024 * 1024;
const RSB1: &[u8; 4] = b"RSB1";
const PLAIN_MARKER: u64 = 0xe009_325b_4a10_7a52;
const ZSTD_FRAME_MAGIC: u32 = 0xfd2f_b528;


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

/// Decompress one zstd frame, reading at most `expected + 1` bytes so a
/// hostile frame cannot balloon memory past the container's declared size.
fn zstd_decompress(input: &[u8], expected: usize) -> Result<Vec<u8>, &'static str> {
    crate::native::zstd_codec::decompress_bounded(input, expected)
        .map_err(|_| "bytecode container decompression failed")
}

fn decode_rsb1(encoded: &[u8]) -> Result<Vec<u8>, &'static str> {
    if encoded.len() <= 8 || encoded.len() > MAX_BYTECODE {
        return Err("bytecode container size is invalid");
    }
    let mut data = encoded.to_vec();
    if u64::from_le_bytes(data[..8].try_into().unwrap()) == PLAIN_MARKER {
        data[..4].copy_from_slice(RSB1);
        data[4..8].fill(0);
    } else {
        let mut key = [0u8; 4];
        for index in 0..4 {
            key[index] = (data[index] ^ RSB1[index]).wrapping_sub((index as u8).wrapping_mul(41));
        }
        for (index, byte) in data.iter_mut().enumerate() {
            *byte ^= key[index % 4].wrapping_add((index as u8).wrapping_mul(41));
        }
        if xxh32(&data, 42) != u32::from_le_bytes(key) {
            return Err("bytecode container hash mismatch");
        }
    }
    if &data[..4] != RSB1 { return Err("bytecode container signature mismatch"); }
    let decoded_size = u32::from_le_bytes(data[4..8].try_into().unwrap()) as usize;
    let code = if decoded_size == 0 {
        data[8..].to_vec()
    } else {
        if decoded_size > MAX_BYTECODE || data.len() < 12
            || u32::from_le_bytes(data[8..12].try_into().unwrap()) != ZSTD_FRAME_MAGIC {
            return Err("bytecode container frame is invalid");
        }
        let decoded = zstd_decompress(&data[8..], decoded_size)?;
        if decoded.len() != decoded_size { return Err("bytecode size mismatch"); }
        decoded
    };
    if !matches!(code.first(), Some(1..=31)) {
        return Err("decoded data is not Luau bytecode");
    }
    Ok(code)
}

fn script_argument(lua_state: usize) -> Result<(usize, usize), &'static str> {
    let base = read_ptr(lua_state + LS_BASE).ok_or("Lua stack unavailable")?;
    let top = read_ptr(lua_state + LS_TOP).ok_or("Lua stack unavailable")?;
    if !plausible_ptr(base) || top < base + TVALUE_STRIDE || read_u32(base + 12) != Some(TAG_USERDATA) {
        return Err("getscriptbytecode expects a Script Instance");
    }
    let userdata = read_ptr(base).filter(|&p| plausible_ptr(p))
        .ok_or("invalid Instance userdata")?;
    if read_u8(userdata + 1) != Some(TAG_USERDATA as u8)
        || read_u32(userdata + UDATA_LENGTH).is_none_or(|len| len < 8) {
        return Err("invalid Instance userdata");
    }
    let script = read_ptr(userdata + UDATA_INSTANCE).filter(|&p| plausible_ptr(p))
        .ok_or("invalid Instance pointer")?;
    let guest = guest::Guest::new();
    if !guest.is_instance(script) { return Err("argument is not an Instance"); }
    let mut class = String::new();
    if !guest.class_name(script, &mut class) { return Err("Instance class is unavailable"); }
    let offset = match class.as_str() {
        "LocalScript" | "Script" => SCRIPT_SOURCE_ASSET,
        "ModuleScript" => MODULE_SOURCE_ASSET,
        _ => return Err("getscriptbytecode expects a LocalScript, ModuleScript, or Script"),
    };
    Ok((script, offset))
}

fn extract_script((script, offset): (usize, usize)) -> Result<Vec<u8>, &'static str> {
    let asset = read_ptr(script + offset)
        .filter(|&p| plausible_ptr(p)).ok_or("Script has no bytecode asset")?;
    let capacity = read_ptr(asset + ASSET_CAPACITY).ok_or("asset capacity unavailable")?;
    let length = read_ptr(asset + ASSET_LENGTH).ok_or("asset length unavailable")?;
    if length <= 8 || length > capacity || length > MAX_BYTECODE {
        return Err("Script bytecode asset size is invalid");
    }
    let pointer = read_ptr(asset + ASSET_BYTES).filter(|&p| plausible_ptr(p))
        .ok_or("Script bytecode asset pointer is invalid")?;
    let mut encoded = vec![0u8; length];
    if !read_raw(pointer, &mut encoded) { return Err("Script bytecode asset is unreadable"); }
    decode_rsb1(&encoded)
}

fn push_failure(lua_state: usize, reason: &str) -> i32 {
    let Some(top) = read_ptr(lua_state + LS_TOP) else { return 0; };
    if !write_raw(top, &[0u8; TVALUE_STRIDE]) || !write_ptr(lua_state + LS_TOP, top + TVALUE_STRIDE) {
        return 0;
    }
    if fs::push_bytes(lua_state, reason.as_bytes()) == 1 { 2 } else { 1 }
}

unsafe extern "sysv64" fn getscriptbytecode_raw(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    match script_argument(lua_state).and_then(extract_script) {
        Ok(code) => fs::push_bytes(lua_state, &code),
        Err(reason) => push_failure(lua_state, reason),
    }
}

unsafe extern "sysv64" fn getscriptclosure_raw(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let code = match script_argument(lua_state).and_then(extract_script) {
        Ok(code) => code,
        Err(reason) => return push_failure(lua_state, reason),
    };
    let snapshot = match guest::exec::ready_snapshot() {
        Ok(snapshot) => snapshot,
        Err(_) => return push_failure(lua_state, "guest loader unavailable"),
    };
    match guest::exec::load_guest_bytecode_into_state(&snapshot, lua_state, &code, "script_instance") {
        Ok(()) => 1,
        Err(_) => push_failure(lua_state, "guest could not load Script bytecode"),
    }
}

pub fn register() -> Result<(), String> {
    let snapshot = guest::exec::ready_snapshot()?;
    guest::exec::with_guest_fs(|| unsafe {
        let push: unsafe extern "sysv64" fn(usize, unsafe extern "sysv64" fn(usize) -> i32, *const c_char, i32, usize) =
            std::mem::transmute(snapshot.image_base + PUSH_CCLOSURE_RVA);
        let set: unsafe extern "sysv64" fn(usize, i32, *const c_char) =
            std::mem::transmute(snapshot.image_base + SET_FIELD_RVA);
        push(snapshot.lua_state, getscriptbytecode_raw, c"__synx_getscriptbytecode_raw".as_ptr(), 0, 0);
        set(snapshot.lua_state, LUA_GLOBALSINDEX, c"__synx_getscriptbytecode_raw".as_ptr());
        push(snapshot.lua_state, getscriptclosure_raw, c"__synx_getscriptclosure_raw".as_ptr(), 0, 0);
        set(snapshot.lua_state, LUA_GLOBALSINDEX, c"__synx_getscriptclosure_raw".as_ptr());
    });
    Ok(())
}

            
           
                           

           
                                     
                                                                                                               
     

           
                                                   
                                         
                                                                 
                                         
                                                                    
                                             
                                                                      
                                
                                                             
                                                                                 
         
                                                         
                         
                                                
     
 

/// Former `-- @wrapper script_bytecode.WRAPPER` block, now owned by this module.
pub(crate) const WRAPPER_SOURCE: &str = r#"local raw_getscriptbytecode = __synx_getscriptbytecode_raw
local raw_getscriptclosure = __synx_getscriptclosure_raw
function getscriptbytecode(script)
    local bytes, reason = raw_getscriptbytecode(script)
    assert(bytes ~= nil, reason or "script bytecode unavailable")
    return bytes
end
dumpstring = getscriptbytecode

function getscripthash(script)
    assert(typeof(script) == "Instance" and
        (script:IsA("LocalScript") or script:IsA("ModuleScript") or script:IsA("Script")),
        "getscripthash expects a Script Instance")
    local readable, source = pcall(function() return script.Source end)
    if readable and type(source) == "string" and #source > 0 then
        return crypt.hash(source, "sha384")
    end
    local bytecode = raw_getscriptbytecode(script)
    if bytecode ~= nil then
        return crypt.hash(bytecode, "sha384")
    end
    return nil
end

function getscriptclosure(script)
    local closure, reason = raw_getscriptclosure(script)
    assert(closure ~= nil, reason or "script closure unavailable")
    local class = typeof(script) == "Instance" and script.ClassName or nil
    local ok, environment
    if class == "ModuleScript" then
        ok, environment = pcall(getmenv, script)
    elseif class == "LocalScript" or class == "Script" then
        ok, environment = pcall(getsenv, script)
    end
    if not ok or type(environment) ~= "table" or environment.script ~= script then
        environment = { script = script }
        local renv_ok, renv = pcall(getrenv)
        if renv_ok and type(renv) == "table" then
            setmetatable(environment, { __index = renv })
        end
    end
    setfenv(closure, environment)
    return closure
end
getscriptfunction = getscriptclosure"#;