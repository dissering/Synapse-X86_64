                                         
   
                                                                            
                                                                            
                                                                      

use std::arch::asm;
use std::ffi::c_char;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

use guest::layout::{LS_BASE, LS_TOP, TAG_BOOLEAN, TAG_STRING, TSTRING_DATA, TSTRING_LEN, TVALUE_STRIDE};
use guest::memory::{plausible_ptr, read_i32, read_ptr, read_raw, read_u8, read_u32, read_u64, write_i32, write_ptr, write_raw};

const IMAGE_MAX_RVA: usize = 0x0800_0000;
const MAX_NAME_BYTES: usize = 128;
const MAX_VALUE_BYTES: usize = 64;
const PUSH_CCLOSURE_RVA: usize = 0x236_554f;
const SET_FIELD_RVA: usize = 0x236_4694;
const PUSH_LSTRING_RVA: usize = 0x236_4f3d;
const LUA_GLOBALSINDEX: i32 = -10002;

static IMAGE_BASE: AtomicUsize = AtomicUsize::new(0);
static CELL_LOCK: Mutex<()> = Mutex::new(());

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum FflagKind { StaticBool, StaticInt, DynamicBool, DynamicInt }

#[derive(Clone, Copy, Debug)]
struct FflagOffset { name: &'static str, rva: usize, kind: FflagKind }

mod offsets {
    use super::{FflagKind, FflagOffset};
    include!("fflag_offsets_generated.rs");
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

fn bare_name(flag: &FflagOffset) -> &'static str {
    let prefix = match flag.kind {
        FflagKind::StaticBool => 5,           
        FflagKind::StaticInt => 4,           
        FflagKind::DynamicBool => 6,           
        FflagKind::DynamicInt => 5,           
    };
    flag.name.get(prefix..).unwrap_or("")
}

fn find_offset(name: &str) -> Option<&'static FflagOffset> {
    if name.is_empty() || name.len() > MAX_NAME_BYTES { return None; }
    if let Ok(index) = offsets::OFFSETS.binary_search_by_key(&name, |flag| flag.name) {
        return offsets::OFFSETS.get(index);
    }
                                                                    
    let mut found = None;
    for flag in offsets::OFFSETS {
        if bare_name(flag) != name { continue; }
        if found.is_some() { return None; }
        found = Some(flag);
    }
    found
}

fn parse_bool(value: &str) -> Option<u8> {
    match value { "true" | "1" => Some(1), "false" | "0" => Some(0), _ => None }
}

fn parse_int(value: &str) -> Option<i32> {
    if value.is_empty() || value.len() > 16 { return None; }
                                                                                
    if !value.bytes().enumerate().all(|(index, byte)| {
        byte.is_ascii_digit() || (index == 0 && byte == b'-')
    }) { return None; }
    value.parse().ok()
}

fn validated_cell(image_base: usize, flag: &FflagOffset) -> Option<usize> {
    if !matches!(flag.kind, FflagKind::StaticBool | FflagKind::StaticInt)
        || !plausible_ptr(image_base)
        || flag.rva > IMAGE_MAX_RVA - 24 { return None; }
    let image_end = image_base.checked_add(IMAGE_MAX_RVA)?;
    if !plausible_ptr(image_end.saturating_sub(1)) { return None; }
    let cell = image_base.checked_add(flag.rva)?;
    let name_pointer = read_ptr(cell + 8)?;
    let length = read_u64(cell + 16)? as usize;
    let expected = bare_name(flag).as_bytes();
    if expected.is_empty() || length != expected.len()
        || name_pointer < image_base
        || name_pointer > image_end.checked_sub(expected.len())? { return None; }
    let mut observed = vec![0u8; expected.len()];
    (read_raw(name_pointer, &mut observed) && observed == expected).then_some(cell)
}

fn read_scalar(cell: usize, kind: FflagKind) -> Option<String> {
    if !plausible_ptr(cell) { return None; }
    match kind {
        FflagKind::StaticBool => match read_u8(cell)? {
            0 => Some("false".into()), 1 => Some("true".into()), _ => None,
        },
        FflagKind::StaticInt => read_i32(cell).map(|value| value.to_string()),
        _ => None,
    }
}

fn write_scalar(cell: usize, kind: FflagKind, value: &str) -> bool {
    if !plausible_ptr(cell) { return false; }
    match kind {
        FflagKind::StaticBool => {
            let Some(target) = parse_bool(value) else { return false; };
            let Some(original) = read_u8(cell).filter(|&value| value <= 1) else { return false; };
            if !write_raw(cell, &[target]) { return false; }
            if read_u8(cell) == Some(target) { return true; }
            let _ = write_raw(cell, &[original]);
            false
        }
        FflagKind::StaticInt => {
            let Some(target) = parse_int(value) else { return false; };
            let Some(original) = read_i32(cell) else { return false; };
            if !write_i32(cell, target) { return false; }
            if read_i32(cell) == Some(target) { return true; }
            let _ = write_i32(cell, original);
            false
        }
        _ => false,
    }
}

fn read_flag(name: &str) -> Option<String> {
    let flag = find_offset(name)?;
    let _lock = CELL_LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let cell = validated_cell(IMAGE_BASE.load(Ordering::Acquire), flag)?;
    read_scalar(cell, flag.kind)
}

fn write_flag(name: &str, value: &str) -> bool {
    let Some(flag) = find_offset(name) else { return false; };
    let _lock = CELL_LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let Some(cell) = validated_cell(IMAGE_BASE.load(Ordering::Acquire), flag) else { return false; };
    write_scalar(cell, flag.kind, value)
}

fn argument_count(lua_state: usize) -> Option<usize> {
    let base = read_ptr(lua_state + LS_BASE).filter(|&value| plausible_ptr(value))?;
    let top = read_ptr(lua_state + LS_TOP)?;
    let length = top.checked_sub(base)?;
    (length % TVALUE_STRIDE == 0).then_some(length / TVALUE_STRIDE)
}

fn string_arg(lua_state: usize, index: usize, limit: usize) -> Option<String> {
    let base = read_ptr(lua_state + LS_BASE)?;
    let top = read_ptr(lua_state + LS_TOP)?;
    let slot = base.checked_add((index - 1).checked_mul(TVALUE_STRIDE)?)?;
    if !plausible_ptr(slot) || top < slot.checked_add(TVALUE_STRIDE)?
        || read_u32(slot + 12)? != TAG_STRING { return None; }
    let string = read_ptr(slot)?;
    let length = read_u32(string.checked_add(TSTRING_LEN)?)? as usize;
    if length > limit { return None; }
    let data = guest::memory::read_window(string.checked_add(TSTRING_DATA)?, length);
    if data.len() != length { return None; }
    let value = String::from_utf8(data).ok()?;
    (!value.contains('\0')).then_some(value)
}

fn push_value(lua_state: usize, bits: u64, tag: u32) -> i32 {
    let Some(top) = read_ptr(lua_state + LS_TOP).filter(|&value| plausible_ptr(value)) else { return 0; };
    let Some(next) = top.checked_add(TVALUE_STRIDE) else { return 0; };
    let mut cell = [0u8; TVALUE_STRIDE];
    cell[..8].copy_from_slice(&bits.to_le_bytes());
    cell[12..].copy_from_slice(&tag.to_le_bytes());
    if write_raw(top, &cell) && write_ptr(lua_state + LS_TOP, next) { 1 } else { 0 }
}

fn push_string(lua_state: usize, value: &str) -> i32 {
    let image = IMAGE_BASE.load(Ordering::Acquire);
    if !plausible_ptr(image) { return 0; }
    let push: unsafe extern "sysv64" fn(usize, *const u8, usize) =
        unsafe { std::mem::transmute(image + PUSH_LSTRING_RVA) };
    guest::exec::with_guest_fs(|| unsafe { push(lua_state, value.as_ptr(), value.len()); });
    1
}

unsafe extern "sysv64" fn get_raw(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let value = std::panic::catch_unwind(|| {
        (argument_count(lua_state) == Some(1))
            .then(|| string_arg(lua_state, 1, MAX_NAME_BYTES))
            .flatten()
            .and_then(|name| read_flag(&name))
    }).ok().flatten();
    value.map_or_else(|| push_value(lua_state, 0, 0), |text| push_string(lua_state, &text))
}

unsafe extern "sysv64" fn set_raw(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let success = std::panic::catch_unwind(|| {
        if argument_count(lua_state) != Some(2) { return false; }
        let Some(name) = string_arg(lua_state, 1, MAX_NAME_BYTES) else { return false; };
        let Some(value) = string_arg(lua_state, 2, MAX_VALUE_BYTES) else { return false; };
        write_flag(&name, &value)
    }).unwrap_or(false);
    push_value(lua_state, u64::from(success), TAG_BOOLEAN)
}

pub fn apply_performance_defaults() {
    const FLAGS: &[(&str, &str)] = &[
        ("FFlagDebugDisableCodegen", "false"),
        ("FFlagLuauCodegen", "true"),
        ("FFlagLuauCodegenUseFeedback", "true"),
        ("FFlagLuauCodegenAutoPromote", "true"),
        ("FFlagLuauJitInliner", "true"),
    ];
    for &(name, value) in FLAGS {
        if !write_flag(name, value) {
            crate::logging::trace::warn(&format!("performance FastFlag could not be applied: {name}={value}"));
        }
    }
}

fn classify_fflag_type(value: Option<&[u8]>) -> Option<&'static str> {
    let value = value?;
    let lower = value.to_ascii_lowercase();
    if lower == b"true" || lower == b"false" { return Some("bool"); }
    if let Some(number) = crate::native::bit::parse_number(value) {
        return Some(if number % 1.0 == 0.0 { "int" } else { "double" });
    }
    Some("string")
}

unsafe extern "sysv64" fn fflag_type_raw(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let value = crate::native::fs::bytes_arg(lua_state, 1);
    match classify_fflag_type(value.as_deref()) {
        Some(kind) => push_string(lua_state, kind),
        None => push_value(lua_state, 0, 0),
    }
}

pub fn register() -> Result<(), String> {
    let snapshot = guest::exec::ready_snapshot()?;
    if !plausible_ptr(snapshot.image_base) || !plausible_ptr(snapshot.lua_state) {
        return Err("invalid build 25104 FastFlag callback state".into());
    }
    IMAGE_BASE.store(snapshot.image_base, Ordering::Release);
    guest::exec::with_guest_fs(|| unsafe {
        let push: unsafe extern "sysv64" fn(usize, unsafe extern "sysv64" fn(usize) -> i32,
            *const c_char, i32, usize) =
            std::mem::transmute(snapshot.image_base + PUSH_CCLOSURE_RVA);
        let set: unsafe extern "sysv64" fn(usize, i32, *const c_char) =
            std::mem::transmute(snapshot.image_base + SET_FIELD_RVA);
        for (name, callback) in [
            (c"__synx_getfflag_raw", get_raw as unsafe extern "sysv64" fn(usize) -> i32),
            (c"__synx_setfflag_raw", set_raw as unsafe extern "sysv64" fn(usize) -> i32),
            (c"__synx_fflag_type_raw", fflag_type_raw),
        ] {
            push(snapshot.lua_state, callback, name.as_ptr(), 0, 0);
            set(snapshot.lua_state, LUA_GLOBALSINDEX, name.as_ptr());
        }
    });
    Ok(())
}

            
           
                 

           
                                                        
                                                                                                     
                                                   
                                                                                     
                                                                     
                                           
                                                        
                                                                               
                                                                         
                                           
                                                       
                                                                            
                                           
                                                            
     

           
                                              
                                                
                                                 
                                             
                                             
                                            
                                                             
                                                            
                                                  
                                          
                                          
     

           
                                                  
                                        
                                               
                                                                                              
                                   
                                
                                          
                                           
                                                           
                                                            
                                                                           
                                                       
                                                                          
                                                        
                                                           
                                                      
                                                                           
                                                         
     
 

#[cfg(test)]
mod tests {
    use super::classify_fflag_type;

    #[test]
    fn fflag_types_match_lua_classification() {
        assert_eq!(classify_fflag_type(None), None);
        assert_eq!(classify_fflag_type(Some(b"true")), Some("bool"));
        assert_eq!(classify_fflag_type(Some(b"FALSE")), Some("bool"));
        assert_eq!(classify_fflag_type(Some(b"123")), Some("int"));
        assert_eq!(classify_fflag_type(Some(b"1.5")), Some("double"));
        assert_eq!(classify_fflag_type(Some(b"1e3")), Some("int"));
        assert_eq!(classify_fflag_type(Some(b"0x10")), Some("int"));
        assert_eq!(classify_fflag_type(Some(b"nan")), Some("double"));
        assert_eq!(classify_fflag_type(Some(b"inf")), Some("double"));
        assert_eq!(classify_fflag_type(Some(b"hello")), Some("string"));
        assert_eq!(classify_fflag_type(Some(b"")), Some("string"));
        assert_eq!(classify_fflag_type(Some(b"\xff\xfe")), Some("string"));
    }
}

/// Former `-- @wrapper fflag.WRAPPER` block, now owned by this module.
pub(crate) const WRAPPER_SOURCE: &str = r#"local natives = rawget(getgenv(), "__synx_natives")
assert(type(natives) == "table" and type(__synx_getfflag_raw) == "function"
    and type(__synx_setfflag_raw) == "function", "FastFlag provider registration failed")
rawset(natives, "getfflag", __synx_getfflag_raw)
rawset(natives, "setfflag", __synx_setfflag_raw)
function getfflag(name)
    local value = __synx_getfflag_raw(name)
    assert(value ~= nil, "FastFlag is unknown or its storage is unsupported")
    return value
end
function setfflag(name, value)
    assert(type(value) == "string", "setfflag expects a string value")
    assert(__synx_setfflag_raw(name, value),
        "FastFlag is unknown, its value is invalid, or its storage is unsupported")
    return true
end"#;