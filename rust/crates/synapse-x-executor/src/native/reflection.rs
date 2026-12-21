                                                                           
use std::{arch::asm, ffi::c_char};

use guest::{layout::{LS_BASE, LS_TOP, TAG_BOOLEAN, TAG_NUMBER, TAG_STRING, TSTRING_DATA,
    TSTRING_LEN, TVALUE_STRIDE}, memory::{plausible_ptr, read_ptr, read_raw, read_u8,
    read_u32, write_ptr, write_raw}, reflection, Guest};

const PUSH_CCLOSURE_RVA: usize = 0x236_554f;
const SET_FIELD_RVA: usize = 0x236_4694;
const LUA_GLOBALSINDEX: i32 = -10002;
const TAG_USERDATA: u32 = 8;
const UDATA_INSTANCE: usize = 0x10;
const MAX_PROPERTY_NAME: usize = 512;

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

fn args(lua_state: usize) -> Option<(usize, String)> {
    let base = read_ptr(lua_state + LS_BASE).filter(|&p| plausible_ptr(p))?;
    let top = read_ptr(lua_state + LS_TOP)?;
    if top < base + 2 * TVALUE_STRIDE || read_u32(base + 12)? != TAG_USERDATA
        || read_u32(base + TVALUE_STRIDE + 12)? != TAG_STRING { return None; }
    let userdata = read_ptr(base).filter(|&p| plausible_ptr(p))?;
    if read_u8(userdata + 1)? != TAG_USERDATA as u8 { return None; }
    let instance = read_ptr(userdata + UDATA_INSTANCE).filter(|&p| plausible_ptr(p))?;
    let text = read_ptr(base + TVALUE_STRIDE).filter(|&p| plausible_ptr(p))?;
    let len = read_u32(text + TSTRING_LEN)? as usize;
    if len == 0 || len > MAX_PROPERTY_NAME { return None; }
    let mut bytes = vec![0; len];
    if !read_raw(text + TSTRING_DATA, &mut bytes) { return None; }
    let name = String::from_utf8(bytes).ok()?;
    Some((instance, name))
}

fn push_bool(lua_state: usize, value: bool) -> i32 {
    let Some(top) = read_ptr(lua_state + LS_TOP).filter(|&p| plausible_ptr(p)) else { return 0; };
    let mut cell = [0u8; TVALUE_STRIDE];
    cell[..8].copy_from_slice(&(value as u64).to_le_bytes());
    cell[12..16].copy_from_slice(&TAG_BOOLEAN.to_le_bytes());
    if write_raw(top, &cell) && write_ptr(lua_state + LS_TOP, top + TVALUE_STRIDE) { 1 } else { 0 }
}

fn push_number(lua_state: usize, value: f64) -> i32 {
    let Some(top) = read_ptr(lua_state + LS_TOP).filter(|&p| plausible_ptr(p)) else { return 0; };
    let mut cell = [0u8; TVALUE_STRIDE];
    cell[..8].copy_from_slice(&value.to_bits().to_le_bytes());
    cell[12..16].copy_from_slice(&TAG_NUMBER.to_le_bytes());
    if write_raw(top, &cell) && write_ptr(lua_state + LS_TOP, top + TVALUE_STRIDE) { 1 } else { 0 }
}

unsafe extern "sysv64" fn property_info(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let status = args(lua_state).and_then(|(instance, name)| {
        let guest = Guest::new();
        let scriptable = reflection::is_scriptable(&guest, instance, &name)?;
        let kind = reflection::property_kind(&guest, instance, &name).unwrap_or(0);
        Some((true, scriptable, kind))
    });
    let (exists, scriptable, kind) = status.unwrap_or((false, false, 0));
    if push_bool(lua_state, exists) == 0 { return 0; }
    if push_bool(lua_state, scriptable) == 0 { return 0; }
    if push_number(lua_state, kind as f64) == 0 { return 0; }
    3
}

unsafe extern "sysv64" fn isscriptable(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let value = args(lua_state)
        .and_then(|(instance, name)| reflection::is_scriptable(&Guest::new(), instance, &name))
        .unwrap_or(false);
    push_bool(lua_state, value)
}

fn instance_argument(lua_state: usize) -> Option<usize> {
    let base = read_ptr(lua_state + LS_BASE).filter(|&p| plausible_ptr(p))?;
    let top = read_ptr(lua_state + LS_TOP)?;
    if top < base + TVALUE_STRIDE || read_u32(base + 12)? != TAG_USERDATA { return None; }
    let userdata = read_ptr(base).filter(|&p| plausible_ptr(p))?;
    if read_u8(userdata + 1)? != TAG_USERDATA as u8 { return None; }
    read_ptr(userdata + UDATA_INSTANCE).filter(|&p| plausible_ptr(p))
}

unsafe extern "sysv64" fn property_names_raw(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let Some(instance) = instance_argument(lua_state) else {
        return crate::native::fs::push_bytes(lua_state, b"");
    };
    let names = reflection::property_names(&Guest::new(), instance);
    crate::native::fs::push_bytes(lua_state, names.join("\n").as_bytes())
}

unsafe extern "sysv64" fn setscriptable(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let base = match read_ptr(lua_state + LS_BASE).filter(|&p| plausible_ptr(p)) { Some(v) => v, None => return push_bool(lua_state, false) };
    let top = read_ptr(lua_state + LS_TOP).unwrap_or(0);
    if top < base + 3 * TVALUE_STRIDE { return push_bool(lua_state, false); }
    let success = args(lua_state).and_then(|(instance, name)| {
        if read_u32(base + 2 * TVALUE_STRIDE + 12)? != TAG_BOOLEAN { return None; }
        let scriptable = read_u8(base + 2 * TVALUE_STRIDE).unwrap_or(0) != 0;
        reflection::set_scriptable(&Guest::new(), instance, &name, scriptable)
    }).is_some();
    push_bool(lua_state, success)
}

fn push_nil(lua_state: usize) -> i32 {
    let Some(top) = read_ptr(lua_state + LS_TOP).filter(|&p| plausible_ptr(p)) else { return 0; };
    if write_raw(top, &[0u8; TVALUE_STRIDE]) && write_ptr(lua_state + LS_TOP, top + TVALUE_STRIDE) { 1 } else { 0 }
}

unsafe extern "sysv64" fn instance_identity_raw(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let Some(instance) = instance_argument(lua_state) else { return push_nil(lua_state); };
    if !Guest::new().is_instance(instance) { return push_nil(lua_state); }
    let handle = format!("0x{instance:X}");
    let _ = crate::native::fs::push_bytes(lua_state, handle.as_bytes());
    let mut unique = String::new();
    let mut raw = [0u8; 16];
    if instance.checked_add(0x30).is_some_and(|address| read_raw(address, &mut raw)) {
        let lo = u64::from_le_bytes(raw[..8].try_into().unwrap());
        let hi = u64::from_le_bytes(raw[8..].try_into().unwrap());
        unique = format!("{hi:016X}{lo:016X}");
    }
    let _ = crate::native::fs::push_bytes(lua_state, unique.as_bytes());
    2
}

pub fn register() -> Result<(), String> {
    let snapshot = guest::exec::ready_snapshot()?;
    guest::exec::with_guest_fs(|| unsafe {
        let push: unsafe extern "sysv64" fn(usize, unsafe extern "sysv64" fn(usize) -> i32,
            *const c_char, i32, usize) =
            std::mem::transmute(snapshot.image_base + PUSH_CCLOSURE_RVA);
        let set: unsafe extern "sysv64" fn(usize, i32, *const c_char) =
            std::mem::transmute(snapshot.image_base + SET_FIELD_RVA);
        for name in [c"isscriptable", c"is_scriptable"] {
            push(snapshot.lua_state, isscriptable, name.as_ptr(), 0, 0);
            set(snapshot.lua_state, LUA_GLOBALSINDEX, name.as_ptr());
        }
        for name in [c"setscriptable", c"set_scriptable"] {
            push(snapshot.lua_state, setscriptable, name.as_ptr(), 0, 0);
            set(snapshot.lua_state, LUA_GLOBALSINDEX, name.as_ptr());
        }
        push(snapshot.lua_state, property_info, c"__synapse_property_info_raw".as_ptr(), 0, 0);
        set(snapshot.lua_state, LUA_GLOBALSINDEX, c"__synapse_property_info_raw".as_ptr());
        push(snapshot.lua_state, property_names_raw, c"__synx_property_names".as_ptr(), 0, 0);
        set(snapshot.lua_state, LUA_GLOBALSINDEX, c"__synx_property_names".as_ptr());
        push(snapshot.lua_state, instance_identity_raw, c"__synx_instance_identity_raw".as_ptr(), 0, 0);
        set(snapshot.lua_state, LUA_GLOBALSINDEX, c"__synx_instance_identity_raw".as_ptr());
    });
    Ok(())
}
