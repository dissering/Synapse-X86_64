//! Integer-id proxy core for `proto_hook.WRAPPER` Section A.
//!
//! Proxy, handle and root state live in guest tables (weak where the old Lua
//! tables were weak); identities are integer ids, never guest addresses.

use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

use guest::layout::{TAG_BOOLEAN, TAG_FUNCTION, TAG_NIL, TAG_NUMBER, TAG_TABLE, TVALUE_STRIDE};

use crate::native::support::{self, Cell};

const C_UPREFS: usize = 0x30;
const MAX_FIELD_INDEX: usize = 4096;

fn pop_cells(lua_state: usize, count: usize) {
    if let Some(top) = guest::memory::read_ptr(lua_state + guest::layout::LS_TOP) {
        let _ = guest::memory::write_ptr(lua_state + guest::layout::LS_TOP,
            top.saturating_sub(count * TVALUE_STRIDE));
    }
}
const MAX_ID: u64 = 1 << 53;
const SLOT_OP_HOOK: f64 = 1.0;
const SLOT_OP_STATE: f64 = 2.0;
const SLOT_OP_RESTORE: f64 = 3.0;

static STATE_TABLE: AtomicUsize = AtomicUsize::new(0);
static PARENTS: AtomicUsize = AtomicUsize::new(0);
static PROXIES: AtomicUsize = AtomicUsize::new(0);
static HANDLES: AtomicUsize = AtomicUsize::new(0);
static BY_ID: AtomicUsize = AtomicUsize::new(0);
static INSPECTIONS: AtomicUsize = AtomicUsize::new(0);
static GENERATION: AtomicU64 = AtomicU64::new(0);
static NEXT_ID: AtomicU64 = AtomicU64::new(1);
static PREVIOUS_GETPROTO: AtomicUsize = AtomicUsize::new(0);
static PREVIOUS_GETPROTOS: AtomicUsize = AtomicUsize::new(0);
static GUARD_THUNK: AtomicUsize = AtomicUsize::new(0);
static PROXY_CALL_THUNK: AtomicUsize = AtomicUsize::new(0);
static PROXY_INDEX_THUNK: AtomicUsize = AtomicUsize::new(0);
static PROXY_TOSTRING_THUNK: AtomicUsize = AtomicUsize::new(0);

fn id_in_range(id: u64) -> bool { (1..=MAX_ID).contains(&id) }

fn generation_changed(current: u64, stored: u64) -> bool { current != stored }

fn rollback_value(previous: Option<Cell>) -> Cell { previous.unwrap_or_else(support::nil_cell) }

fn core(slot: &AtomicUsize) -> Option<usize> {
    Some(slot.load(Ordering::Acquire)).filter(|&value| value != 0)
}

fn field(table: usize, name: &str) -> Option<Cell> {
    support::lookup_string_field(table, name).map(|(value, tag)| support::cell_from(value, tag))
}

fn set_field(lua_state: usize, table: usize, name: &str, value: &Cell) -> bool {
    support::set_field_value(lua_state, table, name, value)
}

fn weak_get(table: usize, key: &Cell) -> Option<Cell> {
    support::lookup_object_field(table, support::cell_address(key),
        support::cell_tag(key) & support::TAG_MASK)
        .map(|(value, tag)| support::cell_from(value, tag))
}

fn weak_set(lua_state: usize, table: usize, key: &Cell, value: &Cell) -> bool {
    support::set_table_value(lua_state, &support::table_cell(table), key, value)
}

fn table_number(cell: &Cell) -> Option<f64> {
    (support::cell_tag(cell) == TAG_NUMBER)
        .then(|| f64::from_bits(u64::from_le_bytes(cell[..8].try_into().unwrap())))
}

fn raise(lua_state: usize, message: &str) -> usize {
    let _ = support::push_text(lua_state, message);
    0
}

fn push_result(lua_state: usize, cell: &Cell) -> usize {
    if support::push_cell(lua_state, cell) { 1 } else { 0 }
}

fn current_closure(lua_state: usize) -> Option<usize> {
    let call_info = guest::memory::read_ptr(lua_state + guest::layout::LS_CALL_INFO)?;
    let slot = guest::memory::read_ptr(call_info + 0x10)
        .filter(|&p| guest::memory::plausible_ptr(p))?;
    let stack = guest::memory::read_ptr(lua_state + guest::layout::LS_STACK)?;
    let top = guest::memory::read_ptr(lua_state + guest::layout::LS_TOP)?;
    if slot < stack || slot >= top || (slot - stack) % TVALUE_STRIDE != 0 { return None; }
    if guest::memory::read_u32(slot + 12)? != TAG_FUNCTION { return None; }
    guest::memory::read_ptr(slot).filter(|&p| guest::memory::plausible_ptr(p))
}

fn upvalue(closure: usize, index: usize) -> Option<Cell> {
    support::read_cell(closure + C_UPREFS + index * TVALUE_STRIDE)
}

// ---------------------------------------------------------------------------
// Metatable closures
// ---------------------------------------------------------------------------

unsafe extern "sysv64" fn guard_native(lua_state: usize) -> i32 {
    let Some(closure) = current_closure(lua_state) else { return 0; };
    let Some(raw) = upvalue(closure, 0) else { return 0; };
    if support::cell_tag(&raw) == TAG_NIL { return 0; }
    let _ = support::push_text(lua_state, "attempt to call an inactive prototype");
    support::ERROR_SENTINEL
}

unsafe extern "sysv64" fn proxy_call_native(_lua_state: usize) -> i32 { 0 }

unsafe extern "sysv64" fn proxy_index_native(lua_state: usize) -> i32 {
    let Some(closure) = current_closure(lua_state) else { return 0; };
    let Some(handle) = upvalue(closure, 0).filter(|cell| support::cell_tag(cell) == TAG_TABLE)
        else { return 0; };
    let key = support::argument_cell(lua_state, 2).unwrap_or_else(support::nil_cell);
    if support::string_value(&key).as_deref() == Some("CodeHash") {
        if let Some(codehash) = field(support::cell_address(&handle), "codehash") {
            return push_result(lua_state, &codehash) as i32;
        }
    }
    support::push_nil(lua_state)
}

unsafe extern "sysv64" fn proxy_tostring_native(lua_state: usize) -> i32 {
    support::push_text(lua_state, "ProtoProxy").map_or(0, |_| 1)
}

// ---------------------------------------------------------------------------
// Lua service calls
// ---------------------------------------------------------------------------

fn pcall_function(lua_state: usize, function: Cell, arguments: &[Cell])
    -> Result<Option<Vec<Option<Cell>>>, usize> {
    let Some(pcall) = support::global_function(lua_state, "pcall") else { return Ok(None); };
    let mut call_arguments = Vec::with_capacity(arguments.len() + 1);
    call_arguments.push(function);
    call_arguments.extend_from_slice(arguments);
    let count = support::call_lua(lua_state, pcall, &call_arguments)?;
    Ok(Some((0..count).map(|index| support::result_cell(lua_state, index)).collect()))
}

fn debug_function(lua_state: usize, name: &str) -> Option<usize> {
    support::global_table(lua_state, "debug")
        .and_then(|table| support::table_field_function(table, name))
}

fn new_proxy(lua_state: usize) -> Result<Cell, usize> {
    if let Some(newproxy) = support::global_function(lua_state, "newproxy") {
        let count = support::call_lua(lua_state, newproxy, &[support::boolean_cell(true)])?;
        if count >= 1 {
            if let Some(proxy) = support::result_cell(lua_state, 0) {
                return Ok(proxy);
            }
        }
    }
    match support::create_table(lua_state, 0, 0) {
        Some(table) => Ok(support::table_cell(table)),
        None => Err(0),
    }
}

fn metatable_of(lua_state: usize, value: &Cell) -> Result<Option<Cell>, usize> {
    let Some(getmetatable) = support::global_function(lua_state, "getmetatable") else {
        return Ok(None);
    };
    let count = support::call_lua(lua_state, getmetatable, &[*value])?;
    Ok((count >= 1).then(|| support::result_cell(lua_state, 0))
        .flatten().filter(|cell| support::cell_tag(cell) == TAG_TABLE))
}

fn assign_closure(lua_state: usize, table: usize, name: &str, thunk: usize,
    upvalues: &[Cell]) -> Result<(), usize> {
    if thunk == 0 { return Err(0); }
    let Some(closure) = support::push_closure(lua_state, thunk,
        &std::ffi::CString::new(name).unwrap_or_default(), upvalues) else { return Err(0); };
    let ok = set_field(lua_state, table, name, &support::function_cell(closure));
    pop_cells(lua_state, 1);
    if ok { Ok(()) } else { Err(0) }
}

// ---------------------------------------------------------------------------
// protect
// ---------------------------------------------------------------------------

fn protect_value(lua_state: usize, parent: Cell, raw: Cell, index: f64)
    -> Result<Cell, usize> {
    if support::cell_tag(&parent) != TAG_FUNCTION || support::cell_tag(&raw) != TAG_FUNCTION {
        return Ok(raw);
    }
    let Some(inspections) = core(&INSPECTIONS) else { return Err(0); };
    if support::lookup_object_field(inspections, support::cell_address(&raw), TAG_FUNCTION).is_none() {
        return Err(raise(lua_state, "debug.getproto: could not protect inspection closure"));
    }
    let Some(guard_thunk) = Some(GUARD_THUNK.load(Ordering::Acquire)).filter(|&thunk| thunk != 0)
        else { return Err(0); };
    let Some(guard) = support::push_closure(lua_state, guard_thunk, c"proto guard", &[raw])
        else { return Err(0); };
    let Some(_guard_keep) = support::Keep::store(lua_state, &support::function_cell(guard))
        else { return Err(0); };
    let id = NEXT_ID.fetch_add(1, Ordering::AcqRel);
    if !id_in_range(id) {
        return Err(raise(lua_state, "debug.getproto: prototype identity space is exhausted"));
    }
    let Some(handle) = support::create_table(lua_state, 0, 8) else { return Err(0); };
    let Some(_handle_keep) = support::Keep::store(lua_state, &support::table_cell(handle))
        else { return Err(0); };
    for (name, value) in [
        ("id", support::number_cell(id as f64)),
        ("parent", parent),
        ("source", raw),
        ("guard", support::function_cell(guard)),
        ("index", support::number_cell(index)),
        ("hooked", support::boolean_cell(false)),
    ] {
        if !set_field(lua_state, handle, name, &value) { return Err(0); }
    }
    if let Some(name) = debug_function(lua_state, "info")
        .and_then(|info| support::call_lua(lua_state, info,
            &[raw, support::push_text(lua_state, "n").unwrap_or_else(support::nil_cell)]).ok())
        .filter(|&count| count >= 1)
        .and_then(|_| support::result_cell(lua_state, 0))
        .and_then(|cell| support::string_value(&cell)) {
        if !name.is_empty() {
            let _ = set_field(lua_state, handle, "name", &support::push_text(lua_state, &name)
                .unwrap_or_else(support::nil_cell));
            if let Some(setinfo) = debug_function(lua_state, "setinfo") {
                let Some(info_table) = support::create_table(lua_state, 0, 1) else { return Err(0); };
                let _ = set_field(lua_state, info_table, "name",
                    &support::push_text(lua_state, &name).unwrap_or_else(support::nil_cell));
                let _ = pcall_function(lua_state, support::function_cell(setinfo),
                    &[support::function_cell(guard), support::table_cell(info_table)]);
                pop_cells(lua_state, 1);
            }
        }
    }
    let codehash = match (support::global_function(lua_state, "__synx_debug_codehash_raw"),
        core(&STATE_TABLE)) {
        (Some(codehash), _) => match pcall_function(lua_state, support::function_cell(codehash),
            &[raw]) {
            Ok(Some(results)) => results.get(1).copied().flatten()
                .and_then(|cell| table_number(&cell)).unwrap_or(0.0),
            _ => 0.0,
        },
        _ => 0.0,
    };
    let _ = set_field(lua_state, handle, "codehash", &support::number_cell(codehash));

    let proxy = new_proxy(lua_state)?;
    let Some(_proxy_keep) = support::Keep::store(lua_state, &proxy) else { return Err(0); };
    let Some(metatable) = metatable_of(lua_state, &proxy)? else { return Err(0); };
    let metatable = support::cell_address(&metatable);
    assign_closure(lua_state, metatable, "__call",
        PROXY_CALL_THUNK.load(Ordering::Acquire), &[])?;
    assign_closure(lua_state, metatable, "__index",
        PROXY_INDEX_THUNK.load(Ordering::Acquire), &[support::table_cell(handle)])?;
    assign_closure(lua_state, metatable, "__tostring",
        PROXY_TOSTRING_THUNK.load(Ordering::Acquire), &[])?;
    let Some(parents) = core(&PARENTS) else { return Err(0); };
    let Some(proxies) = core(&PROXIES) else { return Err(0); };
    let Some(handles) = core(&HANDLES) else { return Err(0); };
    if !weak_set(lua_state, parents, &proxy, &support::table_cell(handle))
        || !weak_set(lua_state, proxies, &proxy, &support::table_cell(handle))
        || !weak_set(lua_state, handles, &support::function_cell(guard),
            &support::table_cell(handle)) {
        return Err(0);
    }
    Ok(proxy)
}

// ---------------------------------------------------------------------------
// getproto / getprotos wrappers
// ---------------------------------------------------------------------------

fn mark_inspection(lua_state: usize, value: &Cell) -> Result<(), usize> {
    let Some(inspections) = core(&INSPECTIONS) else { return Err(0); };
    if !weak_set(lua_state, inspections, value, &support::boolean_cell(true)) {
        return Err(0);
    }
    Ok(())
}

fn getproto_wrapper(lua_state: usize) -> Result<usize, usize> {
    let parent = support::argument_cell(lua_state, 1).unwrap_or_else(support::nil_cell);
    let index_cell = support::argument_cell(lua_state, 2);
    let index = index_cell.as_ref().and_then(table_number).unwrap_or(0.0);
    let active = support::argument_cell(lua_state, 3);
    let Some(_parent_keep) = support::Keep::store(lua_state, &parent) else { return Ok(0); };
    let previous = PREVIOUS_GETPROTO.load(Ordering::Acquire);
    if previous == 0 { return Ok(0); }
    let count = support::call_lua(lua_state, previous,
        &[parent, index_cell.unwrap_or_else(support::nil_cell),
            active.unwrap_or_else(support::nil_cell)])?;
    if support::truthy(active) {
        return Ok(if count >= 1 { 1 } else { 0 });
    }
    let value = if count >= 1 { support::result_cell(lua_state, 0) } else { None };
    let Some(value) = value else { return Ok(support::push_nil(lua_state) as usize); };
    if support::cell_tag(&value) == TAG_FUNCTION {
        mark_inspection(lua_state, &value)?;
    }
    let parent = _parent_keep.get().unwrap_or(parent);
    let proxy = protect_value(lua_state, parent, value, index)?;
    Ok(push_result(lua_state, &proxy))
}

fn getprotos_wrapper(lua_state: usize) -> Result<usize, usize> {
    let parent = support::argument_cell(lua_state, 1).unwrap_or_else(support::nil_cell);
    let Some(_parent_keep) = support::Keep::store(lua_state, &parent) else { return Ok(0); };
    let previous = PREVIOUS_GETPROTOS.load(Ordering::Acquire);
    if previous == 0 { return Ok(0); }
    let count = support::call_lua(lua_state, previous, &[parent])?;
    if count < 1 { return Ok(0); }
    let Some(values) = support::result_cell(lua_state, 0).filter(|cell| support::cell_tag(cell) == TAG_TABLE)
        else { return Ok(0); };
    let Some(_values_keep) = support::Keep::store(lua_state, &values) else { return Ok(0); };
    let values_address = support::cell_address(&values);
    let parent = _parent_keep.get().unwrap_or(parent);
    for index in 1..=MAX_FIELD_INDEX {
        let Some(value) = support::lookup_number_field(values_address, index)
            .map(|(value, tag)| support::cell_from(value, tag)) else { break; };
        if support::cell_tag(&value) == TAG_FUNCTION {
            mark_inspection(lua_state, &value)?;
        }
        let proxy = protect_value(lua_state, parent, value, index as f64)?;
        support::set_table_value(lua_state, &support::table_cell(values_address),
            &support::number_cell(index as f64), &proxy);
    }
    match _values_keep.get() {
        Some(values) => Ok(push_result(lua_state, &values)),
        None => Ok(0),
    }
}

// ---------------------------------------------------------------------------
// hookproto / isprotohooked / restoreproto
// ---------------------------------------------------------------------------

fn call_slot(lua_state: usize, parent: &Cell, index: f64, replacement: Option<&Cell>,
    operation: f64) -> Result<bool, usize> {
    let Some(slot) = support::global_function(lua_state, "__synx_proto_slot_raw") else {
        return Ok(false);
    };
    let arguments = [*parent, support::number_cell(index),
        replacement.copied().unwrap_or_else(support::nil_cell), support::number_cell(operation)];
    let count = support::call_lua(lua_state, slot, &arguments)?;
    Ok(count >= 1 && support::result_cell(lua_state, 0).is_some_and(|cell|
        support::cell_tag(&cell) == TAG_BOOLEAN && cell[0] != 0))
}

fn owner_of(proto: &Cell) -> Option<Cell> {
    let parents = core(&PARENTS)?;
    weak_get(parents, proto).filter(|cell| support::cell_tag(cell) == TAG_TABLE)
}

fn handle_id(handle: usize) -> Option<u64> {
    field(handle, "id").as_ref().and_then(table_number)
        .filter(|value| value.is_finite() && *value >= 1.0 && value.fract() == 0.0)
        .map(|value| value as u64)
}

fn hookproto_api(lua_state: usize) -> Result<usize, usize> {
    let proto = support::argument_cell(lua_state, 1).unwrap_or_else(support::nil_cell);
    let replacement = support::argument_cell(lua_state, 2).unwrap_or_else(support::nil_cell);
    let Some(handle) = owner_of(&proto) else {
        return Err(raise(lua_state, "hookproto expects a debug.getproto result"));
    };
    let handle_address = support::cell_address(&handle);
    let Some(id) = handle_id(handle_address) else {
        return Err(raise(lua_state, "hookproto expects a debug.getproto result"));
    };
    let Some(by_id) = core(&BY_ID) else { return Ok(0); };
    let key = support::number_cell(id as f64);
    let previous = support::lookup_object_field(by_id, support::cell_address(&key), TAG_NUMBER)
        .map(|(value, tag)| support::cell_from(value, tag));
    let Some(record) = support::create_table(lua_state, 0, 8) else { return Ok(0); };
    let Some(_record_keep) = support::Keep::store(lua_state, &support::table_cell(record))
        else { return Ok(0); };
    for (name, value) in [
        ("proto", proto),
        ("replacement", replacement),
        ("parent", field(handle_address, "parent").unwrap_or_else(support::nil_cell)),
        ("source", field(handle_address, "source").unwrap_or_else(support::nil_cell)),
        ("guard", field(handle_address, "guard").unwrap_or_else(support::nil_cell)),
        ("index", field(handle_address, "index").unwrap_or_else(support::nil_cell)),
    ] {
        if !set_field(lua_state, record, name, &value) { return Ok(0); }
    }
    support::set_table_value(lua_state, &support::table_cell(by_id), &key, &support::table_cell(record));
    let parent = field(handle_address, "parent").unwrap_or_else(support::nil_cell);
    let index = field(handle_address, "index").as_ref().and_then(table_number).unwrap_or(0.0);
    match call_slot(lua_state, &parent, index, Some(&replacement), SLOT_OP_HOOK) {
        Ok(true) => {
            let _ = set_field(lua_state, handle_address, "hooked", &support::boolean_cell(true));
            let _ = set_field(lua_state, handle_address, "replacement", &replacement);
            Ok(support::push_boolean(lua_state, true) as usize)
        }
        Ok(false) => {
            support::set_table_value(lua_state, &support::table_cell(by_id), &key,
                &rollback_value(previous));
            Err(raise(lua_state, "hookproto failed"))
        }
        Err(address) => {
            support::set_table_value(lua_state, &support::table_cell(by_id), &key,
                &rollback_value(previous));
            Err(address)
        }
    }
}

fn isprotohooked_api(lua_state: usize) -> Result<usize, usize> {
    let proto = support::argument_cell(lua_state, 1).unwrap_or_else(support::nil_cell);
    let Some(handle) = owner_of(&proto) else {
        return Ok(support::push_boolean(lua_state, false) as usize);
    };
    let handle_address = support::cell_address(&handle);
    let Some(id) = handle_id(handle_address) else {
        return Ok(support::push_boolean(lua_state, false) as usize);
    };
    let Some(by_id) = core(&BY_ID) else { return Ok(support::push_boolean(lua_state, false) as usize); };
    let record = support::lookup_object_field(by_id, (id as f64).to_bits() as usize, TAG_NUMBER);
    if record.is_none() {
        return Ok(support::push_boolean(lua_state, false) as usize);
    }
    if !field(handle_address, "hooked").is_some_and(|cell| support::truthy(Some(cell))) {
        return Ok(support::push_boolean(lua_state, false) as usize);
    }
    let parent = field(handle_address, "parent").unwrap_or_else(support::nil_cell);
    let index = field(handle_address, "index").as_ref().and_then(table_number).unwrap_or(0.0);
    match call_slot(lua_state, &parent, index, None, SLOT_OP_STATE) {
        Ok(value) => Ok(support::push_boolean(lua_state, value) as usize),
        Err(address) if address == usize::MAX => Err(address),
        Err(_) => Ok(support::push_boolean(lua_state, false) as usize),
    }
}

fn restoreproto_api(lua_state: usize) -> Result<usize, usize> {
    let proto = support::argument_cell(lua_state, 1).unwrap_or_else(support::nil_cell);
    let Some(handle) = owner_of(&proto) else {
        return Err(raise(lua_state, "restoreproto expects a debug.getproto result"));
    };
    let handle_address = support::cell_address(&handle);
    let Some(id) = handle_id(handle_address) else {
        return Err(raise(lua_state, "restoreproto expects a debug.getproto result"));
    };
    let Some(by_id) = core(&BY_ID) else { return Ok(0); };
    let key = support::number_cell(id as f64);
    if support::lookup_object_field(by_id, support::cell_address(&key), TAG_NUMBER).is_none() {
        return Err(raise(lua_state, "restoreproto expects a debug.getproto result"));
    }
    let parent = field(handle_address, "parent").unwrap_or_else(support::nil_cell);
    let index = field(handle_address, "index").as_ref().and_then(table_number).unwrap_or(0.0);
    match call_slot(lua_state, &parent, index, None, SLOT_OP_RESTORE) {
        Ok(true) => {
            support::set_table_value(lua_state, &support::table_cell(by_id), &key, &support::nil_cell());
            let _ = set_field(lua_state, handle_address, "hooked", &support::boolean_cell(false));
            let guard = field(handle_address, "guard").unwrap_or_else(support::nil_cell);
            if let Some(handles) = core(&HANDLES) {
                let _ = weak_set(lua_state, handles, &guard, &support::nil_cell());
            }
            Ok(support::push_boolean(lua_state, true) as usize)
        }
        Ok(false) => Err(raise(lua_state, "restoreproto could not restore the child")),
        Err(address) => Err(address),
    }
}

fn proxy_guard_native(lua_state: usize) -> usize {
    let proto = support::argument_cell(lua_state, 1).unwrap_or_else(support::nil_cell);
    match owner_of(&proto).and_then(|handle| field(support::cell_address(&handle), "guard")) {
        Some(guard) => push_result(lua_state, &guard),
        None => push_result(lua_state, &proto),
    }
}

// ---------------------------------------------------------------------------
// Registration
// ---------------------------------------------------------------------------

unsafe extern "sysv64" fn guard_thunk_native(lua_state: usize) -> i32 { guard_native(lua_state) }
unsafe extern "sysv64" fn proxy_call_thunk_native(lua_state: usize) -> i32 { proxy_call_native(lua_state) }
unsafe extern "sysv64" fn proxy_index_thunk_native(lua_state: usize) -> i32 { proxy_index_native(lua_state) }
unsafe extern "sysv64" fn proxy_tostring_thunk_native(lua_state: usize) -> i32 { proxy_tostring_native(lua_state) }
unsafe extern "sysv64" fn getproto_wrapper_native(lua_state: usize) -> i32 { support::finish(getproto_wrapper(lua_state)) }
unsafe extern "sysv64" fn getprotos_wrapper_native(lua_state: usize) -> i32 { support::finish(getprotos_wrapper(lua_state)) }
unsafe extern "sysv64" fn hookproto_native(lua_state: usize) -> i32 { support::finish(hookproto_api(lua_state)) }
unsafe extern "sysv64" fn isprotohooked_native(lua_state: usize) -> i32 { support::finish(isprotohooked_api(lua_state)) }
unsafe extern "sysv64" fn restoreproto_native(lua_state: usize) -> i32 { support::finish(restoreproto_api(lua_state)) }
unsafe extern "sysv64" fn proxy_guard_api_native(lua_state: usize) -> i32 { proxy_guard_native(lua_state) as i32 }

unsafe extern "sysv64" fn core_init_native(lua_state: usize) -> i32 {
    let previous_getproto = support::argument_cell(lua_state, 1).filter(|cell| support::cell_tag(cell) == TAG_FUNCTION)
        .map(|cell| support::cell_address(&cell)).unwrap_or(0);
    let previous_getprotos = support::argument_cell(lua_state, 2).filter(|cell| support::cell_tag(cell) == TAG_FUNCTION)
        .map(|cell| support::cell_address(&cell)).unwrap_or(0);
    PREVIOUS_GETPROTO.store(previous_getproto, Ordering::Release);
    PREVIOUS_GETPROTOS.store(previous_getprotos, Ordering::Release);
    // Publish the wrappers here so the wrapper chunk keeps no wiring rows.
    if let Some(debug) = support::global_table(lua_state, "debug") {
        for (name, provider) in [
            ("getproto", "__synx_debug_getproto_wrapper_raw"),
            ("getprotos", "__synx_debug_getprotos_wrapper_raw"),
        ] {
            if let Some(wrapper) = support::global_function(lua_state, provider) {
                let _ = support::set_field_value(lua_state, debug, name,
                    &support::function_cell(wrapper));
            }
        }
    }
    core(&STATE_TABLE).map_or(0, |state|
        if support::push_cell(lua_state, &support::table_cell(state)) { 1 } else { 0 })
}

pub fn register() -> Result<(), String> {
    let snapshot = guest::exec::ready_snapshot()?;
    support::install(snapshot.image_base, snapshot.lua_state)?;
    let lua_state = snapshot.lua_state;
    let generation = guest::exec::session_generation();
    if STATE_TABLE.load(Ordering::Acquire) == 0 || generation_changed(generation, GENERATION.load(Ordering::Acquire)) {
        let parents = support::create_weak_key_table(lua_state).ok_or("proto parent table is unavailable")?;
        let proxies = support::create_weak_key_table(lua_state).ok_or("proto proxy table is unavailable")?;
        let handles = support::create_weak_key_table(lua_state).ok_or("proto handle table is unavailable")?;
        let inspections = support::create_weak_key_table(lua_state).ok_or("proto inspection table is unavailable")?;
        let by_id = support::create_table(lua_state, 0, 8).ok_or("proto id table is unavailable")?;
        let state = support::create_table(lua_state, 0, 8).ok_or("proto state table is unavailable")?;
        for (name, value) in [
            ("generation", support::number_cell(generation as f64)),
            ("next_id", support::number_cell(1.0)),
        ] {
            let _ = support::set_field_value(lua_state, state, name, &value);
        }
        for (slot, cell) in [(&PARENTS, parents), (&PROXIES, proxies), (&HANDLES, handles),
            (&INSPECTIONS, inspections), (&BY_ID, by_id), (&STATE_TABLE, state)] {
            if !support::root(lua_state, &support::table_cell(cell)) {
                return Err("proto core table could not be rooted".into());
            }
            slot.store(cell, Ordering::Release);
        }
        using_global(lua_state, "__synapse_proto_hook_state_v1", state)?;
        using_global(lua_state, "__synapse_proto_proxies", proxies)?;
        NEXT_ID.store(1, Ordering::Release);
        GENERATION.store(generation, Ordering::Release);
    }
    let mut callbacks = support::Callbacks::new().ok_or("proto core thunk is unavailable")?;
    GUARD_THUNK.store(callbacks.thunk(guard_thunk_native).ok_or("proto guard thunk is unavailable")?, Ordering::Release);
    PROXY_CALL_THUNK.store(callbacks.thunk(proxy_call_thunk_native).ok_or("proto call thunk is unavailable")?, Ordering::Release);
    PROXY_INDEX_THUNK.store(callbacks.thunk(proxy_index_thunk_native).ok_or("proto index thunk is unavailable")?, Ordering::Release);
    PROXY_TOSTRING_THUNK.store(callbacks.thunk(proxy_tostring_thunk_native).ok_or("proto tostring thunk is unavailable")?, Ordering::Release);
    for (name, callback) in [
        ("__synx_proto_core_init_raw", core_init_native as unsafe extern "sysv64" fn(usize) -> i32),
        ("__synx_debug_getproto_wrapper_raw", getproto_wrapper_native),
        ("__synx_debug_getprotos_wrapper_raw", getprotos_wrapper_native),
        ("__synx_hookproto_api_raw", hookproto_native),
        ("__synx_isprotohooked_api_raw", isprotohooked_native),
        ("__synx_restoreproto_api_raw", restoreproto_native),
        ("__synx_proto_proxy_guard_raw", proxy_guard_api_native),
    ] {
        callbacks.publish(lua_state, name, callback)
            .ok_or_else(|| format!("proto core helper {name} could not be installed"))?;
    }
    Ok(())
}

fn using_global(lua_state: usize, name: &str, value: usize) -> Result<(), String> {
    if support::publish_value(lua_state, name, &support::table_cell(value)) { Ok(()) }
    else { Err(format!("proto core global {name} could not be published")) }
}

#[cfg(test)]
mod tests {
    use super::{generation_changed, id_in_range, rollback_value};
    use crate::native::support;

    #[test]
    fn ids_stay_below_the_exact_double_limit() {
        assert!(id_in_range(1));
        assert!(id_in_range((1u64 << 53) - 1));
        assert!(id_in_range(1u64 << 53));
        assert!(!id_in_range(0));
        assert!(!id_in_range((1u64 << 53) + 1));
    }

    #[test]
    fn generation_mismatch_clears_and_match_keeps() {
        assert!(generation_changed(7, 6));
        assert!(!generation_changed(7, 7));
    }

    #[test]
    fn rollback_keeps_the_previous_record_or_nil() {
        let previous = support::table_cell(0x1000);
        assert_eq!(rollback_value(Some(previous)), previous);
        assert_eq!(support::cell_tag(&rollback_value(None)), 0);
    }
}