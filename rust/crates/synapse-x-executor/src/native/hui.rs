                                                                        
   
                                                                            
                                                                            
                                                                           
                                                                 

use std::arch::asm;
use std::ffi::c_char;
use std::sync::atomic::{AtomicUsize, Ordering};

use guest::layout::{CHILD_SLOT_STRIDE, HOLDER_BEGIN, HOLDER_END, INSTANCE_CHILDREN_HOLDER,
    LS_BASE, LS_STACK_LAST, LS_TOP, TAG_BOOLEAN, TVALUE_STRIDE};
use guest::memory::{plausible_ptr, read_ptr, read_u8, read_u32, write_ptr, write_raw};

use crate::native::support;

const PUSH_CCLOSURE_RVA: usize = 0x236_554f;
const SET_FIELD_RVA: usize = 0x236_4694;
const PUSH_INSTANCE_RVA: usize = 0x236_c332;
const LUA_GLOBALSINDEX: i32 = -10002;
const TAG_USERDATA: u32 = 8;
const TAG_LIGHTUSERDATA: u32 = 2;
const UDATA_LENGTH: usize = 4;
const UDATA_INSTANCE: usize = 0x10;
const MAX_CHILD_SLOTS: usize = 4096;
static IMAGE_BASE: AtomicUsize = AtomicUsize::new(0);
static HIDDEN_HOLDER: AtomicUsize = AtomicUsize::new(0);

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

fn core_gui_screen_gui() -> Option<[usize; 2]> {
    let mut guest = guest::Guest::new();
                                                                              
                                                                               
    if !guest.attach_at(IMAGE_BASE.load(Ordering::Acquire)) { return None; }
    let core_gui = guest.find_child_by_class(guest.data_model(), "CoreGui");
    if !guest.is_instance(core_gui) { return None; }
    let holder = read_ptr(core_gui + INSTANCE_CHILDREN_HOLDER).filter(|&p| plausible_ptr(p))?;
    let begin = read_ptr(holder + HOLDER_BEGIN).filter(|&p| plausible_ptr(p))?;
    let end = read_ptr(holder + HOLDER_END).filter(|&p| plausible_ptr(p))?;
    if end <= begin || (end - begin) % CHILD_SLOT_STRIDE != 0
        || (end - begin) / CHILD_SLOT_STRIDE > MAX_CHILD_SLOTS { return None; }
    let mut first_screen_gui = None;
    let mut class = String::new();
    let mut name = String::new();
    for index in 0..(end - begin) / CHILD_SLOT_STRIDE {
        let slot = begin + index * CHILD_SLOT_STRIDE;
        let Some(instance) = read_ptr(slot).filter(|&p| guest.is_instance(p)) else { continue; };
        let Some(control) = read_ptr(slot + 8).filter(|&p| plausible_ptr(p)) else { continue; };
        if guest.parent(instance) != core_gui || !guest.class_name(instance, &mut class)
            || class != "ScreenGui" { continue; }
        if first_screen_gui.is_none() { first_screen_gui = Some([instance, control]); }
        if guest.name(instance, &mut name) && name == "RobloxGui" {
            return Some([instance, control]);
        }
    }
    first_screen_gui
}

fn push_nil(lua_state: usize) -> i32 {
    let Some(top) = read_ptr(lua_state + LS_TOP) else { return 0; };
    if write_raw(top, &[0u8; TVALUE_STRIDE])
        && write_ptr(lua_state + LS_TOP, top + TVALUE_STRIDE) { 1 } else { 0 }
}

fn push_boolean(lua_state: usize, value: bool) -> i32 {
    let Some(top) = read_ptr(lua_state + LS_TOP).filter(|&p| plausible_ptr(p)) else { return 0; };
    let mut cell = [0u8; TVALUE_STRIDE];
    cell[..8].copy_from_slice(&(value as u64).to_le_bytes());
    cell[12..16].copy_from_slice(&TAG_BOOLEAN.to_le_bytes());
    if write_raw(top, &cell) && write_ptr(lua_state + LS_TOP, top + TVALUE_STRIDE) { 1 } else { 0 }
}

fn push_lightuserdata(lua_state: usize, pointer: usize) -> i32 {
    let Some(top) = read_ptr(lua_state + LS_TOP).filter(|&p| plausible_ptr(p)) else { return 0; };
    let Some(last) = read_ptr(lua_state + LS_STACK_LAST).filter(|&p| p >= top) else { return 0; };
    if last - top < TVALUE_STRIDE { return 0; }
    let mut cell = [0u8; TVALUE_STRIDE];
    cell[..8].copy_from_slice(&pointer.to_le_bytes());
    cell[12..16].copy_from_slice(&TAG_LIGHTUSERDATA.to_le_bytes());
    if write_raw(top, &cell) && write_ptr(lua_state + LS_TOP, top + TVALUE_STRIDE) { 1 } else { 0 }
}

                                                                          
                                                                               
                                                            
fn instance_argument(lua_state: usize, index: usize) -> Option<[usize; 2]> {
    let base = read_ptr(lua_state + LS_BASE).filter(|&p| plausible_ptr(p))?;
    let top = read_ptr(lua_state + LS_TOP).filter(|&p| plausible_ptr(p))?;
    let cell = base.checked_add(index.checked_mul(TVALUE_STRIDE)?)?;
    if top < cell.checked_add(TVALUE_STRIDE)? || read_u32(cell + 12)? != TAG_USERDATA {
        return None;
    }
    let userdata = read_ptr(cell).filter(|&p| plausible_ptr(p))?;
    if read_u8(userdata + 1)? != TAG_USERDATA as u8
        || read_u32(userdata + UDATA_LENGTH)? < 16 { return None; }
    let instance = read_ptr(userdata + UDATA_INSTANCE).filter(|&p| plausible_ptr(p))?;
    let control = read_ptr(userdata + UDATA_INSTANCE + 8).filter(|&p| plausible_ptr(p))?;
    if !guest::Guest::new().is_instance(instance) { return None; }
    Some([instance, control])
}

unsafe extern "sysv64" fn cloneref_raw(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let image = IMAGE_BASE.load(Ordering::Relaxed);
    let Some(pair) = instance_argument(lua_state, 0) else { return push_nil(lua_state); };
    if image == 0 { return push_nil(lua_state); }
    let push: unsafe extern "sysv64" fn(usize, *const [usize; 2]) =
        std::mem::transmute(image + PUSH_INSTANCE_RVA);
    guest::exec::with_guest_fs(|| push(lua_state, &pair));
    1
}

unsafe extern "sysv64" fn compareinstances_raw(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let left = instance_argument(lua_state, 0);
    let right = instance_argument(lua_state, 1);
    push_boolean(lua_state, matches!((left, right), (Some(a), Some(b)) if a[0] == b[0]))
}

unsafe extern "sysv64" fn cache_registry_key(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let image = IMAGE_BASE.load(Ordering::Acquire);
    match image.checked_add(PUSH_INSTANCE_RVA).filter(|&p| plausible_ptr(p)) {
        Some(key) => push_lightuserdata(lua_state, key),
        None => push_nil(lua_state),
    }
}

unsafe extern "sysv64" fn cache_instance_key(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    match instance_argument(lua_state, 0) {
        Some([instance, _]) => push_lightuserdata(lua_state, instance),
        None => push_nil(lua_state),
    }
}

unsafe extern "sysv64" fn gethui(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let image = IMAGE_BASE.load(Ordering::Relaxed);
    if image == 0 { return push_nil(lua_state); }
    let Some(pair) = core_gui_screen_gui() else { return push_nil(lua_state); };
    let push: unsafe extern "sysv64" fn(usize, *const [usize; 2]) =
        std::mem::transmute(image + PUSH_INSTANCE_RVA);
    guest::exec::with_guest_fs(|| push(lua_state, &pair));
    1
}

fn set_text_field(lua_state: usize, object: &[u8; TVALUE_STRIDE], name: &str, text: &str)
    -> Result<(), usize> {
    let Some(top) = read_ptr(lua_state + LS_TOP) else { return Err(0); };
    let Some(value) = support::push_text(lua_state, text) else { return Err(0); };
    let outcome = support::newindex_object(lua_state, object, name, &value);
    let _ = write_ptr(lua_state + LS_TOP, top);
    outcome
}

fn holder_matches(parent: Option<usize>, core: usize) -> bool {
    parent == Some(core)
}

/// The Lua `gethui`: a hidden ScreenGui under CoreGui, reused while parented.
fn holder_gui(lua_state: usize) -> Result<usize, usize> {
    let Some(game) = support::global_value(lua_state, "game") else {
        return Ok(support::push_nil(lua_state) as usize);
    };
    let Some(service_name) = support::push_text(lua_state, "CoreGui") else { return Ok(0); };
    let count = support::call_object(lua_state, &game, "GetService", &[service_name])?;
    if count < 1 { return Ok(support::push_nil(lua_state) as usize); }
    let Some(core) = support::result_cell(lua_state, 0) else {
        return Ok(support::push_nil(lua_state) as usize);
    };
    let Some(_core_keep) = support::Keep::store(lua_state, &core) else { return Ok(0); };
    let existing = HIDDEN_HOLDER.load(Ordering::Acquire);
    if existing != 0 {
        let existing_cell = support::cell_from(existing, TAG_USERDATA);
        if let Ok(Some(parent)) = support::index_object(lua_state, &existing_cell, "Parent") {
            if holder_matches(Some(support::cell_address(&parent)), support::cell_address(&core)) {
                return Ok(if support::push_cell(lua_state, &existing_cell) { 1 } else { 0 });
            }
        }
    }
    let Some(instance_table) = support::global_table(lua_state, "Instance") else {
        return Ok(support::push_nil(lua_state) as usize);
    };
    let Some(new_instance) = support::table_field_function(instance_table, "new") else {
        return Ok(support::push_nil(lua_state) as usize);
    };
    let Some(class_name) = support::push_text(lua_state, "ScreenGui") else { return Ok(0); };
    let count = support::call_lua(lua_state, new_instance, &[class_name])?;
    if count < 1 { return Ok(support::push_nil(lua_state) as usize); }
    let Some(holder) = support::result_cell(lua_state, 0) else {
        return Ok(support::push_nil(lua_state) as usize);
    };
    let holder_address = support::cell_address(&holder);
    set_text_field(lua_state, &holder, "Name", "Synapse X Hidden UI")?;
    support::newindex_object(lua_state, &holder, "ResetOnSpawn", &support::boolean_cell(false))?;
    support::newindex_object(lua_state, &holder, "Parent", &core)?;
    HIDDEN_HOLDER.store(holder_address, Ordering::Release);
    Ok(if support::push_cell(lua_state, &holder) { 1 } else { 0 })
}

unsafe extern "sysv64" fn holder_gui_native(lua_state: usize) -> i32 {
    support::finish(holder_gui(lua_state))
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
        for name in [c"gethui", c"get_hidden_ui", c"get_hidden_gui"] {
            push(snapshot.lua_state, gethui, name.as_ptr(), 0, 0);
            set(snapshot.lua_state, LUA_GLOBALSINDEX, name.as_ptr());
        }
        for (name, callback) in [
            (c"__synapse_cloneref_raw".as_ptr(), cloneref_raw as unsafe extern "sysv64" fn(usize) -> i32),
            (c"__synapse_compareinstances_raw".as_ptr(), compareinstances_raw as unsafe extern "sysv64" fn(usize) -> i32),
            (c"__synapse_instance_cache_registry_key".as_ptr(), cache_registry_key as unsafe extern "sysv64" fn(usize) -> i32),
            (c"__synapse_instance_cache_instance_key".as_ptr(), cache_instance_key as unsafe extern "sysv64" fn(usize) -> i32),
        ] {
            push(snapshot.lua_state, callback, name, 0, 0);
            set(snapshot.lua_state, LUA_GLOBALSINDEX, name);
        }
    });
    support::install(snapshot.image_base, snapshot.lua_state)?;
    let mut callbacks = support::Callbacks::new()
        .ok_or("hui callback thunk is unavailable")?;
    callbacks.publish(snapshot.lua_state, "__synx_gethui_holder_raw", holder_gui_native)
        .ok_or("gethui holder could not be installed")?;
    Ok(())
}

/// gethui with its cached hidden ScreenGui.
///
/// Startup stage `gethui`; the shared prelude state is in scope.
pub(crate) const PRELUDE_API_SOURCE: &str = r#"local hidden_ui_holder
publish("gethui", function()
    local core = game:GetService("CoreGui")
    if hidden_ui_holder and hidden_ui_holder.Parent == core then
        return hidden_ui_holder
    end
    hidden_ui_holder = Instance.new("ScreenGui")
    hidden_ui_holder.Name = "Synapse X Hidden UI"
    hidden_ui_holder.ResetOnSpawn = false
    hidden_ui_holder.Parent = core
    return hidden_ui_holder
end)"#;

#[cfg(test)]
mod tests {
    use super::holder_matches;

    #[test]
    fn the_hidden_holder_is_reused_only_under_core_gui() {
        assert!(holder_matches(Some(0x1000), 0x1000));
        assert!(!holder_matches(Some(0x2000), 0x1000));
        assert!(!holder_matches(None, 0x1000));
    }
}
