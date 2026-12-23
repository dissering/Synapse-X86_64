                                                                           
use std::{arch::asm, ffi::c_char};

use guest::{layout::{LS_BASE, LS_TOP, TAG_BOOLEAN, TAG_NUMBER, TAG_STRING, TAG_TABLE,
    TSTRING_DATA, TSTRING_LEN, TVALUE_STRIDE}, memory::{plausible_ptr, read_ptr,
    read_raw, read_u8, read_u32, write_ptr, write_raw}, reflection, Guest};

use crate::native::support;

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

fn reset_frame(lua_state: usize) {
    if let Some(base) = read_ptr(lua_state + LS_BASE) {
        let _ = write_ptr(lua_state + LS_TOP, base);
    }
}

fn pop_cells(lua_state: usize, count: usize) {
    if let Some(top) = read_ptr(lua_state + LS_TOP) {
        let _ = write_ptr(lua_state + LS_TOP, top.saturating_sub(count * TVALUE_STRIDE));
    }
}

fn lua_number(cell: &[u8; TVALUE_STRIDE]) -> Option<f64> {
    (support::cell_tag(cell) == TAG_NUMBER)
        .then(|| f64::from_bits(u64::from_le_bytes(cell[..8].try_into().unwrap())))
}

fn is_instance(lua_state: usize, cell: &[u8; TVALUE_STRIDE]) -> Result<bool, usize> {
    let Some(type_of) = support::global_function(lua_state, "typeof") else { return Ok(false); };
    let count = support::call_lua(lua_state, type_of, &[*cell])?;
    Ok(count >= 1 && support::result_cell(lua_state, 0)
        .and_then(|cell| support::string_value(&cell)).as_deref() == Some("Instance"))
}

fn instance_or_error(lua_state: usize, operation: &str) -> Result<[u8; TVALUE_STRIDE], usize> {
    let instance = support::argument_cell(lua_state, 1).unwrap_or_else(support::nil_cell);
    if !is_instance(lua_state, &instance)? {
        return Err(support::fail(lua_state, &format!("{operation} expects an Instance")) as usize);
    }
    Ok(instance)
}

/// Property read with the wrapper's `pcall(function() return x.p end)` shape.
fn safe_index(lua_state: usize, object: &[u8; TVALUE_STRIDE], name: &str)
    -> Result<Option<[u8; TVALUE_STRIDE]>, usize> {
    match support::index_object(lua_state, object, name) {
        Ok(value) => Ok(value),
        Err(address) if address == usize::MAX => Err(address),
        Err(_) => { reset_frame(lua_state); Ok(None) }
    }
}

/// Method call with the wrapper's `pcall(function() return x:m() end)` shape.
fn safe_method(lua_state: usize, object: &[u8; TVALUE_STRIDE], name: &str)
    -> Result<Option<usize>, usize> {
    match support::call_object(lua_state, object, name, &[]) {
        Ok(count) => Ok(Some(count)),
        Err(address) if address == usize::MAX => Err(address),
        Err(_) => { reset_frame(lua_state); Ok(None) }
    }
}

fn is_data_model(class: Option<&str>) -> bool {
    class == Some("DataModel")
}

fn table_length(table: usize) -> usize {
    let mut length = 0usize;
    while length < MAX_PROPERTY_NAME && support::lookup_number_field(table, length + 1).is_some() {
        length += 1;
    }
    length
}

unsafe extern "sysv64" fn getpcd_native(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    support::finish((|| -> Result<usize, usize> {
        let instance = instance_or_error(lua_state, "getpcd")?;
        let Some(gethidden) = support::global_function(lua_state, "gethiddenproperty") else {
            return Ok(0);
        };
        let Some(name) = support::push_text(lua_state, "PhysicalConfigData") else { return Ok(0); };
        support::call_lua(lua_state, gethidden, &[instance, name])
    })())
}

unsafe extern "sysv64" fn getbspval_native(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    support::finish((|| -> Result<usize, usize> {
        let instance = instance_or_error(lua_state, "getbspval")?;
        let property = match support::argument_cell(lua_state, 2) {
            None => None,
            Some(cell) if support::cell_tag(&cell) == TAG_STRING =>
                support::string_value(&cell),
            Some(_) => return Err(support::fail(lua_state,
                "getbspval expects a property string") as usize),
        };
        let Some(gethidden) = support::global_function(lua_state, "gethiddenproperty") else {
            return Ok(0);
        };
        let Some(name) = support::push_text(lua_state, property.as_deref().unwrap_or("PhysicalConfigData"))
            else { return Ok(0); };
        let count = support::call_lua(lua_state, gethidden, &[instance, name])?;
        let value = if count >= 1 { support::result_cell(lua_state, 0) } else { None };
        let hidden = if count >= 2 { support::result_cell(lua_state, 1) } else { None };
        let Some(value) = value else { return Ok(0); };
        if support::cell_tag(&value) != TAG_STRING {
            if !support::push_cell(lua_state, &value) { return Ok(0); }
            return Ok(if let Some(hidden) = hidden {
                if support::push_cell(lua_state, &hidden) { 2 } else { 1 }
            } else { 1 });
        }
        // base64encode(value) while hidden is kept across the call.
        let hidden_keep = hidden.as_ref().and_then(|cell| support::Keep::store(lua_state, cell));
        let Some(encode) = support::global_function(lua_state, "base64encode") else { return Ok(0); };
        let count = support::call_lua(lua_state, encode, &[value])?;
        if count < 1 { return Ok(0); }
        match hidden_keep.and_then(|keep| keep.get()) {
            Some(hidden) => if support::push_cell(lua_state, &hidden) { Ok(2) } else { Ok(1) },
            None => Ok(1),
        }
    })())
}

unsafe extern "sysv64" fn getspecialinfo_native(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    support::finish((|| -> Result<usize, usize> {
        let instance = support::argument_cell(lua_state, 1).unwrap_or_else(support::nil_cell);
        if !is_instance(lua_state, &instance)? {
            return Ok(support::push_nil(lua_state) as usize);
        }
        let Some(info) = support::create_table(lua_state, 0, 12) else { return Ok(0); };
        let Some(_info_keep) = support::Keep::store(lua_state, &support::table_cell(info))
            else { return Ok(0); };
        pop_cells(lua_state, 1);
        if let Some(name) = safe_index(lua_state, &instance, "Name")? {
            let _ = support::set_field_value(lua_state, info, "Name", &name);
        }
        if let Some(class) = safe_index(lua_state, &instance, "ClassName")? {
            let _ = support::set_field_value(lua_state, info, "ClassName", &class);
        }
        if let Some(count) = safe_method(lua_state, &instance, "GetFullName")? {
            if count >= 1 {
                if let Some(full) = support::result_cell(lua_state, 0) {
                    let _ = support::set_field_value(lua_state, info, "FullName", &full);
                }
            }
        }
        let identity = support::global_function(lua_state, "__synx_instance_identity_raw");
        let mut handle = None;
        let mut unique = None;
        if let Some(identity) = identity {
            match support::call_lua(lua_state, identity, &[instance]) {
                Ok(count) if count >= 1 => {
                    handle = support::result_cell(lua_state, 0);
                    if count >= 2 { unique = support::result_cell(lua_state, 1); }
                }
                Ok(_) => {}
                Err(address) if address == usize::MAX => return Err(address),
                Err(_) => reset_frame(lua_state),
            }
        }
        if let Some(handle) = handle.filter(|cell| support::cell_tag(cell) == TAG_STRING) {
            if support::string_value(&handle).is_some_and(|text| !text.is_empty()) {
                let _ = support::set_field_value(lua_state, info, "Handle", &handle);
            }
        }
        if let Some(unique) = unique.filter(|cell| support::cell_tag(cell) == TAG_STRING) {
            if support::string_value(&unique).is_some_and(|text| !text.is_empty()) {
                let _ = support::set_field_value(lua_state, info, "UniqueId", &unique);
            }
        }
        let parent = safe_index(lua_state, &instance, "Parent")?;
        let _ = support::set_field_value(lua_state, info, "IsNil", &support::boolean_cell(parent.is_none()));
        if let Some(parent) = parent.filter(|cell| is_instance_cell(lua_state, cell)) {
            let class = safe_index(lua_state, &parent, "ClassName")?;
            let service = is_data_model(class.and_then(|cell| support::string_value(&cell)).as_deref());
            let _ = support::set_field_value(lua_state, info, "IsService", &support::boolean_cell(service));
        } else {
            let _ = support::set_field_value(lua_state, info, "IsService", &support::boolean_cell(false));
        }
        if let Some(archivable) = safe_index(lua_state, &instance, "Archivable")? {
            let _ = support::set_field_value(lua_state, info, "Archivable", &archivable);
        }
        if let Some(count) = safe_method(lua_state, &instance, "GetChildren")? {
            if count >= 1 {
                if let Some(children) = support::result_cell(lua_state, 0).filter(|cell| support::cell_tag(cell) == TAG_TABLE) {
                    let length = table_length(support::cell_address(&children));
                    let _ = support::set_field_value(lua_state, info, "ChildCount", &support::number_cell(length as f64));
                }
            }
        }
        if let Some(count) = safe_method(lua_state, &instance, "GetTags")? {
            if count >= 1 {
                if let Some(tags) = support::result_cell(lua_state, 0) {
                    let _ = support::set_field_value(lua_state, info, "Tags", &tags);
                }
            }
        }
        match _info_keep.get() {
            Some(cell) => Ok(if support::push_cell(lua_state, &cell) { 1 } else { 0 }),
            None => Ok(0),
        }
    })())
}

fn is_instance_cell(lua_state: usize, cell: &[u8; TVALUE_STRIDE]) -> bool {
    is_instance(lua_state, cell).unwrap_or(false)
}

fn local_player(lua_state: usize) -> Result<Option<[u8; TVALUE_STRIDE]>, usize> {
    let Some(game) = support::global_value(lua_state, "game") else { return Ok(None); };
    let Some(players) = support::index_object(lua_state, &game, "GetService")? else { return Ok(None); };
    let Some(service) = support::push_text(lua_state, "Players") else { return Ok(None); };
    let count = support::call_lua(lua_state, support::cell_address(&players), &[game, service])?;
    if count < 1 { return Ok(None); }
    let Some(players) = support::result_cell(lua_state, 0).filter(|cell| support::cell_tag(cell) == TAG_TABLE
        || support::cell_tag(cell) == TAG_USERDATA) else { return Ok(None); };
    support::index_object(lua_state, &players, "LocalPlayer")
}

unsafe extern "sysv64" fn getsimulationradius_native(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    support::finish((|| -> Result<usize, usize> {
        let player = match local_player(lua_state) {
            Ok(player) => player,
            Err(address) if address == usize::MAX => return Err(address),
            Err(_) => { reset_frame(lua_state); None }
        };
        let Some(player) = player.filter(|cell| is_instance_cell(lua_state, cell)) else {
            let _ = support::push_number(lua_state, 0.0);
            let _ = support::push_number(lua_state, 0.0);
            return Ok(2);
        };
        let mut radius = 1000.0;
        let mut maximum = 1000.0;
        if let Some(gethidden) = support::global_function(lua_state, "gethiddenproperty") {
            for (name, slot) in [("SimulationRadius", &mut radius), ("MaximumSimulationRadius", &mut maximum)] {
                let Some(key) = support::push_text(lua_state, name) else { continue; };
                match support::call_lua(lua_state, gethidden, &[player, key]) {
                    Ok(count) if count >= 1 => if let Some(value) = support::result_cell(lua_state, 0).as_ref().and_then(lua_number) {
                        *slot = value;
                    },
                    Ok(_) => {}
                    Err(address) if address == usize::MAX => return Err(address),
                    Err(_) => reset_frame(lua_state),
                }
            }
        }
        let _ = support::push_number(lua_state, radius);
        let _ = support::push_number(lua_state, maximum);
        Ok(2)
    })())
}

unsafe extern "sysv64" fn setsimulationradius_native(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    support::finish((|| -> Result<usize, usize> {
        let Some(radius) = support::argument_cell(lua_state, 1).filter(|cell| support::cell_tag(cell) == TAG_NUMBER)
            else { return Err(support::fail(lua_state, "setsimulationradius expects a number") as usize); };
        let maximum = match support::argument_cell(lua_state, 2) {
            None => radius,
            Some(cell) if support::cell_tag(&cell) == TAG_NUMBER => cell,
            Some(_) => return Err(support::fail(lua_state, "setsimulationradius expects a number") as usize),
        };
        let player = match local_player(lua_state) {
            Ok(player) => player,
            Err(address) if address == usize::MAX => return Err(address),
            Err(_) => { reset_frame(lua_state); None }
        };
        let Some(player) = player.filter(|cell| is_instance_cell(lua_state, cell)) else { return Ok(0); };
        if let Some(sethidden) = support::global_function(lua_state, "sethiddenproperty") {
            for (name, value) in [("SimulationRadius", radius), ("MaximumSimulationRadius", maximum)] {
                let Some(key) = support::push_text(lua_state, name) else { continue; };
                match support::call_lua(lua_state, sethidden, &[player, key, value]) {
                    Ok(_) => {}
                    Err(address) if address == usize::MAX => return Err(address),
                    Err(_) => reset_frame(lua_state),
                }
            }
        }
        Ok(0)
    })())
}

#[cfg(test)]
mod tests {
    use super::{is_data_model, lua_number};
    use crate::native::support;

    #[test]
    fn data_model_class_check_matches_the_lua_comparison() {
        assert!(is_data_model(Some("DataModel")));
        assert!(!is_data_model(Some("Workspace")));
        assert!(!is_data_model(None));
    }

    #[test]
    fn lua_number_reads_only_number_cells() {
        assert_eq!(lua_number(&support::number_cell(2.5)), Some(2.5));
        assert_eq!(lua_number(&support::boolean_cell(true)), None);
        assert_eq!(lua_number(&support::nil_cell()), None);
    }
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
    support::install(snapshot.image_base, snapshot.lua_state)?;
    let mut callbacks = support::Callbacks::new()
        .ok_or("reflection callback thunk is unavailable")?;
    let getpcd = callbacks.publish(snapshot.lua_state, "getpcd", getpcd_native)
        .ok_or("getpcd could not be installed")?;
    if !support::publish_function(snapshot.lua_state, "getpcdprop", getpcd) {
        return Err("getpcdprop could not be installed".into());
    }
    for (name, callback) in [
        ("getbspval", getbspval_native as unsafe extern "sysv64" fn(usize) -> i32),
        ("getspecialinfo", getspecialinfo_native),
        ("getsimulationradius", getsimulationradius_native),
        ("setsimulationradius", setsimulationradius_native),
    ] {
        callbacks.publish(snapshot.lua_state, name, callback)
            .ok_or_else(|| format!("reflection helper {name} could not be installed"))?;
    }
    Ok(())
}
