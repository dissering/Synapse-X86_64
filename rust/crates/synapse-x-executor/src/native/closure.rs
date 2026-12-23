                                           
   
                                                                            
                                                                             

use std::arch::asm;
use std::ffi::{c_char, CString};
use std::sync::atomic::{AtomicUsize, Ordering};

use guest::layout::{LS_BASE, LS_TOP, TAG_FUNCTION, TAG_STRING, TAG_TABLE, TAG_THREAD,
    TVALUE_STRIDE};
use guest::memory::{plausible_ptr, read_ptr, read_u8, read_u32, write_ptr, write_raw};

use crate::native::support;

const PUSH_CCLOSURE_RVA: usize = 0x236_554f;
const SET_FIELD_RVA: usize = 0x236_4694;
const LUA_GLOBALSINDEX: i32 = -10002;
const CLOSURE_IS_C: usize = 3;
const C_UPREFS: usize = 0x30;

static PREVIOUS_NEWCCLOSURE: AtomicUsize = AtomicUsize::new(0);
static NEWCCLOSURE_API: AtomicUsize = AtomicUsize::new(0);
static GETWRAPPED_API: AtomicUsize = AtomicUsize::new(0);
static SETNAME_API: AtomicUsize = AtomicUsize::new(0);
static ISEXECUTORTHREAD_API: AtomicUsize = AtomicUsize::new(0);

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

fn should_track(result: &[u8; TVALUE_STRIDE], callback: &[u8; TVALUE_STRIDE]) -> bool {
    support::cell_tag(result) == TAG_FUNCTION
        && support::cell_address(result) != support::cell_address(callback)
}

fn debug_setinfo(lua_state: usize, target: &[u8; TVALUE_STRIDE], name: &[u8; TVALUE_STRIDE])
    -> Result<(), usize> {
    let Some(setinfo) = support::global_table(lua_state, "debug")
        .and_then(|table| support::table_field_function(table, "setinfo")) else {
        return Ok(());
    };
    let Some(pcall) = support::global_function(lua_state, "pcall") else { return Ok(()); };
    let Some(info) = support::create_table(lua_state, 0, 1) else { return Ok(()); };
    let _ = support::set_field_value(lua_state, info, "name", name);
    let arguments = [support::function_cell(setinfo), *target, support::table_cell(info)];
    match support::call_lua(lua_state, pcall, &arguments) {
        Ok(_) => Ok(()),
        Err(address) if address == usize::MAX => Err(address),
        Err(_) => Ok(()),
    }
}

unsafe extern "sysv64" fn isexecutorthread_native(lua_state: usize) -> i32 {
    support::finish(isexecutorthread(lua_state))
}

fn isexecutorthread(lua_state: usize) -> Result<usize, usize> {
    let thread = match support::argument_cell(lua_state, 1) {
        Some(thread) => thread,
        None => match support::global_table(lua_state, "coroutine")
            .and_then(|table| support::table_field_function(table, "running")) {
            Some(running) => {
                let count = support::call_lua(lua_state, running, &[])?;
                if count >= 1 { support::result_cell(lua_state, 0).unwrap_or_else(support::nil_cell) }
                else { support::nil_cell() }
            }
            None => support::nil_cell(),
        },
    };
    if support::cell_tag(&thread) != TAG_THREAD {
        return Err(support::fail(lua_state, "isexecutorthread expects a thread") as usize);
    }
    let (Some(pcall), Some(gettenv)) = (support::global_function(lua_state, "pcall"),
        support::global_function(lua_state, "gettenv")) else {
        return Ok(support::push_boolean(lua_state, false) as usize);
    };
    let count = support::call_lua(lua_state, pcall,
        &[support::function_cell(gettenv), thread])?;
    let environment = if count >= 2 && support::result_boolean(lua_state, 0) {
        support::result_cell(lua_state, 1).filter(|cell| support::cell_tag(cell) == TAG_TABLE)
    } else { None };
    let Some(environment) = environment else {
        return Ok(support::push_boolean(lua_state, false) as usize);
    };
    let Some(environment_keep) = support::Keep::store(lua_state, &environment) else {
        return Ok(0);
    };
    let environment = environment_keep.get().unwrap_or(environment);
    let mut same = false;
    if let Some(getfenv) = support::global_function(lua_state, "getfenv") {
        let count = support::call_lua(lua_state, getfenv, &[support::number_cell(0.0)])?;
        if count >= 1 {
            same = support::result_cell(lua_state, 0).is_some_and(|cell|
                support::cell_tag(&cell) == TAG_TABLE
                    && support::cell_address(&cell) == support::cell_address(&environment));
        }
    }
    if !same {
        if let Some(getgenv) = support::global_function(lua_state, "getgenv") {
            let count = support::call_lua(lua_state, getgenv, &[])?;
            if count >= 1 {
                same = support::result_cell(lua_state, 0).is_some_and(|cell|
                    support::cell_tag(&cell) == TAG_TABLE
                        && support::cell_address(&cell) == support::cell_address(&environment));
            }
        }
    }
    Ok(support::push_boolean(lua_state, same) as usize)
}

unsafe extern "sysv64" fn newcclosure_native(lua_state: usize) -> i32 {
    support::finish(newcclosure(lua_state))
}

fn newcclosure(lua_state: usize) -> Result<usize, usize> {
    let Some(callback) = support::argument_cell(lua_state, 1)
        .filter(|cell| support::cell_tag(cell) == TAG_FUNCTION) else {
        return Err(support::fail(lua_state, "newcclosure expects a function") as usize);
    };
    let name = support::argument_cell(lua_state, 2).unwrap_or_else(support::nil_cell);
    let previous = PREVIOUS_NEWCCLOSURE.load(Ordering::Acquire);
    if previous == 0 { return Ok(0); }
    let count = support::call_lua(lua_state, previous, &[callback, name])?;
    if count < 1 { return Ok(0); }
    let Some(result) = support::result_cell(lua_state, 0) else { return Ok(0); };
    if should_track(&result, &callback) {
        let Some(result_keep) = support::Keep::store(lua_state, &result) else { return Ok(0); };
        if support::cell_tag(&name) == TAG_STRING {
            debug_setinfo(lua_state, &result, &name)?;
        }
        let result = result_keep.get().unwrap_or(result);
        return Ok(if support::push_cell(lua_state, &result) { 1 } else { 0 });
    }
    Ok(if support::push_cell(lua_state, &result) { 1 } else { 0 })
}

unsafe extern "sysv64" fn getwrappedoriginal_native(lua_state: usize) -> i32 {
    let Some(value) = support::argument_cell(lua_state, 1)
        .filter(|cell| support::cell_tag(cell) == TAG_FUNCTION) else {
        return support::push_nil(lua_state);
    };
    let closure = support::cell_address(&value);
    if read_u8(closure + CLOSURE_IS_C) != Some(1) {
        return support::push_nil(lua_state);
    }
    let Some(upvalue) = support::read_cell(closure + C_UPREFS) else {
        return support::push_nil(lua_state);
    };
    if support::cell_tag(&upvalue) != TAG_FUNCTION {
        return support::push_nil(lua_state);
    }
    if support::push_cell(lua_state, &upvalue) { 1 } else { support::push_nil(lua_state) }
}

unsafe extern "sysv64" fn setname_native(lua_state: usize) -> i32 {
    support::finish((|| -> Result<usize, usize> {
        let Some(callback) = support::argument_cell(lua_state, 1)
            .filter(|cell| support::cell_tag(cell) == TAG_FUNCTION) else {
            return Err(support::fail(lua_state, "setname expects a function") as usize);
        };
        let Some(name) = support::argument_cell(lua_state, 2)
            .filter(|cell| support::cell_tag(cell) == TAG_STRING) else {
            return Err(support::fail(lua_state, "setname expects a string name") as usize);
        };
        debug_setinfo(lua_state, &callback, &name)?;
        Ok(support::push_nil(lua_state) as usize)
    })())
}

unsafe extern "sysv64" fn install_closure_helpers_native(lua_state: usize) -> i32 {
    support::finish(install_closure_helpers(lua_state))
}

fn install_closure_helpers(lua_state: usize) -> Result<usize, usize> {
    let Some(previous) = support::global_function(lua_state, "newcclosure") else {
        return Ok(0);
    };
    PREVIOUS_NEWCCLOSURE.store(previous, Ordering::Release);
    for (name, slot) in [
        ("isexecutorthread", ISEXECUTORTHREAD_API.load(Ordering::Acquire)),
        ("newcclosure", NEWCCLOSURE_API.load(Ordering::Acquire)),
        ("getwrappedoriginal", GETWRAPPED_API.load(Ordering::Acquire)),
        ("setname", SETNAME_API.load(Ordering::Acquire)),
    ] {
        if slot == 0 || !support::publish_function(lua_state, name, slot) { return Ok(0); }
    }
    for alias in ["isourthread", "is_our_thread"] {
        if !support::publish_function(lua_state, alias,
            ISEXECUTORTHREAD_API.load(Ordering::Acquire)) { return Ok(0); }
    }
    let Some(getgenv) = support::global_function(lua_state, "getgenv") else { return Ok(0); };
    let count = support::call_lua(lua_state, getgenv, &[])?;
    if count < 1 { return Ok(0); }
    let Some(environment) = support::result_cell(lua_state, 0).filter(|cell| support::cell_tag(cell) == TAG_TABLE)
        else { return Ok(0); };
    let Some(_environment_keep) = support::Keep::store(lua_state, &environment) else { return Ok(0); };
    let environment = support::cell_address(&environment);
    let newcclosure = NEWCCLOSURE_API.load(Ordering::Acquire);
    for name in ["identifyexecutor", "getexecutorname", "loadstring"] {
        let Some(implementation) = support::global_function(lua_state, name) else { continue; };
        let Some(name_cell) = support::push_text(lua_state, name) else { return Ok(0); };
        let count = support::call_lua(lua_state, newcclosure,
            &[support::function_cell(implementation), name_cell])?;
        if count < 1 { continue; }
        let Some(wrapped) = support::result_cell(lua_state, 0).filter(|cell| support::cell_tag(cell) == TAG_FUNCTION)
            else { continue; };
        if !support::publish_function(lua_state, name, support::cell_address(&wrapped)) { return Ok(0); }
        let _ = support::set_field_value(lua_state, environment, name, &wrapped);
    }
    Ok(0)
}

/// Closure classification, cloning and hooking forwards.
///
/// Startup stage `closure_api`; the shared prelude state is in scope.
pub(crate) const PRELUDE_API_SOURCE: &str = r#"publish("checkcaller", function()
    return synx.native("checkcaller")
end)

publish("iscclosure", function(function_)
    return synx.native("iscclosure", function_)
end)

publish("islclosure", function(function_)
    return synx.native("islclosure", function_)
end)

publish("isexecutorclosure", function(function_)
    return synx.native("isexecutorclosure", function_)
end)

publish("clonefunction", function(function_)
    return synx.native("clonefunction", function_)
end)

publish("newcclosure", function(function_, name)
    return synx.native("newcclosure", function_, name)
end)

publish("newlclosure", function(function_)
    assert(type(function_) == "function", "newlclosure expects a function")
    return function(...)
        return function_(...)
    end
end)

publish("hookfunction", function(target, replacement)
    if type(target) ~= "function" or type(replacement) ~= "function" then
        error("hookfunction expects two functions", 2)
    end
    return synx.native("hookfunction", target, replacement)
end)

publish("restorefunction", function(target)
    return synx.native("restorefunction", target)
end)

publish("comparefunctions", function(first, second)
    assert(type(first) == "function" and type(second) == "function",
        "comparefunctions expects two functions")
    return first == second
end)"#;

#[cfg(test)]
mod tests {
    use super::should_track;
    use crate::native::support;

    #[test]
    fn only_new_function_results_are_tracked() {
        let callback = support::function_cell(0x1000);
        assert!(should_track(&support::function_cell(0x2000), &callback));
        assert!(!should_track(&support::function_cell(0x1000), &callback));
        assert!(!should_track(&support::table_cell(0x2000), &callback));
        assert!(!should_track(&support::nil_cell(), &callback));
    }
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
        Ok::<(), String>(())
    })?;
    support::install(snapshot.image_base, snapshot.lua_state)?;
    let mut callbacks = support::Callbacks::new()
        .ok_or("closure helper thunk is unavailable")?;
    for (name, callback, slot) in [
        ("__synx_closure_isexecutorthread_raw", isexecutorthread_native as unsafe extern "sysv64" fn(usize) -> i32, &ISEXECUTORTHREAD_API),
        ("__synx_closure_newcclosure_raw", newcclosure_native, &NEWCCLOSURE_API),
        ("__synx_closure_getwrappedoriginal_raw", getwrappedoriginal_native, &GETWRAPPED_API),
        ("__synx_closure_setname_raw", setname_native, &SETNAME_API),
    ] {
        let closure = callbacks.publish(snapshot.lua_state, name, callback)
            .ok_or_else(|| format!("closure helper {name} could not be installed"))?;
        slot.store(closure, Ordering::Release);
    }
    callbacks.publish(snapshot.lua_state, "__synx_install_closure_helpers_raw",
        install_closure_helpers_native)
        .ok_or("closure helper installer could not be installed")?;
    Ok(())
}

            
           
                 
           
                                            
                                            
                                              
                                       
                                       
     
 
