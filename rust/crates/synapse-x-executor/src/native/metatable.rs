                                                                           
                                                                           
                                                                         

use std::arch::asm;
use std::ffi::c_char;
use std::sync::atomic::{AtomicUsize, Ordering};

use guest::layout::{LS_BASE, LS_TOP, TAG_BOOLEAN, TAG_FUNCTION, TAG_NIL, TAG_TABLE, TVALUE_STRIDE};
use guest::memory::{plausible_ptr, read_ptr, read_u32, read_u8};

use crate::native::support;

const LUA_GLOBALSINDEX: i32 = -10002;
const PUSH_CCLOSURE_RVA: usize = 0x236_554f;
const SET_FIELD_RVA: usize = 0x236_4694;
const PUSH_VALUE_RVA: usize = 0x236_45cc;
const PUSH_NIL_RVA: usize = 0x236_66d2;
const GET_METATABLE_RVA: usize = 0x236_5ef0;
const SET_METATABLE_RVA: usize = 0x236_5e24;
const SET_READONLY_RVA: usize = 0x236_5b8c;
const TABLE_READONLY_OFFSET: usize = 6;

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

fn argument(lua_state: usize, index: usize) -> Option<(usize, u32)> {
    let base = read_ptr(lua_state + LS_BASE)?;
    let top = read_ptr(lua_state + LS_TOP)?;
    let cell = base.checked_add(index.checked_sub(1)?.checked_mul(TVALUE_STRIDE)?)?;
    if cell >= top { return None; }
    Some((cell, read_u32(cell + 12)?))
}

unsafe extern "sysv64" fn getrawmetatable(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    if argument(lua_state, 1).is_none() { return 0; }
    let image = IMAGE_BASE.load(Ordering::Acquire);
    let get: unsafe extern "sysv64" fn(usize, i32) -> i32 = unsafe { std::mem::transmute(image + GET_METATABLE_RVA) };
    let nil: unsafe extern "sysv64" fn(usize) = unsafe { std::mem::transmute(image + PUSH_NIL_RVA) };
    guest::exec::with_guest_fs(|| unsafe {
        if get(lua_state, 1) == 0 { nil(lua_state); }
    });
    1
}

unsafe extern "sysv64" fn setreadonly(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let Some((cell, TAG_TABLE)) = argument(lua_state, 1) else { return 0; };
    let Some((flag_cell, TAG_BOOLEAN)) = argument(lua_state, 2) else { return 0; };
    let Some(table) = read_ptr(cell).filter(|&ptr| plausible_ptr(ptr)) else { return 0; };
    let Some(current) = read_u8(table + TABLE_READONLY_OFFSET) else { return 0; };
    let Some(flag) = read_u8(flag_cell) else { return 0; };
    if current > 3 { return 0; }
    let image = IMAGE_BASE.load(Ordering::Acquire);
    let set: unsafe extern "sysv64" fn(usize, usize, i32) = unsafe { std::mem::transmute(image + SET_READONLY_RVA) };
    guest::exec::with_guest_fs(|| unsafe { set(lua_state, table, i32::from(flag != 0)) });
    0
}

unsafe extern "sysv64" fn setrawmetatable(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    if argument(lua_state, 1).is_none() { return 0; }
    let Some((_, tag)) = argument(lua_state, 2) else { return 0; };
    if tag != TAG_TABLE && tag != TAG_NIL { return 0; }
    let image = IMAGE_BASE.load(Ordering::Acquire);
    let push: unsafe extern "sysv64" fn(usize, i32) = unsafe { std::mem::transmute(image + PUSH_VALUE_RVA) };
    let set: unsafe extern "sysv64" fn(usize, i32) -> i32 = unsafe { std::mem::transmute(image + SET_METATABLE_RVA) };
    guest::exec::with_guest_fs(|| unsafe { push(lua_state, 2); set(lua_state, 1); push(lua_state, 1); });
    1
}

fn truthy(cell: Option<support::Cell>) -> bool {
    cell.is_some_and(|cell| {
        let tag = support::cell_tag(&cell);
        tag != TAG_NIL && !(tag == TAG_BOOLEAN && cell[0] == 0)
    })
}

fn fail(lua_state: usize, message: &str) -> i32 { support::fail(lua_state, message) }

fn metatable_of(lua_state: usize, object: &support::Cell) -> Option<support::Cell> {
    let pcall = support::global_function(lua_state, "pcall")?;
    let getraw = support::global_function(lua_state, "getrawmetatable")?;
    let count = support::call_lua(lua_state, pcall,
        &[support::function_cell(getraw), *object]).ok()?;
    if count < 2 || !support::result_boolean(lua_state, 0) { return None; }
    support::result_cell(lua_state, 1).filter(|cell| support::cell_tag(cell) == TAG_TABLE)
}

fn string_argument(lua_state: usize, index: usize, message: &str) -> Result<String, i32> {
    let cell = support::argument_cell(lua_state, index).ok_or_else(|| fail(lua_state, message))?;
    support::string_value(&cell).ok_or_else(|| fail(lua_state, message))
}

fn table_argument(lua_state: usize, index: usize, message: &str) -> Result<support::Cell, i32> {
    let cell = support::argument_cell(lua_state, index).ok_or_else(|| fail(lua_state, message))?;
    if support::cell_tag(&cell) != TAG_TABLE { return Err(fail(lua_state, message)); }
    Ok(cell)
}

unsafe extern "sysv64" fn getmetafield_native(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let field = match string_argument(lua_state, 2, "getmetafield expects a string field") {
        Ok(field) => field, Err(error) => return error,
    };
    let object = support::argument_cell(lua_state, 1).unwrap_or_else(support::nil_cell);
    let Some(metatable) = metatable_of(lua_state, &object) else {
        return support::push_nil(lua_state);
    };
    match support::lookup_string_field(support::cell_address(&metatable), &field) {
        Some((value, tag)) => if support::push_cell(lua_state, &support::cell_from(value, tag)) { 1 } else { 0 },
        None => support::push_nil(lua_state),
    }
}

unsafe extern "sysv64" fn hasmetafield_native(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let _field = match string_argument(lua_state, 2, "hasmetafield expects a string field") {
        Ok(field) => field, Err(error) => return error,
    };
    let object = support::argument_cell(lua_state, 1).unwrap_or_else(support::nil_cell);
    let Some(getmetafield) = support::global_function(lua_state, "getmetafield") else {
        return support::push_boolean(lua_state, false);
    };
    match support::call_lua(lua_state, getmetafield, &[object,
        support::argument_cell(lua_state, 2).unwrap_or_else(support::nil_cell)]) {
        Ok(count) => support::push_boolean(lua_state,
            count >= 1 && support::result_cell(lua_state, 0)
                .is_some_and(|cell| support::cell_tag(&cell) != TAG_NIL)),
        Err(address) => support::finish(Err(address)),
    }
}

unsafe extern "sysv64" fn hasmetatable_native(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let object = support::argument_cell(lua_state, 1).unwrap_or_else(support::nil_cell);
    support::push_boolean(lua_state, metatable_of(lua_state, &object).is_some())
}

unsafe extern "sysv64" fn restoremetamethod_native(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let method = match string_argument(lua_state, 2, "restoremetamethod expects a string method") {
        Ok(method) => method, Err(error) => return error,
    };
    let object = support::argument_cell(lua_state, 1).unwrap_or_else(support::nil_cell);
    let Some(metatable) = metatable_of(lua_state, &object) else {
        return fail(lua_state, "object has no metatable");
    };
    let target = support::lookup_string_field(support::cell_address(&metatable), &method);
    let Some((target, _)) = target.filter(|(_, tag)| tag & support::TAG_MASK == TAG_FUNCTION)
        else { return fail(lua_state, "metamethod is not a function"); };
    let Some(restore) = support::global_function(lua_state, "restorefunction") else { return 0; };
    match support::call_lua(lua_state, restore, &[support::function_cell(target)]) {
        Ok(_) => 0,
        Err(_) => support::finish(Err(0)),
    }
}

unsafe extern "sysv64" fn iswritable_native(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let object = match table_argument(lua_state, 1, "iswritable expects a table") {
        Ok(object) => object, Err(error) => return error,
    };
    let Some(isreadonly) = support::global_function(lua_state, "isreadonly") else {
        return support::push_boolean(lua_state, true);
    };
    match support::call_lua(lua_state, isreadonly, &[object]) {
        Ok(count) => support::push_boolean(lua_state,
            !(count >= 1 && truthy(support::result_cell(lua_state, 0)))),
        Err(address) => support::finish(Err(address)),
    }
}

unsafe extern "sysv64" fn makewritable_native(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let object = match table_argument(lua_state, 1, "makewritable expects a table") {
        Ok(object) => object, Err(error) => return error,
    };
    let Some(setreadonly) = support::global_function(lua_state, "setreadonly") else { return 0; };
    if let Err(address) = support::call_lua(lua_state, setreadonly,
        &[object, support::boolean_cell(false)]) {
        return support::finish(Err(address));
    }
    if support::push_cell(lua_state, &object) { 1 } else { 0 }
}

unsafe extern "sysv64" fn isprotected_native(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let object = match table_argument(lua_state, 1, "isprotected expects a table") {
        Ok(object) => object, Err(error) => return error,
    };
    let Some(isreadonly) = support::global_function(lua_state, "isreadonly") else {
        return support::push_boolean(lua_state, false);
    };
    match support::call_lua(lua_state, isreadonly, &[object]) {
        Ok(count) if count >= 1 && truthy(support::result_cell(lua_state, 0)) =>
            return support::push_boolean(lua_state, true),
        Ok(_) => {}
        Err(address) => return support::finish(Err(address)),
    }
    let Some(metatable) = metatable_of(lua_state, &object) else {
        return support::push_boolean(lua_state, false);
    };
    match support::call_lua(lua_state, isreadonly, &[metatable]) {
        Ok(count) if count >= 1 && truthy(support::result_cell(lua_state, 0)) =>
            return support::push_boolean(lua_state, true),
        Ok(_) => {}
        Err(address) => return support::finish(Err(address)),
    }
    support::push_boolean(lua_state,
        support::lookup_string_field(support::cell_address(&metatable), "__metatable").is_some())
}

pub fn register() -> Result<(), String> {
    let snapshot = guest::exec::ready_snapshot()?;
    IMAGE_BASE.store(snapshot.image_base, Ordering::Release);
    guest::exec::with_guest_fs(|| unsafe {
        let push: unsafe extern "sysv64" fn(usize, unsafe extern "sysv64" fn(usize) -> i32, *const c_char, i32, usize) =
            std::mem::transmute(snapshot.image_base + PUSH_CCLOSURE_RVA);
        let set: unsafe extern "sysv64" fn(usize, i32, *const c_char) =
            std::mem::transmute(snapshot.image_base + SET_FIELD_RVA);
        for (name, callback) in [
            (c"getrawmetatable", getrawmetatable as unsafe extern "sysv64" fn(usize) -> i32),
            (c"setreadonly", setreadonly as unsafe extern "sysv64" fn(usize) -> i32),
            (c"setrawmetatable", setrawmetatable as unsafe extern "sysv64" fn(usize) -> i32),
        ] {
            push(snapshot.lua_state, callback, name.as_ptr(), 0, 0);
            set(snapshot.lua_state, LUA_GLOBALSINDEX, name.as_ptr());
        }
        Ok::<(), String>(())
    })?;
    support::install(snapshot.image_base, snapshot.lua_state)?;
    let mut callbacks = support::Callbacks::new()
        .ok_or("metatable callback thunk is unavailable")?;
    let mut published = std::collections::HashMap::new();
    for (name, callback) in [
        ("getmetafield", getmetafield_native as unsafe extern "sysv64" fn(usize) -> i32),
        ("hasmetafield", hasmetafield_native),
        ("hasmetatable", hasmetatable_native),
        ("restoremetamethod", restoremetamethod_native),
        ("iswritable", iswritable_native),
        ("makewritable", makewritable_native),
        ("isprotected", isprotected_native),
    ] {
        let closure = callbacks.publish(snapshot.lua_state, name, callback)
            .ok_or_else(|| format!("metatable helper {name} could not be installed"))?;
        published.insert(name, closure);
    }
    for (alias, target) in [("iswriteable", "iswritable"), ("is_protected", "isprotected")] {
        let closure = *published.get(target).ok_or("metatable alias target is missing")?;
        if !support::publish_function(snapshot.lua_state, alias, closure) {
            return Err(format!("metatable alias {alias} could not be installed"));
        }
    }
    Ok(())
}
