                                                                             
                                                                              
use std::{arch::asm, ffi::c_char, sync::atomic::{AtomicUsize, Ordering}};

use guest::{Guest, layout::{INSTANCE_PRIMITIVE, LS_BASE, LS_GLOBAL, LS_TOP,
    TAG_BOOLEAN, TAG_NUMBER, TVALUE_STRIDE, WORKSPACE_WORLD},
    memory::{plausible_ptr, read_ptr, read_raw, read_u32, read_u8, write_ptr, write_raw}};

use crate::native::support;

const PUSH_CCLOSURE_RVA: usize = 0x236_554f;
const SET_FIELD_RVA: usize = 0x236_4694;
const LUA_GLOBALSINDEX: i32 = -10002;
const TOUCH_BEGIN_RVA: usize = 0x626_8670;
const TOUCH_END_RVA: usize = 0x626_86f4;
const PROMPT_TRIGGER_RVA: usize = 0x4ee_975a;
const PRIMITIVE_WORLD: usize = 0x200;
const PRIMITIVE_KIND: usize = 0x1bf;
const PRIMITIVE_TERRAIN_CONTACTS: usize = 0x270;
const TERRAIN_KIND: u8 = 5;
const TAG_USERDATA: u32 = 8;
const TAG_THREAD: u8 = 9;
const MAX_ANCESTORS: usize = 512;

static IMAGE_BASE: AtomicUsize = AtomicUsize::new(0);
static DATA_MODEL: AtomicUsize = AtomicUsize::new(0);
static GLOBAL_STATE: AtomicUsize = AtomicUsize::new(0);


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

fn verified_code(image: usize, rva: usize, expected: &[u8]) -> bool {
    let mut actual = vec![0u8; expected.len()];
    image.checked_add(rva).is_some_and(|address| read_raw(address, &mut actual))
        && actual == expected
}

fn build_verified(image: usize) -> bool {
    const BEGIN: [u8; 20] = [0x55,0x48,0x89,0xe5,0x41,0x57,0x41,0x56,0x53,0x50,
        0x48,0x85,0xff,0x74,0x61,0x48,0x89,0xf3,0x48,0x85];
    const END: [u8; 20] = [0x55,0x48,0x89,0xe5,0x41,0x57,0x41,0x56,0x53,0x50,
        0x41,0x89,0xd7,0x48,0x89,0xf3,0x49,0x89,0xfe,0x85];
    const PROMPT: [u8; 20] = [0x55,0x48,0x89,0xe5,0x41,0x57,0x41,0x56,0x41,0x54,
        0x53,0x48,0x81,0xec,0x00,0x03,0x00,0x00,0x48,0x89];
    plausible_ptr(image) && verified_code(image, TOUCH_BEGIN_RVA, &BEGIN)
        && verified_code(image, TOUCH_END_RVA, &END)
        && verified_code(image, PROMPT_TRIGGER_RVA, &PROMPT)
}

fn base_part_class(name: &str) -> bool {
    matches!(name, "Part" | "MeshPart" | "WedgePart" | "CornerWedgePart"
        | "TrussPart" | "Seat" | "VehicleSeat" | "SpawnLocation"
        | "UnionOperation" | "NegateOperation" | "IntersectOperation"
        | "Terrain" | "SkateboardPlatform" | "Platform")
}

fn belongs_to_game(guest: &Guest, mut instance: usize) -> bool {
    let model = guest.data_model();
    if model == 0 { return false; }
    for _ in 0..MAX_ANCESTORS {
        if instance == 0 { return false; }
        if instance == model { return true; }
        instance = guest.parent(instance);
    }
    false
}

fn slot(lua_state: usize, index: usize) -> Option<usize> {
    let base = read_ptr(lua_state + LS_BASE).filter(|&p| plausible_ptr(p))?;
    let top = read_ptr(lua_state + LS_TOP)?;
    let address = base.checked_add(index.checked_mul(TVALUE_STRIDE)?)?;
    (top >= address + TVALUE_STRIDE && top >= base &&
        (top - base) % TVALUE_STRIDE == 0).then_some(address)
}

fn instance_arg(lua_state: usize, index: usize, guest: &Guest) -> Result<usize, String> {
    let cell = slot(lua_state, index).ok_or("Instance argument is missing")?;
    if read_u32(cell + 12) != Some(TAG_USERDATA) {
        return Err("argument must be an Instance".into());
    }
    let userdata = read_ptr(cell).filter(|&p| plausible_ptr(p))
        .ok_or("Instance userdata is unreadable")?;
    if read_u8(userdata + 1) != Some(TAG_USERDATA as u8) ||
        read_u32(userdata + 4).is_none_or(|len| len < 8) {
        return Err("argument must be an Instance".into());
    }
    let instance = read_ptr(userdata + 0x10).filter(|&p| plausible_ptr(p))
        .ok_or("Instance pointer is unreadable")?;
    guest.is_instance(instance).then_some(instance)
        .ok_or_else(|| "argument belongs to an unavailable game session".into())
}

fn parse_touch_toggle(tag: u32, bytes: [u8; 8]) -> Option<bool> {
    // `false`/0 starts a touch, `true`/1 ends it.
    if tag == TAG_BOOLEAN { return Some(bytes[0] == 0); }
    if tag == TAG_NUMBER {
        return match f64::from_le_bytes(bytes) {
            0.0 => Some(true),
            1.0 => Some(false),
            _ => None,
        };
    }
    None
}

fn toggle_arg(lua_state: usize) -> Result<bool, String> {
    let cell = slot(lua_state, 2).ok_or("firetouchinterest toggle is missing")?;
    let tag = read_u32(cell + 12).ok_or("firetouchinterest toggle is unreadable")?;
    let mut bytes = [0u8; 8];
    if !read_raw(cell, &mut bytes) { return Err("firetouchinterest toggle is unreadable".into()); }
    parse_touch_toggle(tag, bytes)
        .ok_or_else(|| "firetouchinterest toggle must be a boolean, 0, or 1".into())
}

fn push_cell(lua_state: usize, value: u64, tag: u32) -> i32 {
    let Some(top) = read_ptr(lua_state + LS_TOP).filter(|&p| plausible_ptr(p)) else { return 0; };
    let mut cell = [0u8; TVALUE_STRIDE];
    cell[..8].copy_from_slice(&value.to_le_bytes());
    cell[12..16].copy_from_slice(&tag.to_le_bytes());
    if write_raw(top, &cell) && write_ptr(lua_state + LS_TOP, top + TVALUE_STRIDE) { 1 } else { 0 }
}

fn result(lua_state: usize, outcome: Result<(), String>) -> i32 {
    match outcome {
        Ok(()) => push_cell(lua_state, 1, TAG_BOOLEAN),
        Err(reason) => {
            if push_cell(lua_state, 0, 0) == 0 { return 0; }
            if crate::native::fs::push_bytes(lua_state, reason.as_bytes()) == 1 { 2 } else { 1 }
        }
    }
}

fn class_is(guest: &Guest, instance: usize, expected: &str) -> bool {
    let mut class = String::new();
    guest.class_name(instance, &mut class) && class == expected
}

fn base_part(guest: &Guest, instance: usize) -> bool {
    let mut class = String::new();
    guest.class_name(instance, &mut class) && base_part_class(&class)
}

fn read_i16(address: usize) -> Option<i16> {
    let mut bytes = [0u8; 2];
    read_raw(address, &mut bytes).then(|| i16::from_le_bytes(bytes))
}

fn call(image: usize, prompt: bool, first: usize, second: usize, begin: bool)
    -> Result<(), String> {
    let status: Result<(), u32> = guest::exec::with_guest_fs(|| elixir_win::guard::guarded(
        || unsafe {
            if prompt {
                let dispatch: unsafe extern "sysv64" fn(usize) =
                    std::mem::transmute(image + PROMPT_TRIGGER_RVA);
                dispatch(first);
            } else {
                let rva = if begin { TOUCH_BEGIN_RVA } else { TOUCH_END_RVA };
                let dispatch: unsafe extern "sysv64" fn(usize, usize, usize) =
                    std::mem::transmute(image + rva);
                dispatch(first, second, 0);
            }
            Ok(())
        }, Err,
    ));
    status.map_err(|code| format!("native {} dispatch faulted ({code:#x})",
        if prompt { "prompt" } else { "touch" }))
}

fn invoke(lua_state: usize, prompt: bool) -> Result<(), String> {
    let image = IMAGE_BASE.load(Ordering::Acquire);
    if image == 0 || !build_verified(image) || read_u8(lua_state + 1) != Some(TAG_THREAD)
        || read_ptr(lua_state + LS_GLOBAL) != Some(GLOBAL_STATE.load(Ordering::Acquire)) {
        return Err("touch/prompt caller belongs to an unavailable game session".into());
    }
    let mut guest = Guest::new();
    if !guest.attach_at(image) || guest.image_base() != image
        || guest.data_model() != DATA_MODEL.load(Ordering::Acquire) {
        return Err("touch/prompt caller belongs to an unavailable game session".into());
    }
    let first = instance_arg(lua_state, 0, &guest)
        .map_err(|_| "first argument must be an Instance")?;
    if prompt {
        if !class_is(&guest, first, "ProximityPrompt") {
            return Err("fireproximityprompt expects a ProximityPrompt".into());
        }
        if !class_is(&guest, guest.local_player(), "Player") {
            return Err("local Player is unavailable".into());
        }
        if !belongs_to_game(&guest, first) {
            return Err("ProximityPrompt must belong to the current game".into());
        }
        return call(image, true, first, 0, false);
    }
    let second = instance_arg(lua_state, 1, &guest)
        .map_err(|_| "firetouchinterest expects two BaseParts")?;
    if !base_part(&guest, first) || !base_part(&guest, second) {
        return Err("firetouchinterest expects two BaseParts".into());
    }
    if first == second {
        return Err("firetouchinterest expects two different BaseParts".into());
    }
    let begin = toggle_arg(lua_state)?;
    let a = read_ptr(first + INSTANCE_PRIMITIVE).filter(|&p| plausible_ptr(p))
        .ok_or("both BaseParts must belong to the current physics world")?;
    let b = read_ptr(second + INSTANCE_PRIMITIVE).filter(|&p| plausible_ptr(p))
        .ok_or("both BaseParts must belong to the current physics world")?;
    let world = read_ptr(a + PRIMITIVE_WORLD).unwrap_or(0);
    let other_world = read_ptr(b + PRIMITIVE_WORLD).unwrap_or(0);
    let current_world = read_ptr(guest.workspace() + WORKSPACE_WORLD).unwrap_or(0);
    if world == 0 || world != other_world || world != current_world {
        return Err("both BaseParts must belong to the current physics world".into());
    }
    let a_kind = read_u8(a + PRIMITIVE_KIND)
        .ok_or("invalid physics primitives for touch dispatch")?;
    let b_kind = read_u8(b + PRIMITIVE_KIND)
        .ok_or("invalid physics primitives for touch dispatch")?;
    if a_kind == TERRAIN_KIND && b_kind == TERRAIN_KIND {
        return Err("invalid physics primitives for touch dispatch".into());
    }
    if !begin && (a_kind == TERRAIN_KIND || b_kind == TERRAIN_KIND) {
        let other = if a_kind == TERRAIN_KIND { b } else { a };
        if read_i16(other + PRIMITIVE_TERRAIN_CONTACTS).is_none_or(|count| count <= 0) {
            return Err("cannot end a terrain touch that has not begun".into());
        }
    }
    call(image, false, a, b, begin)
}

unsafe extern "sysv64" fn firetouchinterest_raw(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    result(lua_state, invoke(lua_state, false))
}
unsafe extern "sysv64" fn fireproximityprompt_raw(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    result(lua_state, invoke(lua_state, true))
}

fn is_instance(lua_state: usize, cell: &[u8; TVALUE_STRIDE]) -> Result<bool, usize> {
    let Some(type_of) = support::global_function(lua_state, "typeof") else { return Ok(false); };
    let count = support::call_lua(lua_state, type_of, &[*cell])?;
    Ok(count >= 1 && support::result_cell(lua_state, 0)
        .and_then(|cell| support::string_value(&cell)).as_deref() == Some("Instance"))
}

fn is_proximity_prompt(lua_state: usize, prompt: &[u8; TVALUE_STRIDE]) -> Result<bool, usize> {
    let class = support::index_object(lua_state, prompt, "ClassName")?;
    Ok(class.and_then(|cell| support::string_value(&cell)).as_deref() == Some("ProximityPrompt"))
}

fn prompt_duration(lua_state: usize) -> Result<usize, usize> {
    let prompt = support::argument_cell(lua_state, 1).unwrap_or_else(support::nil_cell);
    if !is_instance(lua_state, &prompt)? || !is_proximity_prompt(lua_state, &prompt)? {
        return Ok(support::push_number(lua_state, 0.0) as usize);
    }
    let duration = support::index_object(lua_state, &prompt, "HoldDuration")?;
    Ok(support::push_number(lua_state, duration_or_zero(duration.as_ref())) as usize)
}

fn duration_or_zero(cell: Option<&[u8; TVALUE_STRIDE]>) -> f64 {
    match cell {
        Some(cell) if support::cell_tag(cell) == TAG_NUMBER =>
            f64::from_bits(u64::from_le_bytes(cell[..8].try_into().unwrap())),
        _ => 0.0,
    }
}

fn set_prompt_duration(lua_state: usize) -> Result<usize, usize> {
    let Some(prompt) = support::argument_cell(lua_state, 1) else { return Ok(0); };
    let Some(duration) = support::argument_cell(lua_state, 2)
        .filter(|cell| support::cell_tag(cell) == TAG_NUMBER) else { return Ok(0); };
    if !is_instance(lua_state, &prompt)? || !is_proximity_prompt(lua_state, &prompt)? {
        return Ok(0);
    }
    support::newindex_object(lua_state, &prompt, "HoldDuration", &duration)?;
    Ok(0)
}

unsafe extern "sysv64" fn get_prompt_duration_native(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    support::finish(prompt_duration(lua_state))
}

unsafe extern "sysv64" fn set_prompt_duration_native(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    support::finish(set_prompt_duration(lua_state))
}

#[cfg(test)]
mod tests {
    use super::{duration_or_zero, parse_touch_toggle};
    use crate::native::support;
    use guest::layout::{TAG_BOOLEAN, TAG_NUMBER};

    #[test]
    fn prompt_duration_keeps_numbers_and_zeroes_everything_else() {
        assert_eq!(duration_or_zero(Some(&support::number_cell(2.5))), 2.5);
        assert_eq!(duration_or_zero(Some(&support::boolean_cell(true))), 0.0);
        assert_eq!(duration_or_zero(None), 0.0);
    }

    #[test]
    fn touch_toggle_accepts_boolean_and_numeric_forms() {
        assert_eq!(parse_touch_toggle(TAG_BOOLEAN, [0; 8]), Some(true));
        assert_eq!(parse_touch_toggle(TAG_BOOLEAN, [1; 8]), Some(false));
        assert_eq!(parse_touch_toggle(TAG_NUMBER, 0.0f64.to_le_bytes()), Some(true));
        assert_eq!(parse_touch_toggle(TAG_NUMBER, 1.0f64.to_le_bytes()), Some(false));
        assert_eq!(parse_touch_toggle(TAG_NUMBER, 2.0f64.to_le_bytes()), None);
    }
}

pub fn register() -> Result<(), String> {
    let snapshot = guest::exec::ready_snapshot()?;
    if !build_verified(snapshot.image_base) {
        return Err("touch/prompt dispatch is not verified for this game build".into());
    }
    let global = read_ptr(snapshot.lua_state + LS_GLOBAL)
        .filter(|&p| plausible_ptr(p))
        .ok_or("touch/prompt global state is unavailable")?;
    let mut guest = Guest::new();
    if !guest.attach_at(snapshot.image_base) || guest.image_base() != snapshot.image_base {
        return Err("touch/prompt game session is unavailable".into());
    }
    IMAGE_BASE.store(snapshot.image_base, Ordering::Release);
    DATA_MODEL.store(guest.data_model(), Ordering::Release);
    GLOBAL_STATE.store(global, Ordering::Release);
    guest::exec::with_guest_fs(|| unsafe {
        let push: unsafe extern "sysv64" fn(usize, unsafe extern "sysv64" fn(usize) -> i32,
            *const c_char, i32, usize) = std::mem::transmute(snapshot.image_base + PUSH_CCLOSURE_RVA);
        let set: unsafe extern "sysv64" fn(usize, i32, *const c_char) =
            std::mem::transmute(snapshot.image_base + SET_FIELD_RVA);
        for (name, callback) in [
            (c"__synx_firetouchinterest_raw", firetouchinterest_raw as unsafe extern "sysv64" fn(usize) -> i32),
            (c"__synx_fireproximityprompt_raw", fireproximityprompt_raw as unsafe extern "sysv64" fn(usize) -> i32),
        ] {
            push(snapshot.lua_state, callback, name.as_ptr(), 0, 0);
            set(snapshot.lua_state, LUA_GLOBALSINDEX, name.as_ptr());
        }
    });
    support::install(snapshot.image_base, snapshot.lua_state)?;
    let mut callbacks = support::Callbacks::new()
        .ok_or("interaction callback thunk is unavailable")?;
    for (name, callback) in [
        ("getproximitypromptduration", get_prompt_duration_native as unsafe extern "sysv64" fn(usize) -> i32),
        ("setproximitypromptduration", set_prompt_duration_native),
    ] {
        callbacks.publish(snapshot.lua_state, name, callback)
            .ok_or_else(|| format!("interaction helper {name} could not be installed"))?;
    }
    Ok(())
}

            
           
                 
           
                           
                                                                                                           
     
           
                                                            
                                                                                     
                                                                                    
                                                                                   
                                                                                    
                                                                             
                                                                                 
     
           
                                                       
                                                                 
                                           
         
                                                                          
                                            
         
     
 

/// Former `-- @wrapper interaction.WRAPPER` block, now owned by this module.
pub(crate) const WRAPPER_SOURCE: &str = r#"local touch_raw = __synx_firetouchinterest_raw
local prompt_raw = __synx_fireproximityprompt_raw
function firetouchinterest(part, other, toggle)
    local ok, reason = touch_raw(part, other, toggle)
    assert(ok, reason or "firetouchinterest failed")
end
function fireproximityprompt(prompt)
    local ok, reason = prompt_raw(prompt)
    assert(ok, reason or "fireproximityprompt failed")
end"#;