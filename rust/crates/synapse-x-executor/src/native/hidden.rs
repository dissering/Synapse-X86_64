                                                                                      
   
                                                                            
                                                                                     
use std::{arch::asm, ffi::c_char, sync::atomic::{AtomicI32, AtomicUsize, Ordering}};

use guest::{layout::{LS_BASE, LS_STACK_LAST, LS_TOP, TAG_BOOLEAN, TAG_NIL,
    TAG_NUMBER, TAG_STRING, TSTRING_DATA, TSTRING_LEN, TVALUE_STRIDE},
    memory::{plausible_ptr, read_ptr, read_raw, read_u32, read_u8, write_ptr, write_raw},
    reflection, Guest};

const PUSH_CCLOSURE_RVA: usize = 0x236_554f;
const SET_FIELD_RVA: usize = 0x236_4694;
const LUA_GLOBALSINDEX: i32 = -10002;
const TAG_USERDATA: u32 = 8;
const UDATA_INSTANCE: usize = 0x10;
const MAX_PROPERTY_NAME: usize = 512;
const TYPE_BOOL: u32 = 1;
const TYPE_FLOAT: u32 = 4;
const TYPE_VECTOR3: u32 = 12;
const TYPE_COLOR3: u32 = 17;
const TYPE_COLOR3UINT8: u32 = 18;
const TYPE_BINARYSTRING: u32 = 30;
const TYPE_SHAREDSTRING: u32 = 63;
const MAX_BINARY_BYTES: usize = 16 * 1024 * 1024;
const MAX_SHAREDSTRING_BYTES: usize = 16 * 1024 * 1024;
const SHAREDSTRING_PAYLOAD: usize = 0x18;
const SHAREDSTRING_REFCOUNT: usize = 0x38;
const SHAREDSTRING_TABLE_RVA: usize = 0x74b_69b0;
const SHAREDSTRING_RELEASE_RVA: usize = 0x234_6430;
const LIBCXX_STRING_DELETE_RVA: usize = 0x1b9_dd5e;
static IMAGE_BASE: AtomicUsize = AtomicUsize::new(0);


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

#[derive(Clone, Copy)]
struct Property {
    instance: usize,
    getset: usize,
    getter: usize,
    setter: usize,
    kind: u32,
    hidden: bool,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct TripleFloat { x: f32, y: f32, z: f32 }

#[repr(C, align(8))]
struct OutBuffer([u8; 32]);

fn arguments(lua_state: usize) -> Option<(usize, String, usize)> {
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
    let mut bytes = vec![0u8; len];
    if !read_raw(text + TSTRING_DATA, &mut bytes) { return None; }
    Some((instance, String::from_utf8(bytes).ok()?, base))
}

fn property(lua_state: usize) -> Option<Property> {
    let (instance, name, _) = arguments(lua_state)?;
    let guest = Guest::new();
    let descriptor = reflection::property_descriptor(&guest, instance, &name)?;
    let kind = read_ptr(descriptor + 0x70)
        .and_then(|ptr| read_u32(ptr + 0x30))?;
    if !matches!(kind, TYPE_BOOL | TYPE_FLOAT | TYPE_VECTOR3 | TYPE_COLOR3
        | TYPE_COLOR3UINT8 | TYPE_BINARYSTRING | TYPE_SHAREDSTRING) { return None; }
    let hidden = !reflection::is_scriptable(&guest, instance, &name)?;
    let getset = read_ptr(descriptor + 0xb8).filter(|&p| plausible_ptr(p))?;
    let vtable = read_ptr(getset).filter(|&p| plausible_ptr(p))?;
    let getter = read_ptr(vtable + 0x20)?;
    let setter = read_ptr(vtable + 0x28)?;
    let image = IMAGE_BASE.load(Ordering::Relaxed);
    let end = image.checked_add(0x8000000)?;
    if !(image..end).contains(&getter) || !(image..end).contains(&setter) { return None; }
    Some(Property { instance, getset, getter, setter, kind, hidden })
}

fn cell(bits: u64, tag: u32) -> [u8; TVALUE_STRIDE] {
    let mut value = [0u8; TVALUE_STRIDE];
    value[..8].copy_from_slice(&bits.to_le_bytes());
    value[12..16].copy_from_slice(&tag.to_le_bytes());
    value
}

fn push(lua_state: usize, values: &[[u8; TVALUE_STRIDE]]) -> i32 {
    let Some(top) = read_ptr(lua_state + LS_TOP).filter(|&p| plausible_ptr(p)) else { return 0; };
    let Some(last) = read_ptr(lua_state + LS_STACK_LAST) else { return 0; };
    let Some(end) = top.checked_add(values.len() * TVALUE_STRIDE) else { return 0; };
    if end > last { return 0; }
    for (index, value) in values.iter().enumerate() {
        if !write_raw(top + index * TVALUE_STRIDE, value) { return 0; }
    }
    if write_ptr(lua_state + LS_TOP, end) { values.len() as i32 } else { 0 }
}

fn push_nil(lua_state: usize) -> i32 { push(lua_state, &[cell(0, TAG_NIL)]) }

fn read_libcxx_string(header: &[u8; 24], max: usize) -> Option<(Vec<u8>, usize)> {
    let first = header[0];
    if first & 1 == 0 {
        let len = (first >> 1) as usize;
        if len > 22 || len > max { return None; }
        return Some((header[1..1 + len].to_vec(), 0));
    }
    let len = u64::from_le_bytes(header[8..16].try_into().ok()?) as usize;
    let pointer = u64::from_le_bytes(header[16..24].try_into().ok()?) as usize;
    if len > max || !plausible_ptr(pointer) { return None; }
    let mut out = vec![0u8; len];
    if len != 0 && !read_raw(pointer, &mut out) { return None; }
    Some((out, pointer))
}

fn guarded_guest(call: impl FnOnce(), _label: &str) -> bool {
    let mut fault = 0u32;
    guest::exec::with_guest_fs(|| {
        elixir_win::guard::guarded(|| { call(); true }, |code| { fault = code; false })
    });
    fault == 0
}

fn free_libcxx_heap(pointer: usize) {
    if pointer == 0 { return; }
    let image = IMAGE_BASE.load(Ordering::Relaxed);
    if image == 0 { return; }
    let _ = guarded_guest(|| unsafe {
        let release: unsafe extern "sysv64" fn(usize) =
            std::mem::transmute(image + LIBCXX_STRING_DELETE_RVA);
        release(pointer);
    }, "libc++ string release");
}

fn release_sharedstring(record: usize, image: usize) {
    if !plausible_ptr(record) { return; }
    let count = read_u32(record + SHAREDSTRING_REFCOUNT).unwrap_or(0) as i32;
    if count <= 0 { return; }
    let atomic = unsafe { &*((record + SHAREDSTRING_REFCOUNT) as *const AtomicI32) };
    let previous = atomic.fetch_sub(1, Ordering::AcqRel);
    if previous != 1 { return; }
    let table = read_ptr(image + SHAREDSTRING_TABLE_RVA).unwrap_or(0);
    if table == 0 { return; }
    let _ = guarded_guest(|| unsafe {
        let release: unsafe extern "sysv64" fn(usize, usize) =
            std::mem::transmute(image + SHAREDSTRING_RELEASE_RVA);
        release(table, record);
    }, "SharedString release");
}

fn push_string_tuple(lua_state: usize, bytes: &[u8], hidden: bool, kind: u32) -> i32 {
    let Some(top) = read_ptr(lua_state + LS_TOP).filter(|&p| plausible_ptr(p)) else { return 0; };
    let Some(last) = read_ptr(lua_state + LS_STACK_LAST) else { return 0; };
    let Some(end) = top.checked_add(5 * TVALUE_STRIDE) else { return 0; };
    if end > last { return 0; }
    if crate::native::fs::push_bytes(lua_state, bytes) != 1 {
        let _ = write_ptr(lua_state + LS_TOP, top);
        return 0;
    }
    let Some(after_string) = read_ptr(lua_state + LS_TOP) else {
        let _ = write_ptr(lua_state + LS_TOP, top);
        return 0;
    };
    if after_string != top + TVALUE_STRIDE {
        let _ = write_ptr(lua_state + LS_TOP, top);
        return 0;
    }
    let tail = [
        cell(0, TAG_NIL),
        cell(0, TAG_NIL),
        cell(hidden as u64, TAG_BOOLEAN),
        cell((kind as f64).to_bits(), TAG_NUMBER),
    ];
    for (index, value) in tail.iter().enumerate() {
        if !write_raw(after_string + index * TVALUE_STRIDE, value) {
            let _ = write_ptr(lua_state + LS_TOP, top);
            return 0;
        }
    }
    if write_ptr(lua_state + LS_TOP, end) { 5 } else {
        let _ = write_ptr(lua_state + LS_TOP, top);
        0
    }
}

unsafe extern "sysv64" fn get_raw(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let Some(prop) = property(lua_state) else { return push_nil(lua_state); };
    let value = match prop.kind {
        TYPE_BOOL => {
            let getter: unsafe extern "sysv64" fn(usize, usize) -> u8 =
                unsafe { std::mem::transmute(prop.getter) };
            let result = guest::exec::with_guest_fs(|| unsafe { getter(prop.getset, prop.instance) });
            cell((result != 0) as u64, TAG_BOOLEAN)
        }
        TYPE_FLOAT => {
            let getter: unsafe extern "sysv64" fn(usize, usize) -> f32 =
                unsafe { std::mem::transmute(prop.getter) };
            let result = guest::exec::with_guest_fs(|| unsafe { getter(prop.getset, prop.instance) });
            cell((result as f64).to_bits(), TAG_NUMBER)
        }
        TYPE_VECTOR3 | TYPE_COLOR3 => {
            let getter: unsafe extern "sysv64" fn(usize, usize) -> TripleFloat =
                unsafe { std::mem::transmute(prop.getter) };
            let result = guest::exec::with_guest_fs(|| unsafe { getter(prop.getset, prop.instance) });
            if ![result.x, result.y, result.z].iter().all(|component| component.is_finite()) {
                return push_nil(lua_state);
            }
            return push(lua_state, &[
                cell((result.x as f64).to_bits(), TAG_NUMBER),
                cell((result.y as f64).to_bits(), TAG_NUMBER),
                cell((result.z as f64).to_bits(), TAG_NUMBER),
                cell(prop.hidden as u64, TAG_BOOLEAN),
                cell((prop.kind as f64).to_bits(), TAG_NUMBER),
            ]);
        }
        TYPE_COLOR3UINT8 => {
            let getter: unsafe extern "sysv64" fn(usize, usize) -> u32 =
                unsafe { std::mem::transmute(prop.getter) };
            let packed = guest::exec::with_guest_fs(|| unsafe {
                getter(prop.getset, prop.instance)
            });
            let r = ((packed & 0xff) as f32 / 255.0) as f64;
            let g = (((packed >> 8) & 0xff) as f32 / 255.0) as f64;
            let b = (((packed >> 16) & 0xff) as f32 / 255.0) as f64;
            return push(lua_state, &[
                cell(r.to_bits(), TAG_NUMBER),
                cell(g.to_bits(), TAG_NUMBER),
                cell(b.to_bits(), TAG_NUMBER),
                cell(prop.hidden as u64, TAG_BOOLEAN),
                cell((prop.kind as f64).to_bits(), TAG_NUMBER),
            ]);
        }
        TYPE_BINARYSTRING => {
            let mut out = OutBuffer([0u8; 32]);
            let getter: unsafe extern "sysv64" fn(*mut u8, usize, usize) -> *mut u8 =
                unsafe { std::mem::transmute(prop.getter) };
            guest::exec::with_guest_fs(|| unsafe {
                getter(out.0.as_mut_ptr(), prop.getset, prop.instance);
            });
            let header: [u8; 24] = match out.0[..24].try_into() { Ok(h) => h, Err(_) => return push_nil(lua_state) };
            let Some((bytes, heap)) = read_libcxx_string(&header, MAX_BINARY_BYTES) else {
                return push_nil(lua_state);
            };
            free_libcxx_heap(heap);
            return push_string_tuple(lua_state, &bytes, prop.hidden, prop.kind);
        }
        TYPE_SHAREDSTRING => {
            let mut out = OutBuffer([0u8; 32]);
            let getter: unsafe extern "sysv64" fn(*mut u8, usize, usize) -> *mut u8 =
                unsafe { std::mem::transmute(prop.getter) };
            guest::exec::with_guest_fs(|| unsafe {
                getter(out.0.as_mut_ptr(), prop.getset, prop.instance);
            });
            let record = u64::from_le_bytes(out.0[..8].try_into().unwrap()) as usize;
            let image = IMAGE_BASE.load(Ordering::Relaxed);
            let mut header = [0u8; 24];
            let parsed = if plausible_ptr(record)
                && read_raw(record + SHAREDSTRING_PAYLOAD, &mut header) {
                read_libcxx_string(&header, MAX_SHAREDSTRING_BYTES)
            } else { None };
            if plausible_ptr(record) { release_sharedstring(record, image); }
            let Some((bytes, _)) = parsed else { return push_nil(lua_state); };
            return push_string_tuple(lua_state, &bytes, prop.hidden, prop.kind);
        }
        _ => return push_nil(lua_state),
    };
    push(lua_state, &[value, cell(0, TAG_NIL), cell(0, TAG_NIL),
        cell(prop.hidden as u64, TAG_BOOLEAN),
        cell((prop.kind as f64).to_bits(), TAG_NUMBER)])
}

unsafe extern "sysv64" fn set_raw(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let Some(prop) = property(lua_state) else { return push_nil(lua_state); };
    let (_, _, base) = match arguments(lua_state) { Some(value) => value, None => return push_nil(lua_state) };
    let Some(top) = read_ptr(lua_state + LS_TOP) else { return push_nil(lua_state); };
    let value_slot = base + 2 * TVALUE_STRIDE;
    if top < value_slot + TVALUE_STRIDE { return push_nil(lua_state); }
    match prop.kind {
        TYPE_BOOL => {
            if read_u32(value_slot + 12) != Some(TAG_BOOLEAN) { return push_nil(lua_state); }
            let value = read_u8(value_slot).unwrap_or(0);
            let setter: unsafe extern "sysv64" fn(usize, usize, *const u8) =
                unsafe { std::mem::transmute(prop.setter) };
            guest::exec::with_guest_fs(|| unsafe { setter(prop.getset, prop.instance, &value) });
        }
        TYPE_FLOAT => {
            if read_u32(value_slot + 12) != Some(TAG_NUMBER) { return push_nil(lua_state); }
            let bits = match read_ptr(value_slot) { Some(bits) => bits, None => return push_nil(lua_state) };
            let number = f64::from_bits(bits as u64);
            if !number.is_finite() || number.abs() > f32::MAX as f64 { return push_nil(lua_state); }
            let value = number as f32;
            let setter: unsafe extern "sysv64" fn(usize, usize, *const f32) =
                unsafe { std::mem::transmute(prop.setter) };
            guest::exec::with_guest_fs(|| unsafe { setter(prop.getset, prop.instance, &value) });
        }
        TYPE_VECTOR3 | TYPE_COLOR3 => {
            let end = match value_slot.checked_add(4 * TVALUE_STRIDE) {
                Some(end) if top >= end => end,
                _ => return push_nil(lua_state),
            };
            let _ = end;
            let mut values = [0f32; 3];
            for (index, component) in values.iter_mut().enumerate() {
                let slot = value_slot + index * TVALUE_STRIDE;
                if read_u32(slot + 12) != Some(TAG_NUMBER) { return push_nil(lua_state); }
                let Some(bits) = read_ptr(slot) else { return push_nil(lua_state); };
                let number = f64::from_bits(bits as u64);
                if !number.is_finite() || number.abs() > f32::MAX as f64 { return push_nil(lua_state); }
                *component = number as f32;
            }
            let kind_slot = value_slot + 3 * TVALUE_STRIDE;
            if read_u32(kind_slot + 12) != Some(TAG_NUMBER) { return push_nil(lua_state); }
            let Some(bits) = read_ptr(kind_slot) else { return push_nil(lua_state); };
            if f64::from_bits(bits as u64) != prop.kind as f64 { return push_nil(lua_state); }
            let value = TripleFloat { x: values[0], y: values[1], z: values[2] };
            let setter: unsafe extern "sysv64" fn(usize, usize, *const TripleFloat) =
                unsafe { std::mem::transmute(prop.setter) };
            guest::exec::with_guest_fs(|| unsafe { setter(prop.getset, prop.instance, &value) });
        }
        _ => return push_nil(lua_state),
    }
    push(lua_state, &[cell(prop.hidden as u64, TAG_BOOLEAN)])
}

pub fn register() -> Result<(), String> {
    let snapshot = guest::exec::ready_snapshot()?;
    IMAGE_BASE.store(snapshot.image_base, Ordering::Relaxed);
    guest::exec::with_guest_fs(|| unsafe {
        let push: unsafe extern "sysv64" fn(usize, unsafe extern "sysv64" fn(usize) -> i32,
            *const c_char, i32, usize) =
            std::mem::transmute(snapshot.image_base + PUSH_CCLOSURE_RVA);
        let set: unsafe extern "sysv64" fn(usize, i32, *const c_char) =
            std::mem::transmute(snapshot.image_base + SET_FIELD_RVA);
        for (name, callback) in [
            (c"__synapse_gethiddenproperty_raw", get_raw as unsafe extern "sysv64" fn(usize) -> i32),
            (c"__synapse_sethiddenproperty_raw", set_raw as unsafe extern "sysv64" fn(usize) -> i32),
        ] {
            push(snapshot.lua_state, callback, name.as_ptr(), 0, 0);
            set(snapshot.lua_state, LUA_GLOBALSINDEX, name.as_ptr());
        }
    });
    Ok(())
}

/// Former `-- @wrapper hidden.WRAPPER` block, now owned by this module.
pub(crate) const WRAPPER_SOURCE: &str = r#"local property_info_raw = __synapse_property_info_raw
local set_scriptable_raw = setscriptable
local function toggle_property_scriptable(instance, property, enabled)
    local ok, result = pcall(set_scriptable_raw, instance, property, enabled)
    return ok and result == true
end
function gethiddenproperty(instance, property)
    assert(type(property) == "string",
        "gethiddenproperty expects an Instance and property name")
    local exists, scriptable, kind = property_info_raw(instance, property)
    if exists ~= true then
        error("gethiddenproperty: property or type is unavailable", 2)
    end
    local hidden = scriptable ~= true
    if kind == 18 or kind == 30 or kind == 63 then
        local value, second, third, rawHidden, rawKind =
            __synapse_gethiddenproperty_raw(instance, property)
        if value == nil then
            error("gethiddenproperty: can't get value (Unable to get property "
                .. property .. ")", 2)
        end
        if rawKind == 18 then
            return Color3.new(value, second, third), rawHidden == true
        end
        return value, rawHidden == true
    end
    if hidden and not toggle_property_scriptable(instance, property, true) then
        error("gethiddenproperty: property or type is unavailable", 2)
    end
    local ok, value = pcall(function() return instance[property] end)
    if hidden then pcall(set_scriptable_raw, instance, property, false) end
    if not ok then
        error("gethiddenproperty: can't get value (" .. tostring(value) .. ")", 2)
    end
    return value, hidden
end
function sethiddenproperty(instance, property, value)
    assert(type(property) == "string",
        "sethiddenproperty expects an Instance and property name")
    local exists, scriptable = property_info_raw(instance, property)
    if exists ~= true then
        error("sethiddenproperty: property, type, or value is unavailable", 2)
    end
    local hidden = scriptable ~= true
    if hidden and not toggle_property_scriptable(instance, property, true) then
        error("sethiddenproperty: property, type, or value is unavailable", 2)
    end
    local ok = pcall(function() instance[property] = value end)
    if hidden then pcall(set_scriptable_raw, instance, property, false) end
    if not ok then
        error("sethiddenproperty: property, type, or value is unavailable", 2)
    end
    return hidden
end"#;