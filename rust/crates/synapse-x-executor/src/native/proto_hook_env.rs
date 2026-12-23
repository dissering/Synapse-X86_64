//! Native ports of the portable `proto_hook.WRAPPER` helper functions.
//!
//! The wrapper hands every live dependency over once in a table; the natives
//! never cache a VM object of their own.

use std::sync::atomic::{AtomicUsize, Ordering};

use guest::layout::{LS_CALL_INFO, LS_STACK, LS_TOP, TAG_FUNCTION, TAG_NIL, TAG_TABLE,
    TVALUE_STRIDE};

use crate::native::support::{self, next_entry, Cell};

const C_UPREFS: usize = 0x30;
const MAX_BUNDLE_ITEMS: usize = 65536;

static DEPENDENCIES: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL_INDEX_THUNK: AtomicUsize = AtomicUsize::new(0);
static INSTANCE_METHOD_THUNK: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL_NEWINDEX_THUNK: AtomicUsize = AtomicUsize::new(0);
static GETORIGINALENV_API: AtomicUsize = AtomicUsize::new(0);
static GETORIGINALENV_GUARD_THUNK: AtomicUsize = AtomicUsize::new(0);

fn dependencies() -> Option<usize> {
    Some(DEPENDENCIES.load(Ordering::Acquire)).filter(|&table| table != 0)
}

fn dependency(name: &str) -> Option<Cell> {
    let table = dependencies()?;
    support::lookup_string_field(table, name).map(|(value, tag)| support::cell_from(value, tag))
}

fn dependency_function(name: &str) -> Option<usize> {
    dependency(name).filter(|cell| support::cell_tag(cell) == TAG_FUNCTION)
        .map(|cell| support::cell_address(&cell))
}

fn field(table: usize, name: &str) -> Option<Cell> {
    support::lookup_string_field(table, name).map(|(value, tag)| support::cell_from(value, tag))
}

fn truthy(cell: Option<Cell>) -> bool {
    support::truthy(cell)
}

fn set_dependency(lua_state: usize, name: &str, value: &Cell) -> bool {
    dependencies().is_some_and(|table| support::set_field_value(lua_state, table, name, value))
}

/// The wrapper chunk ran against the per-script environment, so its global
/// reads see that view before the shared executor table.
fn chunk_global_value(lua_state: usize, name: &str) -> Option<Cell> {
    support::script_global_value(lua_state, name)
}

fn chunk_global_function(lua_state: usize, name: &str) -> Option<usize> {
    chunk_global_value(lua_state, name).filter(|cell| support::cell_tag(cell) == TAG_FUNCTION)
        .map(|cell| support::cell_address(&cell))
}

fn chunk_global_table(lua_state: usize, name: &str) -> Option<usize> {
    chunk_global_value(lua_state, name).filter(|cell| support::cell_tag(cell) == TAG_TABLE)
        .map(|cell| support::cell_address(&cell))
}

fn capture_global(lua_state: usize, name: &str, global: &str) -> bool {
    match chunk_global_value(lua_state, global) {
        Some(value) => set_dependency(lua_state, name, &value),
        None => true,
    }
}

/// Pushes `text` and returns its cell without keeping it on the stack.
fn text_cell(lua_state: usize, text: &str) -> Option<Cell> {
    let top = guest::memory::read_ptr(lua_state + LS_TOP)?;
    let cell = support::push_text(lua_state, text)?;
    let _ = guest::memory::write_ptr(lua_state + LS_TOP, top);
    Some(cell)
}

unsafe extern "sysv64" fn prepare_native(lua_state: usize) -> i32 {
    support::finish(prepare(lua_state))
}

/// Captures the live objects the proto-hook helpers borrow and installs the
/// thread-facing wrappers. This is the former `proto_hook.WRAPPER` prologue:
/// weak tables, trampoline bindings, the original environment and the seal
/// inputs are all taken from the running guest here instead of from Lua.
fn prepare(lua_state: usize) -> Result<usize, usize> {
    let Some(dependencies) = support::create_table(lua_state, 0, 32) else { return Ok(0); };
    let dependencies_cell = support::table_cell(dependencies);
    let Some(_dependencies_keep) = support::Keep::store(lua_state, &dependencies_cell)
        else { return Ok(0); };
    // The table holds every live object these natives borrow, so it must
    // outlive this call and every wrapper chunk that follows.
    let _ = support::root(lua_state, &dependencies_cell);
    DEPENDENCIES.store(dependencies, Ordering::Release);

    // The proto core keeps the live extended debug.getproto/getprotos as the
    // functions its proxies roll back to.
    if let Some(init) = chunk_global_function(lua_state, "__synx_proto_core_init_raw") {
        let debug = chunk_global_table(lua_state, "debug");
        let getproto = debug.and_then(|table| support::table_field_function(table, "getproto"))
            .map(support::function_cell).unwrap_or_else(support::nil_cell);
        let getprotos = debug.and_then(|table| support::table_field_function(table, "getprotos"))
            .map(support::function_cell).unwrap_or_else(support::nil_cell);
        support::call_lua(lua_state, init, &[getproto, getprotos])?;
    }

    let protected_functions = chunk_global_table(lua_state, "__synx_protected_functions_table")
        .or_else(|| support::create_weak_key_table(lua_state));
    if let Some(protected_functions) = protected_functions {
        let _ = set_dependency(lua_state, "protected_functions",
            &support::table_cell(protected_functions));
    }
    if let Some(call_original) = chunk_global_function(lua_state, "__synx_call_original_function") {
        let _ = set_dependency(lua_state, "call_original_fn",
            &support::function_cell(call_original));
    }
    let _ = capture_global(lua_state, "clonefunction", "clonefunction");

    // typeof is captured before it is replaced by its marking wrapper, so the
    // original-environment view keeps the engine function.
    if let Some(raw_typeof) = chunk_global_value(lua_state, "typeof") {
        let _ = set_dependency(lua_state, "raw_typeof", &raw_typeof);
    }
    let instance_proxies = support::create_weak_key_table(lua_state);
    let proxy_targets = support::create_weak_key_table(lua_state);
    match (instance_proxies, proxy_targets) {
        (Some(instance_proxies), Some(proxy_targets)) => {
            let _ = set_dependency(lua_state, "instance_proxies",
                &support::table_cell(instance_proxies));
            let _ = set_dependency(lua_state, "proxy_targets",
                &support::table_cell(proxy_targets));
        }
        _ => return Ok(0),
    }
    // typeof stays a C closure: the native newcclosure marks the forwarder, so
    // isnewcclosure, iscclosure and debug.info see the same shape as before.
    if let (Some(wrap), Some(implementation)) =
        (chunk_global_function(lua_state, "newcclosure"),
            chunk_global_function(lua_state, "__synx_typeof_impl_raw")) {
        if let Some(name) = text_cell(lua_state, "typeof") {
            let count = support::call_lua(lua_state, wrap,
                &[support::function_cell(implementation), name])?;
            if count >= 1 {
                if let Some(wrapped) = support::result_cell(lua_state, 0) {
                    let _ = support::publish_value(lua_state, "typeof", &wrapped);
                }
            }
        }
    }

    for (name, global) in [
        ("raw_getthreadidentity", "getthreadidentity"),
        ("raw_setthreadidentity", "setthreadidentity"),
        ("raw_checkcaller", "checkcaller"),
        ("raw_getcallingscript", "getcallingscript"),
        ("raw_getscriptfromthread", "getscriptfromthread"),
        ("raw_gettenv", "gettenv"),
    ] {
        let _ = capture_global(lua_state, name, global);
    }
    let _ = capture_global(lua_state, "raw_get_thread_identity_thread",
        "__synapse_getthreadidentity_thread_raw");
    if let Some(running) = chunk_global_table(lua_state, "coroutine")
        .and_then(|coroutine| support::table_field_function(coroutine, "running")) {
        let _ = set_dependency(lua_state, "raw_coroutine_running",
            &support::function_cell(running));
    }

    let trampoline_shared = match chunk_global_table(lua_state, "__synx_trampoline_shared") {
        Some(shared) => Some(shared),
        None => support::create_table(lua_state, 0, 8).inspect(|&shared| {
            let _ = support::publish_value(lua_state, "__synx_trampoline_shared",
                &support::table_cell(shared));
        }),
    };
    if let Some(shared) = trampoline_shared {
        if let Some(bind) = chunk_global_function(lua_state, "__synx_bind_trampoline_raw") {
            let _ = support::call_lua(lua_state, bind, &[support::table_cell(shared)])?;
        }
        let _ = set_dependency(lua_state, "trampoline_shared", &support::table_cell(shared));
        if let Some(active) = field(shared, "active_for_thread") {
            let _ = set_dependency(lua_state, "current_trampoline_active", &active);
        }
    }

    install_thread_globals(lua_state);
    install_running(lua_state)?;
    install_runonthread(lua_state);

    if let Some(names) = support::create_table(lua_state, 0, 10) {
        for name in ["string", "table", "debug", "task", "math",
            "os", "coroutine", "bit32", "buffer", "utf8"] {
            let _ = support::set_field_value(lua_state, names, name,
                &support::boolean_cell(true));
        }
        let _ = set_dependency(lua_state, "snapshot_names", &support::table_cell(names));
    }

    if let Some(original) = support::create_table(lua_state, 0, 8) {
        let original_cell = support::table_cell(original);
        let Some(_original_keep) = support::Keep::store(lua_state, &original_cell)
            else { return Ok(0); };
        let _ = set_dependency(lua_state, "original_environment", &original_cell);
        if let Some(getoriginalenv) =
            chunk_global_function(lua_state, "__synx_getoriginalenv_raw") {
            if let Some(protected) = dependency("protected_functions")
                .filter(|cell| support::cell_tag(cell) == TAG_TABLE) {
                let _ = support::set_table_value(lua_state,
                    &support::table_cell(support::cell_address(&protected)),
                    &support::function_cell(getoriginalenv), &support::boolean_cell(true));
            }
            let _ = support::set_field_value(lua_state, original, "getoriginalenv",
                &support::function_cell(getoriginalenv));
        }
        build_environment(lua_state)?;
        // pcall(table.freeze, ...) locks the table in place: getoriginalenv
        // still hands native code exactly the table built above.
        if let (Some(pcall), Some(freeze)) = (chunk_global_function(lua_state, "pcall"),
            chunk_global_table(lua_state, "table")
                .and_then(|table| support::table_field_function(table, "freeze"))) {
            let _ = support::call_lua(lua_state, pcall,
                &[support::function_cell(freeze), original_cell])?;
        }
        install_environment(lua_state)?;
    }

    // Seal inputs. The syn block keeps its verbatim copy for the offline
    // tests; the native secure functions read the captured values here.
    for (name, field_name) in [
        ("seal_encrypt", "encrypt"), ("seal_decrypt", "decrypt"),
        ("seal_hmac", "hmac"), ("seal_random", "generatebytes"),
    ] {
        if let Some(value) = chunk_global_table(lua_state, "crypt")
            .and_then(|crypt| field(crypt, field_name)) {
            let _ = set_dependency(lua_state, name, &value);
        }
    }
    let _ = capture_global(lua_state, "secure_loadstring", "loadstring");
    let _ = capture_global(lua_state, "secure_setstackhidden", "setstackhidden");
    for (name, text) in [("seal_prefix", "SYNSEAL1:"),
        ("seal_key", "lfM2V79GafknpNcdmnFFEGbCwtIjbEi9G/gWiBn2jjM=")] {
        if let Some(cell) = text_cell(lua_state, text) {
            let _ = set_dependency(lua_state, name, &cell);
        }
    }
    let _ = set_dependency(lua_state, "seal_max_source",
        &support::number_cell(1024.0 * 1024.0));
    let _ = set_dependency(lua_state, "seal_max_token",
        &support::number_cell(2.0 * 1024.0 * 1024.0));
    Ok(0)
}

fn clone_value(lua_state: usize, value: Cell) -> Result<Cell, usize> {
    if support::cell_tag(&value) != TAG_FUNCTION { return Ok(value); }
    let Some(clonefunction) = chunk_global_function(lua_state, "clonefunction") else {
        return Ok(value);
    };
    let count = support::call_lua(lua_state, clonefunction, &[value])?;
    if count >= 1 {
        if let Some(cloned) = support::result_cell(lua_state, 0).filter(|cell| support::cell_tag(cell) == TAG_FUNCTION) {
            if let Some(protected) = dependency("protected_functions")
                .filter(|cell| support::cell_tag(cell) == TAG_TABLE) {
                support::set_table_value(lua_state, &support::table_cell(support::cell_address(&protected)),
                    &cloned, &support::boolean_cell(true));
            }
            return Ok(cloned);
        }
    }
    Ok(value)
}

unsafe extern "sysv64" fn clone_original_value_native(lua_state: usize) -> i32 {
    support::finish((|| -> Result<usize, usize> {
        let value = support::argument_cell(lua_state, 1).unwrap_or_else(support::nil_cell);
        let cloned = clone_value(lua_state, value)?;
        Ok(if support::push_cell(lua_state, &cloned) { 1 } else { 0 })
    })())
}

fn primitive(cell: &Cell) -> bool {
    matches!(support::cell_tag(cell), 3 | 5 | 1)
}

unsafe extern "sysv64" fn snapshot_table_native(lua_state: usize) -> i32 {
    support::finish((|| -> Result<usize, usize> {
        let source = support::argument_cell(lua_state, 1).unwrap_or_else(support::nil_cell);
        let seen = support::argument_cell(lua_state, 2).unwrap_or_else(support::nil_cell);
        let copy = snapshot_value(lua_state, source, seen)?;
        Ok(if support::push_cell(lua_state, &copy) { 1 } else { 0 })
    })())
}

fn snapshot_value(lua_state: usize, source: Cell, seen: Cell) -> Result<Cell, usize> {
    if support::cell_tag(&source) != TAG_TABLE || support::cell_tag(&seen) != TAG_TABLE {
        return Ok(source);
    }
    let source_address = support::cell_address(&source);
    let seen_address = support::cell_address(&seen);
    if let Some((value, tag)) = support::lookup_object_field(seen_address, source_address, TAG_TABLE) {
        if tag & support::TAG_MASK != TAG_NIL {
            return Ok(support::cell_from(value, tag));
        }
    }
    let Some(_source_keep) = support::Keep::store(lua_state, &source) else { return Err(0); };
    let Some(_seen_keep) = support::Keep::store(lua_state, &seen) else { return Err(0); };
    let Some(copy) = support::create_table(lua_state, 0, 0) else { return Err(0); };
    let Some(_copy_keep) = support::Keep::store(lua_state, &support::table_cell(copy)) else { return Err(0); };
    pop_cells(lua_state, 1);
    support::set_table_value(lua_state, &support::table_cell(seen_address),
        &source, &support::table_cell(copy));
    let metatable = support::global_function(lua_state, "getmetatable")
        .map(|function| support::call_lua(lua_state, function, &[source]))
        .transpose()?
        .filter(|&count| count >= 1)
        .and_then(|_| support::result_cell(lua_state, 0))
        .filter(|cell| support::cell_tag(cell) == TAG_TABLE)
        .map(|cell| support::cell_address(&cell));
    if let Some(index_table) = metatable
        .and_then(|metatable| field(metatable, "__index"))
        .filter(|cell| support::cell_tag(cell) == TAG_TABLE) {
        snapshot_entries(lua_state, support::cell_address(&index_table), copy)?;
    }
    snapshot_entries(lua_state, source_address, copy)?;
    if let Some(freeze) = support::global_function(lua_state, "table")
        .and_then(|table| support::table_field_function(table, "freeze")) {
        let _ = support::call_lua(lua_state, freeze, &[support::table_cell(copy)]);
    }
    Ok(support::table_cell(copy))
}

fn table_has(table: usize, key: &Cell) -> bool {
    let found = if support::cell_tag(key) == 3 {
        number_value(key).filter(|value| value.is_finite() && *value >= 0.0
            && value.fract() == 0.0 && *value <= usize::MAX as f64)
            .and_then(|value| support::lookup_number_field(table, value as usize))
    } else {
        support::lookup_object_field(table, support::cell_address(key),
            support::cell_tag(key) & support::TAG_MASK)
    };
    found.is_some_and(|(_, tag)| tag & support::TAG_MASK != TAG_NIL)
}

fn snapshot_entries(lua_state: usize, source: usize, copy: usize) -> Result<(), usize> {
    let mut key = support::nil_cell();
    for _ in 0..65536 {
        let Some((entry_key, value)) = next_entry(lua_state, source, &key)? else { break; };
        let Some(_key_keep) = support::Keep::store(lua_state, &entry_key) else { break; };
        let Some(_value_keep) = support::Keep::store(lua_state, &value) else { break; };
        key = _key_keep.get().unwrap_or(entry_key);
        let value = _value_keep.get().unwrap_or(value);
        let present = table_has(copy, &key);
        if !present {
            if support::cell_tag(&value) == TAG_FUNCTION {
                let cloned = clone_value(lua_state, value)?;
                support::set_table_value(lua_state, &support::table_cell(copy), &key, &cloned);
            } else if primitive(&value) {
                support::set_table_value(lua_state, &support::table_cell(copy), &key, &value);
            }
        }
    }
    Ok(())
}

unsafe extern "sysv64" fn typeof_impl_native(lua_state: usize) -> i32 {
    support::finish(typeof_impl(lua_state))
}

fn typeof_impl(lua_state: usize) -> Result<usize, usize> {
    let value = support::argument_cell(lua_state, 1).unwrap_or_else(support::nil_cell);
    if support::cell_tag(&value) == TAG_TABLE {
        if let Some(proxies) = dependency("instance_proxies").filter(|cell| support::cell_tag(cell) == TAG_TABLE) {
            if support::lookup_object_field(support::cell_address(&proxies), support::cell_address(&value), TAG_TABLE).is_some() {
                return Ok(support::push_text(lua_state, "Instance").map_or(0, |_| 1));
            }
        }
    }
    if support::cell_tag(&value) == 8 {
        if let Some(proxies) = support::global_table(lua_state, "__synapse_proto_proxies") {
            if support::lookup_object_field(proxies, support::cell_address(&value), 8).is_some() {
                return Ok(support::push_text(lua_state, "ProtoProxy").map_or(0, |_| 1));
            }
        }
    }
    let Some(raw_typeof) = dependency_function("raw_typeof") else { return Ok(0); };
    support::call_lua(lua_state, raw_typeof, &[value])
}

unsafe extern "sysv64" fn getthreadidentity_native(lua_state: usize) -> i32 {
    support::finish(getthreadidentity(lua_state))
}

fn active_state(lua_state: usize) -> Result<Option<Cell>, usize> {
    let Some(active) = dependency_function("current_trampoline_active") else { return Ok(None); };
    let count = support::call_lua(lua_state, active, &[])?;
    if count < 1 { return Ok(None); }
    Ok(support::result_cell(lua_state, 0)
        .filter(|cell| support::cell_tag(cell) == TAG_TABLE))
}

fn getthreadidentity(lua_state: usize) -> Result<usize, usize> {
    if let Some(active) = active_state(lua_state)? {
        if let Some(identity) = field(support::cell_address(&active), "identity").filter(|cell| support::cell_tag(cell) != TAG_NIL) {
            return Ok(if support::push_cell(lua_state, &identity) { 1 } else { 0 });
        }
    }
    match dependency_function("raw_getthreadidentity") {
        Some(raw) => support::call_lua(lua_state, raw, &[]),
        None => Ok(0),
    }
}

unsafe extern "sysv64" fn checkcaller_native(lua_state: usize) -> i32 {
    support::finish(checkcaller(lua_state))
}

fn checkcaller(lua_state: usize) -> Result<usize, usize> {
    if let Some(active) = active_state(lua_state)? {
        let table = support::cell_address(&active);
        if field(table, "fake_thread").is_some_and(|cell| support::cell_tag(&cell) != TAG_NIL)
            || field(table, "script").is_some_and(|cell| support::cell_tag(&cell) != TAG_NIL)
            || truthy(field(table, "spoof_caller")) {
            return Ok(support::push_boolean(lua_state, false) as usize);
        }
    }
    match dependency_function("raw_checkcaller") {
        Some(raw) => support::call_lua(lua_state, raw, &[]),
        None => Ok(0),
    }
}

unsafe extern "sysv64" fn getcallingscript_native(lua_state: usize) -> i32 {
    support::finish(getcallingscript(lua_state))
}

fn getcallingscript(lua_state: usize) -> Result<usize, usize> {
    if let Some(active) = active_state(lua_state)? {
        let table = support::cell_address(&active);
        if let Some(script) = field(table, "script").filter(|cell| support::cell_tag(cell) != TAG_NIL) {
            return Ok(if support::push_cell(lua_state, &script) { 1 } else { 0 });
        }
        if let Some(fake_thread) = field(table, "fake_thread").filter(|cell| support::cell_tag(cell) != TAG_NIL) {
            let Some(_active_keep) = support::Keep::store(lua_state, &active) else { return Ok(0); };
            if let (Some(pcall), Some(getscript)) = (support::global_function(lua_state, "pcall"),
                dependency_function("raw_getscriptfromthread")) {
                let count = support::call_lua(lua_state, pcall,
                    &[support::function_cell(getscript), fake_thread])?;
                if count >= 2 && support::result_boolean(lua_state, 0) {
                    if let Some(script) = support::result_cell(lua_state, 1).filter(|cell| support::cell_tag(cell) != TAG_NIL) {
                        return Ok(if support::push_cell(lua_state, &script) { 1 } else { 0 });
                    }
                }
                if let Some(gettenv) = dependency_function("raw_gettenv") {
                    let count = support::call_lua(lua_state, pcall,
                        &[support::function_cell(gettenv), fake_thread])?;
                    if count >= 2 && support::result_boolean(lua_state, 0) {
                        if let Some(environment) = support::result_cell(lua_state, 1)
                            .filter(|cell| support::cell_tag(cell) == TAG_TABLE) {
                            let script = field(support::cell_address(&environment), "script");
                            if let Some(script) = script {
                                if let Some(type_of) = support::global_function(lua_state, "typeof") {
                                    let _ = support::call_lua(lua_state, type_of, &[script]);
                                    if support::result_cell(lua_state, 0).and_then(|cell| support::string_value(&cell)).as_deref() == Some("Instance") {
                                        return Ok(if support::push_cell(lua_state, &script) { 1 } else { 0 });
                                    }
                                }
                            }
                        }
                    }
                }
                return Ok(support::push_nil(lua_state) as usize);
            }
        }
    }
    match dependency_function("raw_getcallingscript") {
        Some(raw) => support::call_lua(lua_state, raw, &[]),
        None => Ok(0),
    }
}

unsafe extern "sysv64" fn gettenv_native(lua_state: usize) -> i32 {
    support::finish(gettenv(lua_state))
}

fn gettenv(lua_state: usize) -> Result<usize, usize> {
    let thread = support::argument_cell(lua_state, 1).unwrap_or_else(support::nil_cell);
    let _thread_keep = support::Keep::store(lua_state, &thread);
    if let Some(active) = active_state(lua_state)? {
        let table = support::cell_address(&active);
        if let Some(environment) = field(table, "env").filter(|cell| support::cell_tag(cell) != TAG_NIL) {
            let Some(_active_keep) = support::Keep::store(lua_state, &active) else { return Ok(0); };
            let current = match support::global_table(lua_state, "coroutine")
                .and_then(|table| support::table_field_function(table, "running")) {
                Some(running) => match support::call_lua(lua_state, running, &[]) {
                    Ok(count) if count >= 1 => support::result_cell(lua_state, 0),
                    _ => None,
                },
                None => None,
            };
            let matches = support::cell_tag(&thread) == TAG_NIL
                || field(table, "owner_thread").is_some_and(|owner| same_cell(&owner, &thread))
                || current.as_ref().is_some_and(|current| same_cell(current, &thread))
                || field(table, "fake_thread").is_some_and(|fake| same_cell(&fake, &thread));
            if matches {
                return Ok(if support::push_cell(lua_state, &environment) { 1 } else { 0 });
            }
        }
    }
    match dependency_function("raw_gettenv") {
        Some(raw) => support::call_lua(lua_state, raw, &[thread]),
        None => Ok(0),
    }
}

fn same_cell(left: &Cell, right: &Cell) -> bool {
    support::cell_tag(left) == support::cell_tag(right) && support::cell_address(left) == support::cell_address(right)
}

unsafe extern "sysv64" fn runonthread_native(lua_state: usize) -> i32 {
    support::finish(runonthread(lua_state))
}

fn runonthread(lua_state: usize) -> Result<usize, usize> {
    let Some(native) = dependency_function("native_runonthread") else {
        return Ok(support::push_nil(lua_state) as usize);
    };
    let thread = support::argument_cell(lua_state, 1).unwrap_or_else(support::nil_cell);
    let source = support::argument_cell(lua_state, 2).unwrap_or_else(support::nil_cell);
    let count = support::call_lua(lua_state, native, &[thread, source])?;
    let ok = count >= 1 && support::result_cell(lua_state, 0)
        .is_some_and(|cell| support::cell_tag(&cell) != TAG_NIL
            && !(support::cell_tag(&cell) == 1 && cell[0] == 0));
    if !ok {
        let reason = if count >= 2 { support::result_cell(lua_state, 1)
            .and_then(|cell| support::string_value(&cell)) } else { None };
        return Err(raise(lua_state, reason.as_deref().unwrap_or("runonthread failed")));
    }
    Ok(support::push_boolean(lua_state, true) as usize)
}

fn raise(lua_state: usize, message: &str) -> usize {
    let _ = support::push_text(lua_state, message);
    0
}

fn pop_cells(lua_state: usize, count: usize) {
    if let Some(top) = guest::memory::read_ptr(lua_state + guest::layout::LS_TOP) {
        let _ = guest::memory::write_ptr(lua_state + guest::layout::LS_TOP,
            top.saturating_sub(count * guest::layout::TVALUE_STRIDE));
    }
}

fn number_value(cell: &Cell) -> Option<f64> {
    (support::cell_tag(cell) == 3)
        .then(|| f64::from_bits(u64::from_le_bytes(cell[..8].try_into().unwrap())))
}

fn pack_arguments(lua_state: usize, first: usize) -> Option<usize> {
    let count = support::argument_count(lua_state)?;
    let kept = count.saturating_sub(first.saturating_sub(1));
    let table = support::create_table(lua_state, kept as i32, 0)?;
    for index in first..=count {
        let cell = support::argument_cell(lua_state, index)?;
        support::set_table_value(lua_state, &support::table_cell(table),
            &support::number_cell((index - first + 1) as f64), &cell);
    }
    support::set_field_value(lua_state, table, "n", &support::number_cell(kept as f64));
    Some(table)
}

fn unpack_arguments(table: usize) -> Vec<Cell> {
    let count = support::lookup_string_field(table, "n")
        .map(|(value, tag)| support::cell_from(value, tag))
        .and_then(|cell| number_value(&cell)).unwrap_or(0.0);
    if !count.is_finite() || count < 0.0 || count > 4096.0 { return Vec::new(); }
    (1..=count as usize).map(|index| support::lookup_number_field(table, index)
        .map(|(value, tag)| support::cell_from(value, tag)).unwrap_or_else(support::nil_cell))
        .collect()
}

fn trampoline_shared() -> Option<usize> {
    dependency("trampoline_shared").filter(|cell| support::cell_tag(cell) == TAG_TABLE)
        .map(|cell| support::cell_address(&cell))
}

fn trampoline_slot(thread: Option<&Cell>) -> Option<Cell> {
    let shared = trampoline_shared()?;
    match thread.filter(|cell| support::cell_tag(cell) == 9) {
        Some(thread) => {
            let threads = field(shared, "threads").filter(|cell| support::cell_tag(cell) == TAG_TABLE)?;
            support::lookup_object_field(support::cell_address(&threads),
                support::cell_address(thread), 9)
                .map(|(value, tag)| support::cell_from(value, tag))
        }
        None => field(shared, "active"),
    }
}

fn set_trampoline_slot(lua_state: usize, thread: Option<&Cell>, value: &Cell) -> bool {
    let Some(shared) = trampoline_shared() else { return false; };
    match thread.filter(|cell| support::cell_tag(cell) == 9) {
        Some(thread) => {
            let Some(threads) = field(shared, "threads").filter(|cell| support::cell_tag(cell) == TAG_TABLE)
                else { return false; };
            support::set_table_value(lua_state, &support::table_cell(support::cell_address(&threads)),
                thread, value)
        }
        None => support::set_field_value(lua_state, shared, "active", value),
    }
}

unsafe extern "sysv64" fn trampolinecall_native(lua_state: usize) -> i32 {
    support::finish(trampolinecall(lua_state))
}

fn trampolinecall(lua_state: usize) -> Result<usize, usize> {
    let target = support::argument_cell(lua_state, 1).unwrap_or_else(support::nil_cell);
    if support::cell_tag(&target) != TAG_FUNCTION {
        return Err(raise(lua_state, "trampolinecall expects a function"));
    }
    let callstack = support::argument_cell(lua_state, 2).unwrap_or_else(support::nil_cell);
    if support::cell_tag(&callstack) != TAG_TABLE {
        return Err(raise(lua_state, "trampolinecall expects a call stack table"));
    }
    let options = support::argument_cell(lua_state, 3).unwrap_or_else(support::nil_cell);
    if support::cell_tag(&options) != TAG_TABLE {
        return Err(raise(lua_state, "trampolinecall expects a thread options table"));
    }
    let options_table = support::cell_address(&options);
    let Some(_target_keep) = support::Keep::store(lua_state, &target) else { return Ok(0); };
    let Some(_options_keep) = support::Keep::store(lua_state, &options) else { return Ok(0); };
    let Some(_callstack_keep) = support::Keep::store(lua_state, &callstack) else { return Ok(0); };
    let Some(packed) = pack_arguments(lua_state, 4) else { return Ok(0); };
    let Some(_packed_keep) = support::Keep::store(lua_state, &support::table_cell(packed)) else { return Ok(0); };

    let mut script_option = field(options_table, "script");
    let mut identity_option = field(options_table, "identity");
    let thread_option = field(options_table, "thread");
    let mut environment_option = field(options_table, "env");
    let line_option = field(options_table, "__line");
    let pcall = support::global_function(lua_state, "pcall");
    if let Some(thread) = thread_option.filter(|cell| support::cell_tag(cell) != TAG_NIL) {
        if support::cell_tag(&thread) != 9 {
            return Err(raise(lua_state, "trampolinecall thread must be a thread"));
        }
        let Some(pcall) = pcall else { return Ok(0); };
        if script_option.is_none() {
            if let Some(getscript) = dependency_function("raw_getscriptfromthread") {
                let count = support::call_lua(lua_state, pcall,
                    &[support::function_cell(getscript), thread])?;
                if count >= 2 && support::result_boolean(lua_state, 0) {
                    if let Some(script) = support::result_cell(lua_state, 1) {
                        if typeof_is_instance(lua_state, &script)? { script_option = Some(script); }
                    }
                }
            }
        }
        if environment_option.is_none() {
            if let Some(gettenv) = dependency_function("raw_gettenv") {
                let count = support::call_lua(lua_state, pcall,
                    &[support::function_cell(gettenv), thread])?;
                if count >= 2 && support::result_boolean(lua_state, 0) {
                    environment_option = support::result_cell(lua_state, 1)
                        .filter(|cell| support::cell_tag(cell) == TAG_TABLE);
                }
            }
        }
        if identity_option.is_none() {
            if let Some(identity_thread) = dependency_function("raw_get_thread_identity_thread") {
                let count = support::call_lua(lua_state, pcall,
                    &[support::function_cell(identity_thread), thread])?;
                if count >= 2 && support::result_boolean(lua_state, 0) {
                    if let Some(identity) = support::result_cell(lua_state, 1).as_ref().and_then(number_value) {
                        if identity == identity.floor() && (0.0..=8.0).contains(&identity) {
                            identity_option = Some(support::number_cell(identity));
                        }
                    }
                }
            }
        }
    }
    if let Some(script) = script_option.as_ref() {
        if !typeof_is_instance(lua_state, script)? {
            return Err(raise(lua_state, "trampolinecall script must be an Instance"));
        }
    }
    if let Some(environment) = environment_option.as_ref() {
        if support::cell_tag(environment) != TAG_TABLE {
            return Err(raise(lua_state, "trampolinecall env must be a table"));
        }
    }
    if let Some(identity) = identity_option.as_ref() {
        if support::cell_tag(identity) != 3 {
            return Err(raise(lua_state, "trampolinecall identity must be a number"));
        }
        let value = number_value(identity).unwrap_or(f64::NAN);
        if value.is_nan() || value != value.floor() || value == 1.0 || !(0.0..=8.0).contains(&value) {
            return Err(raise(lua_state,
                "trampolinecall identity must be 0 or an integer from 2 to 8"));
        }
    }
    if let Some(line) = line_option.as_ref() {
        if support::cell_tag(line) != 3 {
            return Err(raise(lua_state, "trampolinecall line must be a number"));
        }
    }

    let mut actual_target = target;
    if let Some(environment) = environment_option {
        if let Some(islclosure) = support::global_function(lua_state, "islclosure") {
            let count = support::call_lua(lua_state, islclosure, &[target])?;
            let is_lua = count >= 1 && truthy(support::result_cell(lua_state, 0));
            if is_lua {
                let Some(clonefunction) = support::global_function(lua_state, "clonefunction")
                    else { return Ok(0); };
                let count = support::call_lua(lua_state, clonefunction, &[target])?;
                let cloned = if count >= 1 { support::result_cell(lua_state, 0) } else { None };
                let Some(cloned) = cloned.filter(|cell| support::cell_tag(cell) == TAG_FUNCTION)
                    else { return Err(raise(lua_state, "trampolinecall could not clone the target")); };
                let Some(setfenv) = support::global_function(lua_state, "setfenv") else { return Ok(0); };
                let count = support::call_lua(lua_state, setfenv, &[cloned, environment])?;
                if count < 1 || !result_ok(lua_state, 0) {
                    let reason = if count >= 2 { support::result_cell(lua_state, 1)
                        .and_then(|cell| support::string_value(&cell)) } else { None };
                    return Err(raise(lua_state, reason.as_deref().unwrap_or("trampolinecall setfenv failed")));
                }
                actual_target = cloned;
            }
        }
    }
    let original_identity = match dependency_function("raw_getthreadidentity") {
        Some(raw) => {
            let count = support::call_lua(lua_state, raw, &[])?;
            if count >= 1 { support::result_cell(lua_state, 0) } else { None }
        }
        None => None,
    };
    if let Some(identity) = identity_option.as_ref() {
        if let Some(setter) = dependency_function("raw_setthreadidentity") {
            let count = support::call_lua(lua_state, setter, &[*identity])?;
            let changed = support::result_cell(lua_state, 0);
            if changed.as_ref().is_some_and(|cell| support::cell_tag(cell) == 1 && cell[0] == 0) {
                let reason = if count >= 2 { support::result_cell(lua_state, 1)
                    .and_then(|cell| support::string_value(&cell)) } else { None };
                return Err(raise(lua_state, reason.as_deref().unwrap_or("trampolinecall identity is out of range")));
            }
        }
    }
    let thread = match dependency_function("raw_coroutine_running") {
        Some(running) => match support::call_lua(lua_state, running, &[]) {
            Ok(count) if count >= 1 => support::result_cell(lua_state, 0),
            _ => None,
        },
        None => None,
    };
    let _thread_keep = thread.as_ref().and_then(|cell| support::Keep::store(lua_state, cell));
    let _environment_keep = environment_option.as_ref()
        .and_then(|cell| support::Keep::store(lua_state, cell));
    let previous = trampoline_slot(thread.as_ref());
    let _previous_keep = previous.as_ref().and_then(|cell| support::Keep::store(lua_state, cell));
    let Some(active) = support::create_table(lua_state, 0, 10) else { return Ok(0); };
    for (name, value) in [
        ("target", actual_target),
        ("callstack", callstack),
        ("identity", identity_option.unwrap_or_else(support::nil_cell)),
        ("fake_thread", thread_option.unwrap_or_else(support::nil_cell)),
        ("owner_thread", thread.unwrap_or_else(support::nil_cell)),
        ("script", script_option.unwrap_or_else(support::nil_cell)),
        ("env", environment_option.unwrap_or_else(support::nil_cell)),
        ("line", line_option.unwrap_or_else(support::nil_cell)),
        ("spoof_caller", support::boolean_cell(boolean_field(options_table, "__spoof_caller") == Some(true))),
    ] {
        if !support::set_field_value(lua_state, active, name, &value) { return Ok(0); }
    }
    if !set_trampoline_slot(lua_state, thread.as_ref(), &support::table_cell(active)) {
        return Ok(0);
    }
    let varargs = unpack_arguments(packed);
    let mut call_arguments = vec![actual_target];
    call_arguments.extend(varargs);
    let Some(pcall) = pcall else { return Ok(0); };
    let count = support::call_lua(lua_state, pcall, &call_arguments)?;
    let Some(results) = support::create_table(lua_state, count as i32, 0) else { return Ok(0); };
    for index in 0..count {
        if let Some(cell) = support::result_cell(lua_state, index) {
            support::set_table_value(lua_state, &support::table_cell(results),
                &support::number_cell((index + 1) as f64), &cell);
        }
    }
    let Some(_results_keep) = support::Keep::store(lua_state, &support::table_cell(results))
        else { return Ok(0); };
    if identity_option.is_some() {
        if let (Some(setter), Some(identity)) = (dependency_function("raw_setthreadidentity"), original_identity) {
            let _ = support::call_lua(lua_state, setter, &[identity]);
        }
    }
    let previous = _previous_keep.as_ref().and_then(|keep| keep.get());
    let _ = set_trampoline_slot(lua_state, thread.as_ref(),
        previous.as_ref().unwrap_or(&support::nil_cell()));
    let first = support::lookup_number_field(results, 1)
        .map(|(value, tag)| support::cell_from(value, tag)).unwrap_or_else(support::nil_cell);
    if truthy(Some(first)) {
        if support::push_boolean(lua_state, true) == 0 { return Ok(0); }
        let mut pushed = 1usize;
        for index in 2..=count {
            let cell = support::lookup_number_field(results, index)
                .map(|(value, tag)| support::cell_from(value, tag)).unwrap_or_else(support::nil_cell);
            if !support::push_cell(lua_state, &cell) { break; }
            pushed += 1;
        }
        Ok(pushed)
    } else {
        if support::push_boolean(lua_state, false) == 0 { return Ok(0); }
        let second = if count >= 2 { support::lookup_number_field(results, 2)
            .map(|(value, tag)| support::cell_from(value, tag)).unwrap_or_else(support::nil_cell) }
            else { support::nil_cell() };
        if !support::push_cell(lua_state, &second) { return Ok(1); }
        Ok(2)
    }
}

fn boolean_field(table: usize, name: &str) -> Option<bool> {
    field(table, name).filter(|cell| support::cell_tag(cell) == 1).map(|cell| cell[0] != 0)
}

fn typeof_is_instance(lua_state: usize, value: &Cell) -> Result<bool, usize> {
    let Some(type_of) = support::global_function(lua_state, "typeof") else { return Ok(false); };
    let count = support::call_lua(lua_state, type_of, &[*value])?;
    Ok(count >= 1 && support::result_cell(lua_state, 0)
        .and_then(|cell| support::string_value(&cell)).as_deref() == Some("Instance"))
}

fn result_ok(lua_state: usize, index: usize) -> bool {
    support::result_cell(lua_state, index).is_some_and(|cell|
        support::cell_tag(&cell) != TAG_NIL && !(support::cell_tag(&cell) == 1 && cell[0] == 0))
}

fn string_bytes(cell: &Cell) -> Option<Vec<u8>> {
    if support::cell_tag(cell) != 5 { return None; }
    let string = support::cell_address(cell);
    if !guest::memory::plausible_ptr(string)
        || guest::memory::read_u8(string + 1) != Some(5u8) { return None; }
    let length = guest::memory::read_u32(string + guest::layout::TSTRING_LEN)? as usize;
    if length > 1024 * 1024 { return None; }
    let mut bytes = vec![0u8; length];
    if length > 0 && !guest::memory::read_raw(string + guest::layout::TSTRING_DATA, &mut bytes) {
        return None;
    }
    Some(bytes)
}

fn seal_equal_bytes(left: &[u8], right: &[u8]) -> bool {
    if left.len() != right.len() { return false; }
    let mut difference = 0u8;
    for (left, right) in left.iter().zip(right) {
        difference |= left ^ right;
    }
    difference == 0
}

unsafe extern "sysv64" fn seal_equal_native(lua_state: usize) -> i32 {
    let left = support::argument_cell(lua_state, 1).and_then(|cell| string_bytes(&cell));
    let right = support::argument_cell(lua_state, 2).and_then(|cell| string_bytes(&cell));
    let equal = match (left, right) {
        (Some(left), Some(right)) => seal_equal_bytes(&left, &right),
        _ => false,
    };
    support::push_boolean(lua_state, equal)
}

fn is_instance_value(lua_state: usize, cell: &Cell) -> Result<bool, usize> {
    let Some(type_of) = support::global_function(lua_state, "typeof") else { return Ok(false); };
    let count = support::call_lua(lua_state, type_of, &[*cell])?;
    Ok(count >= 1 && support::result_cell(lua_state, 0)
        .and_then(|cell| support::string_value(&cell)).as_deref() == Some("Instance"))
}

fn raw_equal(left: &Cell, right: &Cell) -> bool {
    if support::cell_tag(left) != support::cell_tag(right) {
        return false;
    }
    if support::cell_tag(left) == 3 {
        return number_value(left) == number_value(right);
    }
    support::cell_address(left) == support::cell_address(right)
}

fn same_instance(lua_state: usize, left: &Cell, right: &Cell) -> Result<bool, usize> {
    if raw_equal(left, right) { return Ok(true); }
    if !is_instance_value(lua_state, left)? || !is_instance_value(lua_state, right)? {
        return Ok(false);
    }
    let compare = support::global_function(lua_state, "__synapse_compareinstances_raw");
    let Some(compare) = compare else { return Ok(raw_equal(left, right)); };
    let Some(pcall) = support::global_function(lua_state, "pcall") else { return Ok(false); };
    let count = support::call_lua(lua_state, pcall,
        &[support::function_cell(compare), *left, *right])?;
    Ok(count >= 2 && support::result_boolean(lua_state, 0)
        && support::result_cell(lua_state, 1).is_some_and(|cell|
            support::cell_tag(&cell) == 1 && cell[0] != 0))
}

unsafe extern "sysv64" fn same_instance_native(lua_state: usize) -> i32 {
    support::finish((|| -> Result<usize, usize> {
        let left = support::argument_cell(lua_state, 1).unwrap_or_else(support::nil_cell);
        let right = support::argument_cell(lua_state, 2).unwrap_or_else(support::nil_cell);
        let equal = same_instance(lua_state, &left, &right)?;
        Ok(support::push_boolean(lua_state, equal) as usize)
    })())
}

// ---------------------------------------------------------------------------
// protect_gui: namecall guard over hidden Instance subtrees.
// ---------------------------------------------------------------------------

const MAX_WALK: usize = 4096;

static PROTECT_STATE: AtomicUsize = AtomicUsize::new(0);
static PROTECT_DEPTH: AtomicUsize = AtomicUsize::new(0);
static PROTECT_NAMECALL_THUNK: AtomicUsize = AtomicUsize::new(0);
static RUNNING_THUNK: AtomicUsize = AtomicUsize::new(0);

fn should_swap_running(installed: bool, current_is_running: bool) -> bool {
    !installed || !current_is_running
}

unsafe extern "sysv64" fn running_native(lua_state: usize) -> i32 {
    support::finish((|| -> Result<usize, usize> {
        if let Some(active) = active_state(lua_state)? {
            if let Some(fake) = field(support::cell_address(&active), "fake_thread")
                .filter(|cell| support::cell_tag(cell) != TAG_NIL) {
                return Ok(if support::push_cell(lua_state, &fake) { 1 } else { 0 });
            }
        }
        match dependency_function("raw_coroutine_running") {
            Some(raw) => support::call_lua(lua_state, raw, &[]),
            None => Ok(0),
        }
    })())
}

unsafe extern "sysv64" fn install_running_native(lua_state: usize) -> i32 {
    support::finish(install_running(lua_state))
}

fn install_running(lua_state: usize) -> Result<usize, usize> {
    {
        let thunk = RUNNING_THUNK.load(Ordering::Acquire);
        if thunk == 0 { return Ok(0); }
        let Some(running) = support::push_closure(lua_state, thunk, c"running", &[])
            else { return Ok(0); };
        let Some(_running_keep) = support::Keep::store(lua_state, &support::function_cell(running))
            else { return Ok(0); };
        let running_cell = support::function_cell(running);
        let Some(coroutine) = support::global_table(lua_state, "coroutine") else { return Ok(0); };
        let mut installed = true;
        if let Err(address) = support::newindex_object(lua_state, &support::table_cell(coroutine),
            "running", &running_cell) {
            if address == usize::MAX { return Err(address); }
            installed = false;
            reset_frame(lua_state);
        }
        let current = support::lookup_string_field(coroutine, "running")
            .map(|(value, tag)| support::cell_from(value, tag));
        let current_is_running = current.as_ref().is_some_and(|cell|
            support::cell_tag(cell) == TAG_FUNCTION && support::cell_address(cell) == running);
        if should_swap_running(installed, current_is_running) {
            let Some(proxy) = support::create_table(lua_state, 0, 0) else { return Ok(0); };
            let Some(_proxy_keep) = support::Keep::store(lua_state, &support::table_cell(proxy))
                else { return Ok(0); };
            let mut key = support::nil_cell();
            while let Some((entry_key, value)) = next_entry(lua_state, coroutine, &key)? {
                key = entry_key;
                support::set_table_value(lua_state, &support::table_cell(proxy), &key, &value);
            }
            let _ = support::set_field_value(lua_state, proxy, "running", &running_cell);
            if let Some(getgenv) = support::global_function(lua_state, "getgenv") {
                let count = support::call_lua(lua_state, getgenv, &[])?;
                if count >= 1 {
                    if let Some(environment) = support::result_cell(lua_state, 0)
                        .filter(|cell| support::cell_tag(cell) == TAG_TABLE) {
                        let _ = support::set_field_value(lua_state, support::cell_address(&environment),
                            "coroutine", &support::table_cell(proxy));
                    }
                }
            }
        }
        Ok(0)
    }
}

/// Publishes the thread-facing globals the wrapper used to assign by hand.
unsafe extern "sysv64" fn install_thread_globals_native(lua_state: usize) -> i32 {
    install_thread_globals(lua_state);
    0
}

fn install_thread_globals(lua_state: usize) {
    for (name, provider) in [
        ("getthreadidentity", "__synx_getthreadidentity_raw"),
        ("checkcaller", "__synx_checkcaller_raw"),
        ("getcallingscript", "__synx_getcallingscript_raw"),
        ("trampolinecall", "__synx_trampolinecall_raw"),
        ("gettenv", "__synx_gettenv_raw"),
    ] {
        let value = support::global_value(lua_state, provider)
            .unwrap_or_else(support::nil_cell);
        let _ = support::publish_value(lua_state, name, &value);
    }
    let identity = support::global_value(lua_state, "getthreadidentity")
        .unwrap_or_else(support::nil_cell);
    let _ = support::publish_value(lua_state, "getidentity", &identity);
    let _ = support::publish_value(lua_state, "getthreadcontext", &identity);
    let trampoline = support::global_value(lua_state, "trampolinecall")
        .unwrap_or_else(support::nil_cell);
    let _ = support::publish_value(lua_state, "trampoline_call", &trampoline);
}

/// Replaces runonthread with the guarded native when the original exists.
unsafe extern "sysv64" fn install_runonthread_native(lua_state: usize) -> i32 {
    install_runonthread(lua_state);
    0
}

fn install_runonthread(lua_state: usize) {
    let Some(native) = support::global_value(lua_state, "runonthread")
        .filter(|cell| support::cell_tag(cell) == TAG_FUNCTION) else { return; };
    if let Some(dependencies) = dependencies() {
        let _ = support::set_field_value(lua_state, dependencies,
            "native_runonthread", &native);
    }
    let replacement = support::global_value(lua_state, "__synx_runonthread_raw")
        .unwrap_or_else(support::nil_cell);
    let _ = support::publish_value(lua_state, "runonthread", &replacement);
    let _ = support::publish_value(lua_state, "run_on_thread", &replacement);
}

struct DepthGuard;

impl DepthGuard {
    fn enter() -> Self {
        PROTECT_DEPTH.fetch_add(1, Ordering::AcqRel);
        Self
    }
}

impl Drop for DepthGuard {
    fn drop(&mut self) {
        PROTECT_DEPTH.fetch_sub(1, Ordering::AcqRel);
    }
}

fn protect_depth() -> usize { PROTECT_DEPTH.load(Ordering::Acquire) }

fn protect_cell() -> Option<usize> {
    Some(PROTECT_STATE.load(Ordering::Acquire)).filter(|&value| value != 0)
}

fn reset_frame(lua_state: usize) {
    if let Some(base) = guest::memory::read_ptr(lua_state + guest::layout::LS_BASE) {
        let _ = guest::memory::write_ptr(lua_state + guest::layout::LS_TOP, base);
    }
}

fn safe_index(lua_state: usize, object: &Cell, name: &str) -> Result<Option<Cell>, usize> {
    match support::index_object(lua_state, object, name) {
        Ok(value) => Ok(value),
        Err(address) if address == usize::MAX => Err(address),
        Err(_) => { reset_frame(lua_state); Ok(None) }
    }
}

fn safe_method(lua_state: usize, object: &Cell, name: &str, extra: &[Cell])
    -> Result<Option<usize>, usize> {
    match support::call_object(lua_state, object, name, extra) {
        Ok(count) => Ok(Some(count)),
        Err(address) if address == usize::MAX => Err(address),
        Err(_) => { reset_frame(lua_state); Ok(None) }
    }
}

fn root_membership(direct: bool, root: bool) -> bool {
    direct || root
}

fn is_protected(lua_state: usize, state: usize, instance: &Cell) -> Result<bool, usize> {
    let mut direct = false;
    if let Some(protected) = field(state, "protected").filter(|cell| support::cell_tag(cell) == TAG_TABLE) {
        if let Some((value, tag)) = support::lookup_object_field(support::cell_address(&protected),
            support::cell_address(instance), support::cell_tag(instance) & support::TAG_MASK) {
            direct = tag & support::TAG_MASK == 1 && value != 0;
        }
    }
    let mut root_match = false;
    if let Some(roots) = field(state, "roots").filter(|cell| support::cell_tag(cell) == TAG_TABLE) {
        let roots = support::cell_address(&roots);
        for index in 1..=MAX_BUNDLE_ITEMS {
            let Some((value, tag)) = support::lookup_number_field(roots, index) else { break; };
            let root = support::cell_from(value, tag);
            if same_instance(lua_state, &root, instance)? { root_match = true; break; }
        }
    }
    Ok(root_membership(direct, root_match))
}

fn guarded_method(method: &str) -> bool {
    matches!(method, "GetChildren" | "GetDescendants" | "FindFirstChild"
        | "FindFirstChildOfClass" | "FindFirstChildWhichIsA")
}

fn recursive_option(cell: &Cell) -> Option<bool> {
    match support::cell_tag(cell) {
        1 => Some(cell[0] != 0),
        TAG_NIL => Some(false),
        _ => None,
    }
}

fn is_hidden_root(lua_state: usize, state: usize, instance: &Cell) -> Result<bool, usize> {
    let mut current = Some(*instance);
    let mut steps = 0usize;
    while let Some(instance) = current {
        if is_protected(lua_state, state, &instance)? { return Ok(true); }
        current = safe_index(lua_state, &instance, "Parent")?;
        steps += 1;
        if steps >= MAX_WALK { break; }
    }
    Ok(false)
}

fn empty_table(lua_state: usize) -> Option<Cell> {
    support::create_table(lua_state, 0, 0).map(support::table_cell)
}

fn raw_children(lua_state: usize, instance: &Cell) -> Result<Cell, usize> {
    match safe_method(lua_state, instance, "GetChildren", &[])? {
        Some(count) if count >= 1 => {
            if let Some(children) = support::result_cell(lua_state, 0).filter(|cell| support::cell_tag(cell) == TAG_TABLE) {
                return Ok(children);
            }
        }
        _ => {}
    }
    Ok(empty_table(lua_state).unwrap_or_else(support::nil_cell))
}

fn filter_children(lua_state: usize, state: usize, list: Cell, root: Cell) -> Result<Cell, usize> {
    if support::cell_tag(&list) != TAG_TABLE { return Ok(list); }
    if is_hidden_root(lua_state, state, &root)? {
        return empty_table(lua_state).ok_or(0);
    }
    let Some(_list_keep) = support::Keep::store(lua_state, &list) else { return Err(0); };
    let list = _list_keep.get().unwrap_or(list);
    let Some(output) = support::create_table(lua_state, 0, 0) else { return Err(0); };
    let Some(_output_keep) = support::Keep::store(lua_state, &support::table_cell(output))
        else { return Err(0); };
    let mut written = 0usize;
    for index in 1..=MAX_BUNDLE_ITEMS {
        let Some(child) = support::lookup_number_field(support::cell_address(&list), index)
            .map(|(value, tag)| support::cell_from(value, tag)) else { break; };
        if !is_protected(lua_state, state, &child)? {
            written += 1;
            support::set_table_value(lua_state, &support::table_cell(output),
                &support::number_cell(written as f64), &child);
        }
    }
    Ok(_output_keep.get().unwrap_or_else(|| support::table_cell(output)))
}

fn filter_descendants(lua_state: usize, state: usize, list: Cell, root: Cell)
    -> Result<Cell, usize> {
    if support::cell_tag(&list) != TAG_TABLE { return Ok(list); }
    if is_hidden_root(lua_state, state, &root)? {
        return empty_table(lua_state).ok_or(0);
    }
    let Some(_list_keep) = support::Keep::store(lua_state, &list) else { return Err(0); };
    let Some(_root_keep) = support::Keep::store(lua_state, &root) else { return Err(0); };
    let list = _list_keep.get().unwrap_or(list);
    let root = _root_keep.get().unwrap_or(root);
    let Some(output) = support::create_table(lua_state, 0, 0) else { return Err(0); };
    let Some(_output_keep) = support::Keep::store(lua_state, &support::table_cell(output))
        else { return Err(0); };
    let mut written = 0usize;
    for index in 1..=MAX_BUNDLE_ITEMS {
        let Some(item) = support::lookup_number_field(support::cell_address(&list), index)
            .map(|(value, tag)| support::cell_from(value, tag)) else { break; };
        if is_protected(lua_state, state, &item)? { continue; }
        let mut hidden = false;
        let mut parent = safe_index(lua_state, &item, "Parent")?;
        let mut steps = 0usize;
        while let Some(current) = parent {
            if same_instance(lua_state, &current, &root)? { break; }
            if is_protected(lua_state, state, &current)? { hidden = true; break; }
            parent = safe_index(lua_state, &current, "Parent")?;
            steps += 1;
            if steps >= MAX_WALK { break; }
        }
        if !hidden {
            written += 1;
            support::set_table_value(lua_state, &support::table_cell(output),
                &support::number_cell(written as f64), &item);
        }
    }
    Ok(_output_keep.get().unwrap_or_else(|| support::table_cell(output)))
}

#[derive(Clone)]
enum Matcher {
    Name(String),
    Class(String),
    IsA(String),
}

fn matcher_matches(lua_state: usize, matcher: &Matcher, child: &Cell) -> Result<bool, usize> {
    match matcher {
        Matcher::Name(name) => Ok(safe_index(lua_state, child, "Name")?
            .and_then(|cell| support::string_value(&cell)).as_deref() == Some(name.as_str())),
        Matcher::Class(class) => Ok(safe_index(lua_state, child, "ClassName")?
            .and_then(|cell| support::string_value(&cell)).as_deref() == Some(class.as_str())),
        Matcher::IsA(class) => {
            let Some(class_cell) = support::push_text(lua_state, class) else { return Ok(false); };
            let Some(count) = safe_method(lua_state, child, "IsA", &[class_cell])? else {
                return Ok(false);
            };
            Ok(count >= 1 && support::result_cell(lua_state, 0).is_some_and(|cell|
                support::cell_tag(&cell) == 1 && cell[0] != 0))
        }
    }
}

fn find_descendant(lua_state: usize, state: usize, root: &Cell, matcher: &Matcher,
    recursive: bool) -> Result<Option<Cell>, usize> {
    if is_hidden_root(lua_state, state, root)? { return Ok(None); }
    let queue = raw_children(lua_state, root)?;
    let Some(_queue_keep) = support::Keep::store(lua_state, &queue) else { return Err(0); };
    let queue = _queue_keep.get().unwrap_or(queue);
    let queue = support::cell_address(&queue);
    let mut index = 1usize;
    while index <= table_length(queue) {
        let Some(child) = support::lookup_number_field(queue, index)
            .map(|(value, tag)| support::cell_from(value, tag)) else { break; };
        index += 1;
        if is_protected(lua_state, state, &child)? { continue; }
        if matcher_matches(lua_state, matcher, &child)? { return Ok(Some(child)); }
        if recursive {
            let children = raw_children(lua_state, &child)?;
            if support::cell_tag(&children) == TAG_TABLE {
                let length = table_length(support::cell_address(&children));
                for child_index in 1..=length {
                    if let Some((value, tag)) = support::lookup_number_field(
                        support::cell_address(&children), child_index) {
                        let position = table_length(queue) + 1;
                        support::set_table_value(lua_state, &support::table_cell(queue),
                            &support::number_cell(position as f64), &support::cell_from(value, tag));
                    }
                }
            }
        }
    }
    Ok(None)
}

fn call_previous(lua_state: usize, state: usize, packed: usize) -> Result<usize, usize> {
    let Some(previous) = field(state, "previous_namecall").filter(|cell| support::cell_tag(cell) == TAG_FUNCTION)
        else { return Ok(0); };
    let values = unpack_arguments(packed);
    support::call_lua(lua_state, support::cell_address(&previous), &values)
}

fn protected_namecall(lua_state: usize) -> Result<usize, usize> {
    let Some(closure) = current_closure(lua_state) else { return Ok(0); };
    let Some(state) = upvalue(closure, 0).filter(|cell| support::cell_tag(cell) == TAG_TABLE)
        else { return Ok(0); };
    let state = support::cell_address(&state);
    let Some(packed) = pack_arguments(lua_state, 1) else { return Ok(0); };
    let Some(_packed_keep) = support::Keep::store(lua_state, &support::table_cell(packed))
        else { return Ok(0); };
    let roots_length = field(state, "roots").filter(|cell| support::cell_tag(cell) == TAG_TABLE)
        .map(|cell| table_length(support::cell_address(&cell))).unwrap_or(0);
    if protect_depth() > 0 || roots_length == 0 { return call_previous(lua_state, state, packed); }
    let Some(method) = support::global_function(lua_state, "getnamecallmethod")
        .map(|function| support::call_lua(lua_state, function, &[]))
        .transpose()?
        .filter(|&count| count >= 1)
        .and_then(|_| support::result_cell(lua_state, 0))
        .and_then(|cell| support::string_value(&cell)) else {
        return call_previous(lua_state, state, packed);
    };
    if !guarded_method(&method) {
        return call_previous(lua_state, state, packed);
    }
    let is_executor = match support::global_function(lua_state, "checkcaller") {
        Some(function) => match support::call_lua(lua_state, function, &[]) {
            Ok(count) => count >= 1 && support::truthy(support::result_cell(lua_state, 0)),
            Err(address) if address == usize::MAX => return Err(address),
            Err(_) => false,
        },
        None => false,
    };
    if is_executor { return call_previous(lua_state, state, packed); }
    let self_cell = support::lookup_number_field(packed, 1)
        .map(|(value, tag)| support::cell_from(value, tag)).unwrap_or_else(support::nil_cell);
    if method == "GetChildren" || method == "GetDescendants" {
        let count = call_previous(lua_state, state, packed)?;
        let result = if count >= 1 { support::result_cell(lua_state, 0) } else { None }
            .unwrap_or_else(support::nil_cell);
        let filtered = if method == "GetChildren" {
            filter_children(lua_state, state, result, self_cell)?
        } else {
            filter_descendants(lua_state, state, result, self_cell)?
        };
        return Ok(if support::push_cell(lua_state, &filtered) { 1 } else { 0 });
    }
    let first = support::lookup_number_field(packed, 2)
        .map(|(value, tag)| support::cell_from(value, tag)).unwrap_or_else(support::nil_cell);
    let Some(first_text) = support::string_value(&first) else {
        return call_previous(lua_state, state, packed);
    };
    let packed_count = field(packed, "n").as_ref().and_then(number_value).unwrap_or(0.0) as usize;
    let recursive = if packed_count >= 3 {
        match support::lookup_number_field(packed, 3) {
            Some((value, tag)) => match recursive_option(&support::cell_from(value, tag)) {
                Some(flag) => flag,
                None => return call_previous(lua_state, state, packed),
            },
            None => false,
        }
    } else { false };
    let matcher = match method.as_str() {
        "FindFirstChild" => Matcher::Name(first_text),
        "FindFirstChildOfClass" => Matcher::Class(first_text),
        _ => Matcher::IsA(first_text),
    };
    let _guard = DepthGuard::enter();
    match find_descendant(lua_state, state, &self_cell, &matcher, recursive)? {
        Some(child) => Ok(if support::push_cell(lua_state, &child) { 1 } else { 0 }),
        None => Ok(support::push_nil(lua_state) as usize),
    }
}

unsafe extern "sysv64" fn protected_namecall_native(lua_state: usize) -> i32 {
    support::finish(protected_namecall(lua_state))
}

fn ensure_protect_hook(lua_state: usize) -> Result<usize, usize> {
    if let Some(state) = protect_cell() { return Ok(state); }
    let Some(state) = support::create_table(lua_state, 0, 4) else { return Err(0); };
    let Some(protected) = support::create_table(lua_state, 0, 8) else { return Err(0); };
    let Some(roots) = support::create_table(lua_state, 0, 8) else { return Err(0); };
    let _ = support::set_field_value(lua_state, state, "protected", &support::table_cell(protected));
    let _ = support::set_field_value(lua_state, state, "roots", &support::table_cell(roots));
    let _ = support::set_field_value(lua_state, state, "depth", &support::number_cell(0.0));
    if !support::root(lua_state, &support::table_cell(state)) { return Err(0); }
    PROTECT_STATE.store(state, Ordering::Release);
    let thunk = PROTECT_NAMECALL_THUNK.load(Ordering::Acquire);
    if thunk == 0 { return Err(0); }
    let Some(namecall) = support::push_closure(lua_state, thunk, c"protected namecall",
        &[support::table_cell(state)]) else { return Err(0); };
    let (Some(game), Some(hook), Some(pcall)) = (support::global_value(lua_state, "game"),
        support::global_function(lua_state, "hookmetamethod"),
        support::global_function(lua_state, "pcall")) else { return Err(0); };
    let Some(method) = support::push_text(lua_state, "__namecall") else { return Err(0); };
    let count = support::call_lua(lua_state, pcall,
        &[support::function_cell(hook), game, method, support::function_cell(namecall)])?;
    let ok = count >= 1 && support::result_boolean(lua_state, 0);
    if !ok {
        let error_value = if count >= 2 { support::result_cell(lua_state, 1) }
            else { None }.unwrap_or_else(support::nil_cell);
        let _ = support::push_cell(lua_state, &error_value);
        return Err(0);
    }
    if let Some(previous) = support::result_cell(lua_state, 1) {
        let _ = support::set_field_value(lua_state, state, "previous_namecall", &previous);
    }
    if support::push_cell(lua_state, &support::table_cell(state)) { Ok(1) } else { Ok(0) }
}

unsafe extern "sysv64" fn script_environment_for_native(lua_state: usize) -> i32 {
    support::finish((|| -> Result<usize, usize> {
        let script = support::argument_cell(lua_state, 1).unwrap_or_else(support::nil_cell);
        let class = support::index_object(lua_state, &script, "ClassName")?;
        let is_module = class.and_then(|cell| support::string_value(&cell)).as_deref()
            == Some("ModuleScript");
        let provider = support::global_function(lua_state,
            if is_module { "getmenv" } else { "getsenv" });
        let Some(provider) = provider else { return Ok(support::push_nil(lua_state) as usize); };
        let Some(pcall) = support::global_function(lua_state, "pcall") else { return Ok(0); };
        let count = support::call_lua(lua_state, pcall,
            &[support::function_cell(provider), script])?;
        if count >= 2 && support::result_boolean(lua_state, 0) {
            if let Some(environment) = support::result_cell(lua_state, 1)
                .filter(|cell| support::cell_tag(cell) == TAG_TABLE) {
                return Ok(if support::push_cell(lua_state, &environment) { 1 } else { 0 });
            }
        }
        Ok(support::push_nil(lua_state) as usize)
    })())
}

fn line_limit(source: Option<&str>) -> f64 {
    source.map(|text| text.matches('\n').count() as f64 + 1.0).unwrap_or(1000.0)
}

unsafe extern "sysv64" fn script_line_limit_native(lua_state: usize) -> i32 {
    let script = support::argument_cell(lua_state, 1).unwrap_or_else(support::nil_cell);
    match support::index_object(lua_state, &script, "Source") {
        Ok(Some(source)) =>
            support::push_number(lua_state, line_limit(support::string_value(&source).as_deref())),
        Ok(None) => support::push_number(lua_state, 1000.0),
        Err(address) if address == usize::MAX => -1,
        Err(_) => support::push_number(lua_state, 1000.0),
    }
}

// ---------------------------------------------------------------------------
// Section C: original-environment proxies.
// ---------------------------------------------------------------------------

fn raw_original_index(lua_state: usize, target: Cell, key: Cell)
    -> Result<Option<Cell>, usize> {
    let Some(_key_keep) = support::Keep::store(lua_state, &key) else { return Ok(None); };
    let key = _key_keep.get().unwrap_or(key);
    let Some(getrawmetatable) = support::global_function(lua_state, "getrawmetatable")
        else { return Ok(None); };
    let count = support::call_lua(lua_state, getrawmetatable, &[target])?;
    if count >= 1 {
        if let Some(metatable) = support::result_cell(lua_state, 0).filter(|cell| support::cell_tag(cell) == TAG_TABLE) {
            let metatable = support::cell_address(&metatable);
            if let Some((indexer, tag)) = support::lookup_string_field(metatable, "__index") {
                let indexer_cell = support::cell_from(indexer, tag);
                if tag & support::TAG_MASK == TAG_FUNCTION {
                    let callable = original_callable(lua_state, indexer_cell)?;
                    if support::cell_tag(&callable) == TAG_FUNCTION {
                        let count = support::call_lua(lua_state, support::cell_address(&callable),
                            &[target, key])?;
                        return Ok((count >= 1).then(|| support::result_cell(lua_state, 0)).flatten());
                    }
                } else if tag & support::TAG_MASK == TAG_TABLE {
                    return Ok(table_index(indexer, &key));
                }
            }
        }
    }
    if support::cell_tag(&target) == TAG_TABLE {
        return Ok(table_index(support::cell_address(&target), &key));
    }
    Ok(None)
}

fn set_proxy_field(lua_state: usize, table: usize, name: &str, value: &Cell) -> bool {
    support::set_field_value(lua_state, table, name, value)
}

fn build_proxy(lua_state: usize, target: Cell, instance: bool) -> Result<Cell, usize> {
    let Some(proxy) = support::create_table(lua_state, 0, 2) else { return Err(0); };
    let _proxy_keep = support::Keep::store(lua_state, &support::table_cell(proxy));
    if instance {
        if let Some(proxies) = dependency("instance_proxies").filter(|cell| support::cell_tag(cell) == TAG_TABLE) {
            support::set_table_value(lua_state, &support::table_cell(support::cell_address(&proxies)),
                &support::table_cell(proxy), &support::boolean_cell(true));
        }
    }
    if let Some(targets) = dependency("proxy_targets").filter(|cell| support::cell_tag(cell) == TAG_TABLE) {
        support::set_table_value(lua_state, &support::table_cell(support::cell_address(&targets)),
            &support::table_cell(proxy), &target);
    }
    let Some(metatable) = support::create_table(lua_state, 0, 2) else { return Err(0); };
    let index_thunk = ORIGINAL_INDEX_THUNK.load(Ordering::Acquire);
    let newindex_thunk = ORIGINAL_NEWINDEX_THUNK.load(Ordering::Acquire);
    if index_thunk == 0 || newindex_thunk == 0 { return Err(0); }
    let Some(index) = support::push_closure(lua_state, index_thunk, c"original index",
        &[support::table_cell(proxy), target, support::boolean_cell(instance)]) else {
        return Err(0);
    };
    let _ = set_proxy_field(lua_state, metatable, "__index", &support::function_cell(index));
    pop_cells(lua_state, 1);
    let Some(newindex) = support::push_closure(lua_state, newindex_thunk, c"original newindex", &[])
        else { return Err(0); };
    let _ = set_proxy_field(lua_state, metatable, "__newindex", &support::function_cell(newindex));
    pop_cells(lua_state, 1);
    let Some(setmetatable) = support::global_function(lua_state, "setmetatable") else { return Err(0); };
    let proxy_cell = support::table_cell(proxy);
    let _ = support::call_lua(lua_state, setmetatable, &[proxy_cell, support::table_cell(metatable)])?;
    Ok(proxy_cell)
}

unsafe extern "sysv64" fn original_index_native(lua_state: usize) -> i32 {
    support::finish((|| -> Result<usize, usize> {
        let Some(closure) = current_closure(lua_state) else { return Ok(0); };
        let Some(proxy) = upvalue(closure, 0) else { return Ok(0); };
        let Some(target) = upvalue(closure, 1) else { return Ok(0); };
        let instance = upvalue(closure, 2).is_some_and(|cell| boolean_value(&cell));
        let key = support::argument_cell(lua_state, 2).unwrap_or_else(support::nil_cell);
        let Some(value) = raw_original_index(lua_state, target, key)? else {
            return Ok(support::push_nil(lua_state) as usize);
        };
        if instance && support::cell_tag(&value) == TAG_FUNCTION {
            let thunk = INSTANCE_METHOD_THUNK.load(Ordering::Acquire);
            if thunk == 0 { return Ok(0); }
            return Ok(support::push_closure(lua_state, thunk, c"original method",
                &[proxy, target, value]).map_or(0, |_| 1));
        }
        if instance && support::cell_tag(&value) == 8 {
            let proxy = build_proxy(lua_state, value, true)?;
            return Ok(if support::push_cell(lua_state, &proxy) { 1 } else { 0 });
        }
        Ok(if support::push_cell(lua_state, &value) { 1 } else { 0 })
    })())
}

unsafe extern "sysv64" fn instance_method_native(lua_state: usize) -> i32 {
    support::finish((|| -> Result<usize, usize> {
        let Some(closure) = current_closure(lua_state) else { return Ok(0); };
        let Some(proxy) = upvalue(closure, 0) else { return Ok(0); };
        let Some(target) = upvalue(closure, 1) else { return Ok(0); };
        let Some(function) = upvalue(closure, 2).filter(|cell| support::cell_tag(cell) == TAG_FUNCTION)
            else { return Ok(0); };
        let self_argument = support::argument_cell(lua_state, 1).unwrap_or_else(support::nil_cell);
        let mut actual = target;
        if !same_cell(&self_argument, &proxy) {
            if let Some(targets) = dependency("proxy_targets").filter(|cell| support::cell_tag(cell) == TAG_TABLE) {
                if let Some((value, tag)) = support::lookup_object_field(support::cell_address(&targets),
                    support::cell_address(&self_argument),
                    support::cell_tag(&self_argument) & support::TAG_MASK) {
                    actual = support::cell_from(value, tag);
                }
            }
        }
        let Some(packed) = pack_arguments(lua_state, 2) else { return Ok(0); };
        let Some(_packed_keep) = support::Keep::store(lua_state, &support::table_cell(packed))
            else { return Ok(0); };
        let callable = original_callable(lua_state, function)?;
        if support::cell_tag(&callable) != TAG_FUNCTION { return Ok(0); }
        let mut arguments = vec![actual];
        arguments.extend(unpack_arguments(packed));
        support::call_lua(lua_state, support::cell_address(&callable), &arguments)
    })())
}

unsafe extern "sysv64" fn original_newindex_native(lua_state: usize) -> i32 {
    support::fail(lua_state, "the original environment proxy is read-only")
}

fn current_closure(lua_state: usize) -> Option<usize> {
    let call_info = guest::memory::read_ptr(lua_state + LS_CALL_INFO)?;
    let slot = guest::memory::read_ptr(call_info + 0x10)
        .filter(|&p| guest::memory::plausible_ptr(p))?;
    let stack = guest::memory::read_ptr(lua_state + LS_STACK)?;
    let top = guest::memory::read_ptr(lua_state + LS_TOP)?;
    if slot < stack || slot >= top || (slot - stack) % TVALUE_STRIDE != 0 { return None; }
    if guest::memory::read_u32(slot + 12)? != TAG_FUNCTION { return None; }
    guest::memory::read_ptr(slot).filter(|&p| guest::memory::plausible_ptr(p))
}

fn upvalue(closure: usize, index: usize) -> Option<Cell> {
    support::read_cell(closure + C_UPREFS + index * TVALUE_STRIDE)
}

fn boolean_value(cell: &Cell) -> bool {
    support::cell_tag(cell) == 1 && cell[0] != 0
}

fn table_index(table: usize, key: &Cell) -> Option<Cell> {
    let found = if support::cell_tag(key) == 3 {
        number_value(key).filter(|value| value.is_finite() && *value >= 0.0
            && value.fract() == 0.0 && *value <= usize::MAX as f64)
            .and_then(|value| support::lookup_number_field(table, value as usize))
    } else {
        support::lookup_object_field(table, support::cell_address(key),
            support::cell_tag(key) & support::TAG_MASK)
    };
    found.map(|(value, tag)| support::cell_from(value, tag))
}

fn original_callable(lua_state: usize, function: Cell) -> Result<Cell, usize> {
    let Some(wrapper) = dependency_function("call_original_fn") else { return Ok(function); };
    let count = support::call_lua(lua_state, wrapper, &[function])?;
    Ok(if count >= 1 { support::result_cell(lua_state, 0).unwrap_or(function) } else { function })
}

unsafe extern "sysv64" fn make_instance_proxy_native(lua_state: usize) -> i32 {
    support::finish((|| -> Result<usize, usize> {
        let target = support::argument_cell(lua_state, 1).unwrap_or_else(support::nil_cell);
        let proxy = build_proxy(lua_state, target, true)?;
        Ok(if support::push_cell(lua_state, &proxy) { 1 } else { 0 })
    })())
}

unsafe extern "sysv64" fn make_table_proxy_native(lua_state: usize) -> i32 {
    support::finish((|| -> Result<usize, usize> {
        let target = support::argument_cell(lua_state, 1).unwrap_or_else(support::nil_cell);
        let proxy = build_proxy(lua_state, target, false)?;
        Ok(if support::push_cell(lua_state, &proxy) { 1 } else { 0 })
    })())
}

unsafe extern "sysv64" fn raw_original_index_native(lua_state: usize) -> i32 {
    support::finish((|| -> Result<usize, usize> {
        let target = support::argument_cell(lua_state, 1).unwrap_or_else(support::nil_cell);
        let key = support::argument_cell(lua_state, 2).unwrap_or_else(support::nil_cell);
        match raw_original_index(lua_state, target, key)? {
            Some(value) => Ok(if support::push_cell(lua_state, &value) { 1 } else { 0 }),
            None => Ok(support::push_nil(lua_state) as usize),
        }
    })())
}

unsafe extern "sysv64" fn getoriginalenv_native(lua_state: usize) -> i32 {
    support::finish((|| -> Result<usize, usize> {
        let object = support::argument_cell(lua_state, 1);
        if object.is_none() || object.as_ref().is_some_and(|cell| support::cell_tag(cell) == TAG_NIL) {
            return match dependency("original_environment").filter(|cell| support::cell_tag(cell) == TAG_TABLE) {
                Some(environment) => Ok(if support::push_cell(lua_state, &environment) { 1 } else { 0 }),
                None => Ok(0),
            };
        }
        let object = object.unwrap();
        let Some(_object_keep) = support::Keep::store(lua_state, &object) else { return Ok(0); };
        let object = _object_keep.get().unwrap_or(object);
        if is_instance_value(lua_state, &object)? {
            let proxy = build_proxy(lua_state, object, true)?;
            return Ok(if support::push_cell(lua_state, &proxy) { 1 } else { 0 });
        }
        if support::cell_tag(&object) == TAG_TABLE {
            let proxy = build_proxy(lua_state, object, false)?;
            return Ok(if support::push_cell(lua_state, &proxy) { 1 } else { 0 });
        }
        Err(raise(lua_state, "getoriginalenv expects an Instance or table"))
    })())
}

unsafe extern "sysv64" fn build_original_environment_native(lua_state: usize) -> i32 {
    support::finish(build_environment(lua_state))
}

fn build_environment(lua_state: usize) -> Result<usize, usize> {
    let Some(original) = dependency("original_environment").filter(|cell| support::cell_tag(cell) == TAG_TABLE)
        else { return Ok(0); };
    let original_table = support::cell_address(&original);
    let Some(_original_keep) = support::Keep::store(lua_state, &original) else { return Ok(0); };
    let Some(snapshot_names) = dependency("snapshot_names").filter(|cell| support::cell_tag(cell) == TAG_TABLE)
        else { return Ok(0); };
    let Some(_names_keep) = support::Keep::store(lua_state, &snapshot_names) else { return Ok(0); };
    let Some(seen) = support::create_table(lua_state, 0, 8) else { return Ok(0); };
    let Some(_seen_keep) = support::Keep::store(lua_state, &support::table_cell(seen))
        else { return Ok(0); };
    pop_cells(lua_state, 1);
    let mut filled = std::collections::HashSet::new();
    for source_name in ["getgenv", "getrenv"] {
        let Some(getter) = support::global_function(lua_state, source_name) else { continue; };
        let count = support::call_lua(lua_state, getter, &[])?;
        if count < 1 { continue; }
        let Some(source) = support::result_cell(lua_state, 0).filter(|cell| support::cell_tag(cell) == TAG_TABLE)
            else { continue; };
        let Some(_source_keep) = support::Keep::store(lua_state, &source) else { return Ok(0); };
        merge_environment(lua_state, support::cell_address(&source), original_table,
            support::cell_address(&snapshot_names), seen, &mut filled)?;
    }
    if let Some(raw_typeof) = dependency("raw_typeof") {
        let cloned = clone_value(lua_state, raw_typeof)?;
        support::set_field_value(lua_state, original_table, "typeof", &cloned);
    }
    Ok(0)
}

fn merge_accepts(key: &str, filled: &std::collections::HashSet<String>) -> bool {
    !key.starts_with("__") && !filled.contains(key)
}

fn merge_environment(lua_state: usize, source: usize, original: usize,
    snapshot_names: usize, seen: usize, filled: &mut std::collections::HashSet<String>)
    -> Result<(), usize> {
    let mut key = support::nil_cell();
    for _ in 0..MAX_BUNDLE_ITEMS {
        let Some((entry_key, value)) = next_entry(lua_state, source, &key)? else { break; };
        let Some(_key_keep) = support::Keep::store(lua_state, &entry_key) else { return Err(0); };
        let Some(_value_keep) = support::Keep::store(lua_state, &value) else { return Err(0); };
        key = _key_keep.get().unwrap_or(entry_key);
        let Some(key_text) = support::string_value(&key) else { continue; };
        if !merge_accepts(&key_text, filled) { continue; }
        let result = if support::cell_tag(&value) == TAG_FUNCTION {
            clone_value(lua_state, value)?
        } else if support::cell_tag(&value) == TAG_TABLE {
            let snapshot = table_index(snapshot_names, &key).is_some_and(|cell| support::truthy(Some(cell)));
            if snapshot { snapshot_value(lua_state, value, support::cell_from(seen, TAG_TABLE))? }
            else { value }
        } else { value };
        support::set_table_value(lua_state, &support::table_cell(original), &key, &result);
        filled.insert(key_text);
    }
    Ok(())
}

unsafe extern "sysv64" fn install_getoriginalenv_native(lua_state: usize) -> i32 {
    support::finish(install_environment(lua_state))
}

fn table_string(table: usize, name: &str) -> Option<Cell> {
    support::lookup_string_field(table, name).map(|(value, tag)| support::cell_from(value, tag))
}

fn install_environment(lua_state: usize) -> Result<usize, usize> {
    let Some(getgenv) = support::global_function(lua_state, "getgenv") else { return Ok(0); };
    let count = support::call_lua(lua_state, getgenv, &[])?;
    if count < 1 { return Ok(0); }
    let Some(genv) = support::result_cell(lua_state, 0).filter(|cell| support::cell_tag(cell) == TAG_TABLE)
        else { return Ok(0); };
    let Some(_genv_keep) = support::Keep::store(lua_state, &genv) else { return Ok(0); };
    let genv_table = support::cell_address(&genv);
    let getmetatable = support::global_function(lua_state, "getmetatable");
    let mut metatable = match getmetatable {
        Some(function) => {
            let count = support::call_lua(lua_state, function, &[genv])?;
            if count >= 1 { support::result_cell(lua_state, 0).filter(|cell| support::cell_tag(cell) == TAG_TABLE) }
            else { None }
        }
        None => None,
    };
    if metatable.is_none() {
        let Some(created) = support::create_table(lua_state, 0, 8) else { return Ok(0); };
        let Some(setmetatable) = support::global_function(lua_state, "setmetatable") else { return Ok(0); };
        let _ = support::call_lua(lua_state, setmetatable, &[genv, support::table_cell(created)])?;
        metatable = Some(support::table_cell(created));
    }
    let metatable = metatable.unwrap();
    let metatable_table = support::cell_address(&metatable);
    let Some(_mt_keep) = support::Keep::store(lua_state, &metatable) else { return Ok(0); };
    let previous_index = table_string(metatable_table, "__index");
    let mut lookup_meta = None;
    if let Some(previous) = previous_index.filter(|cell| {
        let tag = support::cell_tag(cell);
        tag == TAG_FUNCTION || tag == TAG_TABLE
    }) {
        if let Some(table) = support::create_table(lua_state, 0, 1) {
            support::set_field_value(lua_state, table, "__index", &previous);
            lookup_meta = Some(support::table_cell(table));
            pop_cells(lua_state, 1);
        }
    }
    let Some(lookup) = support::create_table(lua_state, 0, 1) else { return Ok(0); };
    let api = GETORIGINALENV_API.load(Ordering::Acquire);
    if api == 0 { return Ok(0); }
    support::set_field_value(lua_state, lookup, "getoriginalenv", &support::function_cell(api));
    if let Some(lookup_meta) = lookup_meta {
        let Some(setmetatable) = support::global_function(lua_state, "setmetatable") else { return Ok(0); };
        let _ = support::call_lua(lua_state, setmetatable, &[support::table_cell(lookup), lookup_meta])?;
    }
    support::set_field_value(lua_state, metatable_table, "__index", &support::table_cell(lookup));
    let previous_newindex = table_string(metatable_table, "__newindex");
    let guard_present = table_string(metatable_table, "__synx_getoriginalenv_guard")
        .is_some_and(|cell| support::truthy(Some(cell)));
    if !guard_present {
        support::set_field_value(lua_state, metatable_table, "__synx_getoriginalenv_guard",
            &support::boolean_cell(true));
        let thunk = GETORIGINALENV_GUARD_THUNK.load(Ordering::Acquire);
        if thunk == 0 { return Ok(0); }
        let previous = previous_newindex.unwrap_or_else(support::nil_cell);
        let Some(guard) = support::push_closure(lua_state, thunk, c"getoriginalenv guard",
            &[previous]) else { return Ok(0); };
        support::set_field_value(lua_state, metatable_table, "__newindex",
            &support::function_cell(guard));
        pop_cells(lua_state, 1);
    }
    let _ = genv_table;
    Ok(0)
}

unsafe extern "sysv64" fn getoriginalenv_guard_native(lua_state: usize) -> i32 {
    support::finish((|| -> Result<usize, usize> {
        let Some(closure) = current_closure(lua_state) else { return Ok(0); };
        let previous = upvalue(closure, 0).unwrap_or_else(support::nil_cell);
        let table = support::argument_cell(lua_state, 1).unwrap_or_else(support::nil_cell);
        let key = support::argument_cell(lua_state, 2).unwrap_or_else(support::nil_cell);
        let value = support::argument_cell(lua_state, 3).unwrap_or_else(support::nil_cell);
        if support::cell_tag(&key) == 5 && support::string_value(&key).as_deref() == Some("getoriginalenv") {
            return Err(raise(lua_state, "getoriginalenv cannot be replaced"));
        }
        if support::cell_tag(&previous) == TAG_FUNCTION {
            return support::call_lua(lua_state, support::cell_address(&previous),
                &[table, key, value]);
        }
        let Some(rawset) = support::global_function(lua_state, "rawset") else { return Ok(0); };
        let _ = support::call_lua(lua_state, rawset, &[table, key, value])?;
        Ok(0)
    })())
}

// ---------------------------------------------------------------------------
// Section D: sealed tokens, protect state and secure_call.
// ---------------------------------------------------------------------------

fn type_name(cell: &Cell) -> &'static str {
    match support::cell_tag(cell) {
        0 => "nil",
        1 => "boolean",
        3 => "number",
        5 => "string",
        6 => "table",
        7 => "function",
        8 => "userdata",
        9 => "thread",
        _ => "value",
    }
}

fn dependency_string(name: &str) -> Option<String> {
    dependency(name).and_then(|cell| support::string_value(&cell))
}

fn dependency_number(name: &str) -> Option<f64> {
    dependency(name).and_then(|cell| number_value(&cell))
}

fn format_seal(prefix: &str, iv: &str, tag: &str, ciphertext: &str) -> String {
    format!("{prefix}{iv}.{tag}.{ciphertext}")
}

fn parse_seal<'a>(token: &'a str, prefix: &str) -> Option<(&'a str, &'a str, &'a str)> {
    let rest = token.strip_prefix(prefix)?;
    let mut parts = rest.split('.');
    let iv = parts.next()?;
    let tag = parts.next()?;
    let ciphertext = parts.next()?;
    if parts.next().is_some() { return None; }
    let valid = |part: &str| !part.is_empty()
        && part.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '/' | '='));
    (valid(iv) && valid(tag) && valid(ciphertext)).then_some((iv, tag, ciphertext))
}

fn seal_concat(first: &str, separator: &str, second: &str) -> String {
    format!("{first}{separator}{second}")
}

unsafe extern "sysv64" fn create_secure_function_native(lua_state: usize) -> i32 {
    support::finish((|| -> Result<usize, usize> {
        let Some(source) = support::argument_cell(lua_state, 1) else {
            return Err(support::fail(lua_state,
                "bad argument #1 to 'create_secure_function' (string expected, got nil)") as usize);
        };
        let Some(source_text) = support::string_value(&source) else {
            return Err(support::fail(lua_state,
                &format!("bad argument #1 to 'create_secure_function' (string expected, got {})",
                    type_name(&source))) as usize);
        };
        let max_source = dependency_number("seal_max_source").unwrap_or(1024.0 * 1024.0);
        if source_text.len() as f64 > max_source {
            return Err(support::fail(lua_state,
                "create_secure_function source exceeds 1 MiB") as usize);
        }
        let key = dependency_string("seal_key").unwrap_or_default();
        let prefix = dependency_string("seal_prefix").unwrap_or_default();
        let Some(random) = dependency_function("seal_random") else { return Ok(0); };
        let Some(encrypt) = dependency_function("seal_encrypt") else { return Ok(0); };
        let Some(hmac) = dependency_function("seal_hmac") else { return Ok(0); };
        let count = support::call_lua(lua_state, random, &[support::number_cell(16.0)])?;
        let iv = (count >= 1).then(|| support::result_cell(lua_state, 0)).flatten()
            .unwrap_or_else(support::nil_cell);
        let key_cell = text_or_empty(lua_state, &key);
        let source_cell = text_or_empty(lua_state, &source_text);
        let iv_cell = iv;
        let count = support::call_lua(lua_state, encrypt,
            &[source_cell, key_cell, iv_cell, text_or_empty(lua_state, "CTR")])?;
        let ciphertext = if count >= 1 { support::result_cell(lua_state, 0) } else { None };
        let used_iv = if count >= 2 { support::result_cell(lua_state, 1) } else { None };
        let (Some(ciphertext), Some(used_iv)) = (ciphertext, used_iv) else {
            return Err(support::fail(lua_state,
                "create_secure_function encryption failed") as usize);
        };
        let (Some(ciphertext_text), Some(iv_text)) =
            (support::string_value(&ciphertext), support::string_value(&used_iv)) else {
            return Err(support::fail(lua_state,
                "create_secure_function encryption failed") as usize);
        };
        let signed = seal_concat(&iv_text, ".", &ciphertext_text);
        let count = support::call_lua(lua_state, hmac,
            &[text_or_empty(lua_state, &key), text_or_empty(lua_state, &signed),
                text_or_empty(lua_state, "sha256")])?;
        let tag = if count >= 1 { support::result_cell(lua_state, 0) } else { None };
        let Some(tag_text) = tag.and_then(|cell| support::string_value(&cell)) else {
            return Err(support::fail(lua_state,
                "create_secure_function encryption failed") as usize);
        };
        let token = format_seal(&prefix, &iv_text, &tag_text, &ciphertext_text);
        Ok(if support::push_text(lua_state, &token).is_some() { 1 } else { 0 })
    })())
}

fn text_or_empty(lua_state: usize, text: &str) -> Cell {
    support::push_text(lua_state, text).unwrap_or_else(support::nil_cell)
}

unsafe extern "sysv64" fn open_secure_function_native(lua_state: usize) -> i32 {
    support::finish(open_secure_function(lua_state))
}

fn open_secure_function(lua_state: usize) -> Result<usize, usize> {
    let sealed = support::argument_cell(lua_state, 1).unwrap_or_else(support::nil_cell);
    let operation = support::argument_cell(lua_state, 2)
        .and_then(|cell| support::string_value(&cell)).unwrap_or_default();
    if support::cell_tag(&sealed) != 5 {
        return Err(support::fail(lua_state,
            &format!("bad argument #1 to '{}' (string expected, got {})",
                operation, type_name(&sealed))) as usize);
    }
    let sealed_text = support::string_value(&sealed).unwrap_or_default();
    let max_token = dependency_number("seal_max_token").unwrap_or(2.0 * 1024.0 * 1024.0);
    if sealed_text.len() as f64 > max_token {
        return Err(support::fail(lua_state, &format!("{operation} code is too large")) as usize);
    }
    let prefix = dependency_string("seal_prefix").unwrap_or_default();
    if !sealed_text.starts_with(&prefix) {
        return Err(support::fail(lua_state,
            &format!("{operation} expects code created by syn.create_secure_function")) as usize);
    }
    let Some((iv, tag, ciphertext)) = parse_seal(&sealed_text, &prefix) else {
        return Err(support::fail(lua_state, &format!("{operation} code is malformed")) as usize);
    };
    let key = dependency_string("seal_key").unwrap_or_default();
    let Some(hmac) = dependency_function("seal_hmac") else { return Ok(0); };
    let signed = seal_concat(iv, ".", ciphertext);
    let count = support::call_lua(lua_state, hmac,
        &[text_or_empty(lua_state, &key), text_or_empty(lua_state, &signed),
            text_or_empty(lua_state, "sha256")])?;
    let expected = if count >= 1 { support::result_cell(lua_state, 0)
        .and_then(|cell| support::string_value(&cell)) } else { None };
    let equal = match expected {
        Some(expected) => seal_equal_bytes(expected.as_bytes(), tag.as_bytes()),
        None => false,
    };
    if !equal {
        return Err(support::fail(lua_state,
            &format!("{operation} code failed integrity verification")) as usize);
    }
    let Some(decrypt) = dependency_function("seal_decrypt") else { return Ok(0); };
    let Some(pcall) = support::global_function(lua_state, "pcall") else { return Ok(0); };
    let count = support::call_lua(lua_state, pcall,
        &[support::function_cell(decrypt), text_or_empty(lua_state, ciphertext),
            text_or_empty(lua_state, &key), text_or_empty(lua_state, iv),
            text_or_empty(lua_state, "CTR")])?;
    let ok = count >= 1 && support::result_boolean(lua_state, 0);
    let source = if count >= 2 { support::result_cell(lua_state, 1) } else { None };
    if !ok || source.as_ref().is_none_or(|cell| support::cell_tag(cell) != 5) {
        return Err(support::fail(lua_state,
            &format!("{operation} code could not be opened")) as usize);
    }
    let source_text = source.and_then(|cell| support::string_value(&cell)).unwrap_or_default();
    let max_source = dependency_number("seal_max_source").unwrap_or(1024.0 * 1024.0);
    if source_text.len() as f64 > max_source {
        return Err(support::fail(lua_state,
            &format!("{operation} source exceeds 1 MiB")) as usize);
    }
    Ok(if support::push_text(lua_state, &source_text).is_some() { 1 } else { 0 })
}

unsafe extern "sysv64" fn compile_secure_source_native(lua_state: usize) -> i32 {
    support::finish(compile_secure_source(lua_state))
}

fn compile_secure_source(lua_state: usize) -> Result<usize, usize> {
    let source = support::argument_cell(lua_state, 1).unwrap_or_else(support::nil_cell);
    let Some(loadstring) = dependency_function("secure_loadstring") else { return Ok(0); };
    let count = support::call_lua(lua_state, loadstring,
        &[source, text_or_empty(lua_state, "=syn.secure")])?;
    let compiled = if count >= 1 { support::result_cell(lua_state, 0) } else { None };
    let Some(compiled) = compiled.filter(|cell| support::cell_tag(cell) == TAG_FUNCTION) else {
        let reason = if count >= 2 { support::result_cell(lua_state, 1)
            .and_then(|cell| support::string_value(&cell)) } else { None };
        return Err(support::fail(lua_state,
            reason.as_deref().unwrap_or("secure function could not be compiled")) as usize);
    };
    if let Some(setstackhidden) = dependency_function("secure_setstackhidden") {
        if let Some(pcall) = support::global_function(lua_state, "pcall") {
            let _ = support::call_lua(lua_state, pcall,
                &[support::function_cell(setstackhidden), compiled, support::boolean_cell(true)]);
        }
    }
    Ok(if support::push_cell(lua_state, &compiled) { 1 } else { 0 })
}

fn run_secure(lua_state: usize) -> Result<usize, usize> {
    if open_secure_function(lua_state)? == 0 { return Ok(0); }
    // The opened source is at the frame base, so compile reads it as argument 1.
    if compile_secure_source(lua_state)? == 0 { return Ok(0); }
    let compiled = support::result_cell(lua_state, 0).unwrap_or_else(support::nil_cell);
    if support::cell_tag(&compiled) != TAG_FUNCTION { return Ok(0); }
    let _ = support::call_lua(lua_state, support::cell_address(&compiled), &[])?;
    Ok(support::push_nil(lua_state) as usize)
}

unsafe extern "sysv64" fn run_secure_function_native(lua_state: usize) -> i32 {
    support::finish(run_secure(lua_state))
}

unsafe extern "sysv64" fn secrun_native(lua_state: usize) -> i32 {
    support::finish((|| -> Result<usize, usize> {
        let value = support::argument_cell(lua_state, 1).unwrap_or_else(support::nil_cell);
        let prefix = dependency_string("seal_prefix").unwrap_or_default();
        if support::cell_tag(&value) == 5 {
            if let Some(text) = support::string_value(&value) {
                if text.starts_with(&prefix) {
                    return run_secure(lua_state);
                }
            }
        }
        if support::cell_tag(&value) != 5 {
            return Err(support::fail(lua_state,
                &format!("bad argument #1 to 'secrun' (string expected, got {})",
                    type_name(&value))) as usize);
        }
        let max_source = dependency_number("seal_max_source").unwrap_or(1024.0 * 1024.0);
        let length = support::string_value(&value).map(|text| text.len()).unwrap_or(0);
        if length as f64 > max_source {
            return Err(support::fail(lua_state, "secrun source exceeds 1 MiB") as usize);
        }
        if compile_secure_source(lua_state)? == 0 { return Ok(0); }
        let compiled = support::result_cell(lua_state, 0).unwrap_or_else(support::nil_cell);
        if support::cell_tag(&compiled) != TAG_FUNCTION { return Ok(0); }
        let _ = support::call_lua(lua_state, support::cell_address(&compiled), &[])?;
        Ok(support::push_nil(lua_state) as usize)
    })())
}

unsafe extern "sysv64" fn secure_call_native(lua_state: usize) -> i32 {
    support::finish(secure_call(lua_state))
}

fn secure_call(lua_state: usize) -> Result<usize, usize> {
    let function = support::argument_cell(lua_state, 1).unwrap_or_else(support::nil_cell);
    if support::cell_tag(&function) != TAG_FUNCTION {
        return Err(support::fail(lua_state,
            &format!("bad argument #1 to 'secure_call' (function expected, got {})",
                type_name(&function))) as usize);
    }
    let script_or_options = support::argument_cell(lua_state, 2).unwrap_or_else(support::nil_cell);
    let Some(packed) = pack_arguments(lua_state, 3) else { return Ok(0); };
    let Some(_packed_keep) = support::Keep::store(lua_state, &support::table_cell(packed))
        else { return Ok(0); };
    let _function_keep = support::Keep::store(lua_state, &function);
    let _options_keep = support::Keep::store(lua_state, &script_or_options);
    let is_instance = is_instance_value(lua_state, &script_or_options)?;
    let mut environment = support::nil_cell();
    let mut line_number = support::nil_cell();
    let script = if is_instance {
        script_or_options
    } else if support::cell_tag(&script_or_options) == TAG_TABLE {
        let options = support::cell_address(&script_or_options);
        environment = field(options, "Environment").unwrap_or_else(support::nil_cell);
        line_number = field(options, "LineNumber").unwrap_or_else(support::nil_cell);
        field(options, "Script").unwrap_or_else(support::nil_cell)
    } else {
        return Err(support::fail(lua_state,
            &format!("bad argument #2 to 'secure_call' (LocalScript, ModuleScript, or table expected, got {})",
                type_name(&script_or_options))) as usize);
    };
    if !is_instance_value(lua_state, &script)? {
        return Err(support::fail(lua_state,
            "bad argument #2 to 'secure_call' (Script must be an Instance)") as usize);
    }
    let class = support::index_object(lua_state, &script, "ClassName")?
        .and_then(|cell| support::string_value(&cell)).unwrap_or_default();
    if class != "LocalScript" && class != "ModuleScript" && class != "Script" {
        return Err(support::fail(lua_state,
            &format!("bad argument #2 to 'secure_call' (LocalScript or ModuleScript expected, got {class})")) as usize);
    }
    let mut environment_keep: Option<support::Keep> = None;
    if support::cell_tag(&environment) == TAG_NIL {
        environment = match support::global_function(lua_state, "__synx_script_environment_for_raw") {
            Some(provider) => match support::call_lua(lua_state, provider, &[script]) {
                Ok(count) if count >= 1 => support::result_cell(lua_state, 0).unwrap_or_else(support::nil_cell),
                _ => support::nil_cell(),
            },
            None => support::nil_cell(),
        };
        if support::cell_tag(&environment) == TAG_TABLE {
            environment_keep = support::Keep::store(lua_state, &environment);
        }
        if support::cell_tag(&environment) == TAG_NIL {
            if let Some(getfenv) = support::global_function(lua_state, "getfenv") {
                let Some(pcall) = support::global_function(lua_state, "pcall") else { return Ok(0); };
                let count = support::call_lua(lua_state, pcall,
                    &[support::function_cell(getfenv), function])?;
                if count >= 2 && support::result_boolean(lua_state, 0) {
                    if let Some(fallback) = support::result_cell(lua_state, 1).filter(|cell| support::cell_tag(cell) == TAG_TABLE) {
                        environment = fallback;
                        environment_keep = support::Keep::store(lua_state, &environment);
                    }
                }
            }
        }
    } else if support::cell_tag(&environment) != TAG_TABLE {
        return Err(support::fail(lua_state, "secure_call Environment must be a table") as usize);
    }
    let _ = environment_keep;
    if support::cell_tag(&environment) == TAG_NIL {
        return Err(support::fail(lua_state,
            "secure_call could not resolve the script environment") as usize);
    }
    if support::cell_tag(&line_number) == TAG_NIL {
        let limit = match support::global_function(lua_state, "__synx_script_line_limit_raw") {
            Some(provider) => match support::call_lua(lua_state, provider, &[script]) {
                Ok(count) if count >= 1 => support::result_cell(lua_state, 0).and_then(|cell| number_value(&cell)).unwrap_or(1000.0),
                _ => 1000.0,
            },
            None => 1000.0,
        };
        let random = support::global_table(lua_state, "math")
            .and_then(|table| support::table_field_function(table, "random"));
        line_number = match random {
            Some(random) => {
                let count = support::call_lua(lua_state, random,
                    &[support::number_cell(1.0), support::number_cell(limit.max(1.0))])?;
                if count >= 1 { support::result_cell(lua_state, 0).unwrap_or_else(support::nil_cell) } else { support::number_cell(1.0) }
            }
            None => support::number_cell(1.0),
        };
    } else {
        let value = number_value(&line_number).unwrap_or(f64::NAN);
        if value.is_nan() || value.fract() != 0.0 || value < 1.0 || value > 2147483647.0 {
            return Err(support::fail(lua_state,
                "secure_call LineNumber must be a positive integer") as usize);
        }
    }
    let Some(trampoline) = support::global_function(lua_state, "trampolinecall") else { return Ok(0); };
    let Some(options) = support::create_table(lua_state, 0, 5) else { return Ok(0); };
    for (name, value) in [("script", script), ("env", environment),
        ("identity", support::number_cell(2.0)), ("__line", line_number),
        ("__spoof_caller", support::boolean_cell(true))] {
        support::set_field_value(lua_state, options, name, &value);
    }
    let callstack = support::create_table(lua_state, 0, 0).unwrap_or(0);
    let mut arguments = vec![function, support::table_cell(callstack), support::table_cell(options)];
    arguments.extend(unpack_arguments(packed));
    let count = support::call_lua(lua_state, trampoline, &arguments)?;
    // Results: true, ... or false, reason. Re-raise the reason at level 0.
    let first = if count >= 1 { support::result_cell(lua_state, 0) } else { None };
    if !support::truthy(first) {
        let reason = if count >= 2 { support::result_cell(lua_state, 1) } else { None };
        let _ = support::push_cell(lua_state, &reason.unwrap_or_else(support::nil_cell));
        return Err(0);
    }
    let mut pushed = 0usize;
    for index in 1..count {
        let cell = support::result_cell(lua_state, index).unwrap_or_else(support::nil_cell);
        if !support::push_cell(lua_state, &cell) { break; }
        pushed += 1;
    }
    Ok(pushed)
}

fn table_length(table: usize) -> usize {
    let mut length = 0usize;
    while length < MAX_BUNDLE_ITEMS && support::lookup_number_field(table, length + 1).is_some() {
        length += 1;
    }
    length
}

fn protect_state(lua_state: usize) -> Result<Option<usize>, usize> {
    match protect_cell() {
        Some(state) => Ok(Some(state)),
        None => ensure_protect_hook(lua_state).map(Some),
    }
}

fn type_of(lua_state: usize, value: &Cell) -> Result<String, usize> {
    let Some(type_of) = support::global_function(lua_state, "typeof") else { return Ok(String::new()); };
    let count = support::call_lua(lua_state, type_of, &[*value])?;
    Ok(if count >= 1 { support::result_cell(lua_state, 0)
        .and_then(|cell| support::string_value(&cell)).unwrap_or_default() } else { String::new() })
}

fn protect_gui(lua_state: usize) -> Result<usize, usize> {
    let gui = support::argument_cell(lua_state, 1).unwrap_or_else(support::nil_cell);
    let kind = type_of(lua_state, &gui)?;
    if kind != "Instance" {
        return Err(support::fail(lua_state,
            &format!("bad argument #1 to 'protect_gui' (Instance expected, got {kind})")) as usize);
    }
    let Some(_gui_keep) = support::Keep::store(lua_state, &gui) else { return Ok(0); };
    let Some(state) = protect_state(lua_state)? else { return Ok(0); };
    if is_protected(lua_state, state, &gui)? {
        return Ok(support::push_nil(lua_state) as usize);
    }
    let Some(protected) = field(state, "protected").filter(|cell| support::cell_tag(cell) == TAG_TABLE)
        else { return Ok(0); };
    let protected = support::cell_address(&protected);
    if !support::set_table_value(lua_state, &support::table_cell(protected), &gui,
        &support::boolean_cell(true)) { return Ok(0); }
    let Some(roots) = field(state, "roots").filter(|cell| support::cell_tag(cell) == TAG_TABLE)
        else { return Ok(0); };
    let roots = support::cell_address(&roots);
    let length = table_length(roots);
    support::set_table_value(lua_state, &support::table_cell(roots),
        &support::number_cell((length + 1) as f64), &gui);
    Ok(support::push_nil(lua_state) as usize)
}

fn unprotect_gui(lua_state: usize) -> Result<usize, usize> {
    let gui = support::argument_cell(lua_state, 1).unwrap_or_else(support::nil_cell);
    let kind = type_of(lua_state, &gui)?;
    if kind != "Instance" {
        return Err(support::fail(lua_state,
            &format!("bad argument #1 to 'unprotect_gui' (Instance expected, got {kind})")) as usize);
    }
    let Some(_gui_keep) = support::Keep::store(lua_state, &gui) else { return Ok(0); };
    let Some(state) = protect_cell() else {
        return Err(support::fail(lua_state,
            "bad argument #1 to 'unprotect_gui' (GUI is not protected)") as usize);
    };
    if !is_protected(lua_state, state, &gui)? {
        return Err(support::fail(lua_state,
            "bad argument #1 to 'unprotect_gui' (GUI is not protected)") as usize);
    }
    let same_instance = support::global_function(lua_state, "__synx_same_instance_raw");
    let same = |lua_state: usize, left: &Cell, right: &Cell| -> Result<bool, usize> {
        match same_instance {
            Some(function) => {
                let count = support::call_lua(lua_state, function, &[*left, *right])?;
                Ok(count >= 1 && support::truthy(support::result_cell(lua_state, 0)))
            }
            None => Ok(support::cell_tag(left) == support::cell_tag(right)
                && support::cell_address(left) == support::cell_address(right)),
        }
    };
    let Some(protected) = field(state, "protected").filter(|cell| support::cell_tag(cell) == TAG_TABLE)
        else { return Ok(0); };
    let protected = support::cell_address(&protected);
    let mut matching = Vec::new();
    let mut key = support::nil_cell();
    for _ in 0..MAX_BUNDLE_ITEMS {
        let Some((entry_key, _)) = next_entry(lua_state, protected, &key)? else { break; };
        let Some(_key_keep) = support::Keep::store(lua_state, &entry_key) else { break; };
        key = _key_keep.get().unwrap_or(entry_key);
        if same(lua_state, &key, &gui)? {
            matching.push(key);
        }
    }
    for key in matching {
        support::set_table_value(lua_state, &support::table_cell(protected), &key,
            &support::nil_cell());
    }
    support::set_table_value(lua_state, &support::table_cell(protected), &gui,
        &support::nil_cell());
    let Some(roots) = field(state, "roots").filter(|cell| support::cell_tag(cell) == TAG_TABLE)
        else { return Ok(0); };
    let roots = support::cell_address(&roots);
    let mut index = table_length(roots);
    while index >= 1 {
        let root = support::lookup_number_field(roots, index)
            .map(|(value, tag)| support::cell_from(value, tag))
            .unwrap_or_else(support::nil_cell);
        if same(lua_state, &root, &gui)? {
            let length = table_length(roots);
            for shift in index..length {
                if let Some((value, tag)) = support::lookup_number_field(roots, shift + 1) {
                    support::set_table_value(lua_state, &support::table_cell(roots),
                        &support::number_cell(shift as f64), &support::cell_from(value, tag));
                }
            }
            support::set_table_value(lua_state, &support::table_cell(roots),
                &support::number_cell(length as f64), &support::nil_cell());
        }
        index -= 1;
    }
    Ok(support::push_nil(lua_state) as usize)
}

unsafe extern "sysv64" fn protect_gui_native(lua_state: usize) -> i32 {
    support::finish(protect_gui(lua_state))
}

unsafe extern "sysv64" fn unprotect_gui_native(lua_state: usize) -> i32 {
    support::finish(unprotect_gui(lua_state))
}

#[cfg(test)]
mod tests {
    use super::{boolean_value, format_seal, guarded_method, line_limit, merge_accepts,
        number_value, parse_seal, primitive, recursive_option, root_membership, same_cell,
        seal_equal_bytes, should_swap_running};
    use std::collections::HashSet;
    use crate::native::support;

    #[test]
    fn same_cell_compares_tag_and_identity() {
        let table = support::table_cell(0x1000);
        assert!(same_cell(&table, &support::table_cell(0x1000)));
        assert!(!same_cell(&table, &support::table_cell(0x2000)));
        assert!(!same_cell(&table, &support::function_cell(0x1000)));
        assert!(same_cell(&support::nil_cell(), &support::nil_cell()));
    }

    #[test]
    fn only_strings_numbers_and_booleans_are_copied_by_snapshot() {
        assert!(primitive(&support::number_cell(1.0)));
        assert!(primitive(&support::boolean_cell(false)));
        assert!(!primitive(&support::nil_cell()));
        assert!(!primitive(&support::table_cell(1)));
        assert!(!primitive(&support::function_cell(1)));
    }

    #[test]
    fn running_proxy_swaps_only_when_assignment_or_identity_fails() {
        assert!(!should_swap_running(true, true));
        assert!(should_swap_running(false, true));
        assert!(should_swap_running(true, false));
        assert!(should_swap_running(false, false));
    }

    #[test]
    fn protection_is_direct_or_root_membership() {
        assert!(root_membership(true, false));
        assert!(root_membership(false, true));
        assert!(root_membership(true, true));
        assert!(!root_membership(false, false));
    }

    #[test]
    fn namecall_filter_accepts_exactly_the_guarded_methods() {
        for method in ["GetChildren", "GetDescendants", "FindFirstChild",
            "FindFirstChildOfClass", "FindFirstChildWhichIsA"] {
            assert!(guarded_method(method), "{method}");
        }
        for method in ["GetParent", "Destroy", "GetChildrenX", ""] {
            assert!(!guarded_method(method), "{method}");
        }
    }

    #[test]
    fn recursive_flag_only_accepts_boolean_and_nil() {
        assert_eq!(recursive_option(&support::boolean_cell(true)), Some(true));
        assert_eq!(recursive_option(&support::boolean_cell(false)), Some(false));
        assert_eq!(recursive_option(&support::nil_cell()), Some(false));
        assert_eq!(recursive_option(&support::number_cell(1.0)), None);
        assert_eq!(recursive_option(&support::table_cell(1)), None);
    }

    #[test]
    fn merge_skips_private_and_already_filled_names() {
        let mut filled = HashSet::new();
        assert!(merge_accepts("print", &filled));
        assert!(!merge_accepts("__index", &filled));
        filled.insert("print".to_string());
        assert!(!merge_accepts("print", &filled));
        assert!(merge_accepts("warn", &filled));
    }

    #[test]
    fn boolean_cells_only_accept_boolean_true() {
        assert!(boolean_value(&support::boolean_cell(true)));
        assert!(!boolean_value(&support::boolean_cell(false)));
        assert!(!boolean_value(&support::number_cell(1.0)));
        assert!(!boolean_value(&support::nil_cell()));
    }

    #[test]
    fn line_limit_counts_newlines_and_defaults_to_1000() {
        assert_eq!(line_limit(Some("one")), 1.0);
        assert_eq!(line_limit(Some("one\ntwo\nthree")), 3.0);
        assert_eq!(line_limit(Some("")), 1.0);
        assert_eq!(line_limit(None), 1000.0);
    }

    #[test]
    fn seal_format_roundtrips_and_rejects_malformed_tokens() {
        let token = format_seal("SYNSEAL1:", "abc+/=", "def", "ghi=");
        assert_eq!(parse_seal(&token, "SYNSEAL1:"), Some(("abc+/=", "def", "ghi=")));
        assert_eq!(parse_seal("SYNSEAL1:a.b", "SYNSEAL1:"), None);
        assert_eq!(parse_seal("SYNSEAL1:a.b.c.d", "SYNSEAL1:"), None);
        assert_eq!(parse_seal("SYNSEAL1:a..c", "SYNSEAL1:"), None);
        assert_eq!(parse_seal("SYNSEAL1:a.b.c-d", "SYNSEAL1:"), None);
        assert_eq!(parse_seal("OTHER:a.b.c", "SYNSEAL1:"), None);
    }

    #[test]
    fn seal_equal_is_bytewise_and_length_sensitive() {
        assert!(seal_equal_bytes(b"", b""));
        assert!(seal_equal_bytes(b"token", b"token"));
        assert!(!seal_equal_bytes(b"token", b"tokeN"));
        assert!(!seal_equal_bytes(b"token", b"tokens"));
        assert!(!seal_equal_bytes(b"a", b"b"));
    }

    #[test]
    fn number_value_reads_only_numbers() {
        assert_eq!(number_value(&support::number_cell(-2.5)), Some(-2.5));
        assert_eq!(number_value(&support::nil_cell()), None);
        assert_eq!(number_value(&support::boolean_cell(true)), None);
    }
}

pub fn register() -> Result<(), String> {
    let snapshot = guest::exec::ready_snapshot()?;
    support::install(snapshot.image_base, snapshot.lua_state)?;
    let mut callbacks = support::Callbacks::new()
        .ok_or("proto hook helper thunk is unavailable")?;
    PROTECT_NAMECALL_THUNK.store(callbacks.thunk(protected_namecall_native)
        .ok_or("protect namecall thunk is unavailable")?, Ordering::Release);
    RUNNING_THUNK.store(callbacks.thunk(running_native)
        .ok_or("running thunk is unavailable")?, Ordering::Release);
    ORIGINAL_INDEX_THUNK.store(callbacks.thunk(original_index_native)
        .ok_or("original index thunk is unavailable")?, Ordering::Release);
    INSTANCE_METHOD_THUNK.store(callbacks.thunk(instance_method_native)
        .ok_or("instance method thunk is unavailable")?, Ordering::Release);
    ORIGINAL_NEWINDEX_THUNK.store(callbacks.thunk(original_newindex_native)
        .ok_or("original newindex thunk is unavailable")?, Ordering::Release);
    GETORIGINALENV_GUARD_THUNK.store(callbacks.thunk(getoriginalenv_guard_native)
        .ok_or("getoriginalenv guard thunk is unavailable")?, Ordering::Release);
    let getoriginalenv = callbacks.publish(snapshot.lua_state, "__synx_getoriginalenv_raw",
        getoriginalenv_native).ok_or("GetOriginalEnv could not be installed")?;
    GETORIGINALENV_API.store(getoriginalenv, Ordering::Release);
    for (name, callback) in [
        ("__synx_proto_hook_prepare_raw", prepare_native as unsafe extern "sysv64" fn(usize) -> i32),
        ("__synx_clone_original_value_raw", clone_original_value_native),
        ("__synx_typeof_impl_raw", typeof_impl_native),
        ("__synx_getthreadidentity_raw", getthreadidentity_native),
        ("__synx_checkcaller_raw", checkcaller_native),
        ("__synx_getcallingscript_raw", getcallingscript_native),
        ("__synx_gettenv_raw", gettenv_native),
        ("__synx_runonthread_raw", runonthread_native),
        ("__synx_trampolinecall_raw", trampolinecall_native),
        ("__synx_snapshot_table_raw", snapshot_table_native),
        ("__synx_seal_equal_raw", seal_equal_native),
        ("__synx_same_instance_raw", same_instance_native),
        ("__synx_script_environment_for_raw", script_environment_for_native),
        ("__synx_script_line_limit_raw", script_line_limit_native),
        ("__synx_raw_original_index_raw", raw_original_index_native),
        ("__synx_make_original_instance_proxy_raw", make_instance_proxy_native),
        ("__synx_make_original_table_proxy_raw", make_table_proxy_native),
        ("__synx_build_original_environment_raw", build_original_environment_native),
        ("__synx_install_getoriginalenv_raw", install_getoriginalenv_native),
        ("__synx_create_secure_function_raw", create_secure_function_native),
        ("__synx_open_secure_function_raw", open_secure_function_native),
        ("__synx_compile_secure_source_raw", compile_secure_source_native),
        ("__synx_run_secure_function_raw", run_secure_function_native),
        ("__synx_secrun_raw", secrun_native),
        ("__synx_secure_call_raw", secure_call_native),
        ("__synx_protect_gui_raw", protect_gui_native),
        ("__synx_unprotect_gui_raw", unprotect_gui_native),
        ("__synx_install_running_raw", install_running_native),
        ("__synx_install_thread_globals_raw", install_thread_globals_native),
        ("__synx_install_runonthread_raw", install_runonthread_native),
    ] {
        callbacks.publish(snapshot.lua_state, name, callback)
            .ok_or_else(|| format!("proto hook helper {name} could not be installed"))?;
    }
    Ok(())
}
