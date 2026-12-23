//! Signal, MessageBox, DirectoryWatcher and hooksignal family.
//!
//! These objects used to be plain Lua closures in the environment prelude.
//! They are guest natives now: each factory builds the same tables and the
//! same per-object closure shape in the VM, and every method keeps the old
//! name, argument validation, error text and return shape. Per-object state
//! lives in closure upvalues or in the objects' own fields, never in Rust
//! globals, so two signals (or two message boxes) never share state.
//!
//! Two loops must yield while they run - the DirectoryWatcher poll loop and
//! the waiting branch of MessageBox:Show - and a C closure cannot yield
//! across its own Rust frame. Those loops come from chunk templates held in
//! this file and compiled once at install time; the Rust side still owns the
//! state machine each iteration drives.

use std::sync::atomic::{AtomicUsize, Ordering};

use guest::layout::{LS_TOP, TAG_BOOLEAN, TAG_FUNCTION, TAG_NIL, TAG_NUMBER, TAG_STRING, TAG_TABLE,
    TVALUE_STRIDE};
use guest::memory::{read_ptr, read_u32, read_u8, write_ptr};

use crate::native::support::{self, Cell};

/// Bound on table walks and forwarded argument lists; the VM stack is far
/// smaller, so anything past this is corrupt input rather than a real call.
const MAX_ENTRIES: usize = 1 << 20;
const MAX_ARGUMENTS: usize = 4096;

/// The yieldable loops. Both chunks return one function and are compiled once
/// during install; every object reuses the loaded closure.
const WATCH_LOOP_SOURCE: &str = r#"
return function(watcher, step)
    while not watcher._destroyed do
        task.wait(0.05)
        if watcher._destroyed then break end
        step(watcher)
    end
end
"#;

const MESSAGE_WAIT_SOURCE: &str = r#"
return function(object, poll)
    while not object._done do
        poll(object)
        if object._done then break end
        task.wait(0.05)
    end
    object._showing = false
end
"#;

static CONNECT_THUNK: AtomicUsize = AtomicUsize::new(0);
static DISCONNECT_THUNK: AtomicUsize = AtomicUsize::new(0);
static CONNECTION_FIRE_THUNK: AtomicUsize = AtomicUsize::new(0);
static WAIT_THUNK: AtomicUsize = AtomicUsize::new(0);
static WAIT_SPAWN_THUNK: AtomicUsize = AtomicUsize::new(0);
static EVENT_FIRE_THUNK: AtomicUsize = AtomicUsize::new(0);
static SNAPSHOT_THUNK: AtomicUsize = AtomicUsize::new(0);
static WATCH_STEP_THUNK: AtomicUsize = AtomicUsize::new(0);
static WATCH_DESTROY_THUNK: AtomicUsize = AtomicUsize::new(0);
static MESSAGE_POLL_THUNK: AtomicUsize = AtomicUsize::new(0);
static MESSAGE_TIMEOUT_THUNK: AtomicUsize = AtomicUsize::new(0);
static HOOK_PROXY_THUNK: AtomicUsize = AtomicUsize::new(0);
static ERROR_HANDLER: AtomicUsize = AtomicUsize::new(0);
static MESSAGE_BOX_METATABLE: AtomicUsize = AtomicUsize::new(0);
static HOOK_STATES: AtomicUsize = AtomicUsize::new(0);
static WAIT_LOOP: AtomicUsize = AtomicUsize::new(0);
static WATCH_LOOP: AtomicUsize = AtomicUsize::new(0);

fn stored(slot: &AtomicUsize) -> Option<usize> {
    Some(slot.load(Ordering::Acquire)).filter(|&value| value != 0)
}

fn thunk_of(slot: &AtomicUsize) -> Option<usize> {
    stored(slot)
}

fn arg(lua_state: usize, index: usize) -> Cell {
    support::argument_cell(lua_state, index).unwrap_or_else(support::nil_cell)
}

fn is_truthy(cell: &Cell) -> bool {
    let tag = support::cell_tag(cell);
    tag != TAG_NIL && !(tag == TAG_BOOLEAN && cell[0] == 0)
}

fn table_address(cell: &Cell) -> Option<usize> {
    (support::cell_tag(cell) == TAG_TABLE).then(|| support::cell_address(cell))
}

fn function_address(cell: &Cell) -> Option<usize> {
    (support::cell_tag(cell) == TAG_FUNCTION).then(|| support::cell_address(cell))
}

fn number_value(cell: &Cell) -> Option<f64> {
    (support::cell_tag(cell) == TAG_NUMBER)
        .then(|| f64::from_bits(u64::from_le_bytes(cell[..8].try_into().unwrap())))
}

fn text_cell(lua_state: usize, text: &str) -> Cell {
    support::push_text(lua_state, text).unwrap_or_else(support::nil_cell)
}

fn field(table: usize, name: &str) -> Option<Cell> {
    support::lookup_string_field(table, name).map(|(value, tag)| support::cell_from(value, tag))
}

fn field_truthy(table: usize, name: &str) -> bool {
    field(table, name).as_ref().is_some_and(is_truthy)
}

fn set_field(lua_state: usize, table: usize, name: &str, value: &Cell) -> bool {
    support::set_field_value(lua_state, table, name, value)
}

fn array_count(table: usize) -> usize {
    read_u32(table + support::TABLE_ARRAY_COUNT_OFFSET).unwrap_or(0) as usize
}

fn pop_cells(lua_state: usize, count: usize) {
    if let Some(top) = read_ptr(lua_state + LS_TOP) {
        let _ = write_ptr(lua_state + LS_TOP,
            top.saturating_sub(count * TVALUE_STRIDE));
    }
}

fn raise(lua_state: usize, message: &str) -> usize {
    let _ = support::push_text(lua_state, message);
    0
}

/// Walks the array part first, then the hash nodes, exactly like `next`.
fn walk_table(table: usize, mut visit: impl FnMut(&Cell, &Cell)) {
    if !support::is_table_object(table) { return; }
    let count = array_count(table).min(MAX_ENTRIES);
    if let Some(array) = read_ptr(table + support::TABLE_ARRAY_POINTER_OFFSET) {
        for index in 0..count {
            let Some(value) = support::read_cell(array + index * TVALUE_STRIDE) else { break };
            if support::cell_tag(&value) == TAG_NIL { continue; }
            visit(&support::number_cell((index + 1) as f64), &value);
        }
    }
    let Some(lsizenode) = read_u8(table + support::TABLE_LSIZENODE_OFFSET) else { return };
    if lsizenode > 20 { return; }
    let Some(nodes) = read_ptr(table + support::TABLE_NODE_OFFSET) else { return };
    for index in 0..(1usize << lsizenode) {
        let node = nodes + index * support::TABLE_NODE_STRIDE;
        let Some(key_tag) = read_u32(node + support::NODE_KEY_TAG_OFFSET) else { continue };
        if key_tag & support::TAG_MASK == TAG_NIL { continue; }
        let key = support::cell_from(read_ptr(node + support::NODE_KEY_PTR_OFFSET).unwrap_or(0),
            key_tag & support::TAG_MASK);
        let Some(value) = support::read_cell(node) else { continue };
        if support::cell_tag(&value) == TAG_NIL { continue; }
        visit(&key, &value);
    }
}

fn cells_equal(left: &Cell, right: &Cell) -> bool {
    let (left_tag, right_tag) = (support::cell_tag(left), support::cell_tag(right));
    if left_tag != right_tag { return false; }
    match left_tag {
        TAG_NIL => true,
        TAG_BOOLEAN => left[0] == right[0],
        TAG_NUMBER => match (number_value(left), number_value(right)) {
            (Some(left), Some(right)) => left == right,
            _ => false,
        },
        _ => support::cell_address(left) == support::cell_address(right),
    }
}

fn snapshot_changed(previous: Option<&Cell>, next: &Cell) -> bool {
    !previous.is_some_and(|previous| cells_equal(previous, next))
}

fn timeout_reached(elapsed: f64, duration: Option<f64>) -> bool {
    duration.is_some_and(|duration| elapsed >= duration)
}

fn yield_requested(value: Option<&Cell>) -> bool {
    !value.is_some_and(|cell| support::cell_tag(cell) == TAG_BOOLEAN && cell[0] == 0)
}

fn duration_value(value: Option<&Cell>) -> Option<f64> {
    value.and_then(number_value)
}

fn hook_allows(allow: Option<&Cell>) -> bool {
    !allow.is_some_and(|cell| support::cell_tag(cell) == TAG_BOOLEAN && cell[0] == 0)
}

/// One-based position becomes the zero-based distance from the last entry,
/// matching the old callback's `Index = count - index`.
fn hook_entry_index(count: usize, position: usize) -> usize {
    count.saturating_sub(position)
}

fn signal_key_text(layout: Option<String>, fallback: String) -> String {
    layout.unwrap_or(fallback)
}

fn collect_arguments(lua_state: usize) -> Result<Vec<Cell>, usize> {
    let count = support::argument_count(lua_state).ok_or(0usize)?;
    if count > MAX_ARGUMENTS { return Err(0); }
    let mut arguments = Vec::with_capacity(count);
    for index in 1..=count {
        arguments.push(arg(lua_state, index));
    }
    Ok(arguments)
}

fn task_spawn(lua_state: usize) -> Option<usize> {
    let task = support::global_table(lua_state, "task")?;
    support::table_field_function(task, "spawn")
}

fn task_delay(lua_state: usize) -> Option<usize> {
    let task = support::global_table(lua_state, "task")?;
    support::table_field_function(task, "delay")
}

fn coroutine_function(lua_state: usize, name: &str) -> Option<usize> {
    let coroutine = support::global_table(lua_state, "coroutine")?;
    support::table_field_function(coroutine, name)
}

fn os_clock(lua_state: usize) -> Option<usize> {
    let os = support::global_table(lua_state, "os")?;
    support::table_field_function(os, "clock")
}

fn read_clock(lua_state: usize) -> Result<f64, usize> {
    let Some(clock) = os_clock(lua_state) else { return Ok(0.0) };
    let count = support::call_lua(lua_state, clock, &[])?;
    Ok(if count >= 1 {
        support::result_cell(lua_state, 0).as_ref().and_then(number_value).unwrap_or(0.0)
    } else { 0.0 })
}

fn load_template(snapshot: guest::exec::Snapshot, source: &str,
    chunk: &str) -> Result<usize, String> {
    let bytecode = crate::scripts::luau::compile(source)?;
    let lua_state = snapshot.lua_state;
    let top = read_ptr(lua_state + LS_TOP).ok_or("signal family stack is unavailable")?;
    guest::exec::load_into_state(&snapshot, lua_state, &bytecode, chunk)
        .map_err(|error| format!("{chunk} template could not be loaded: {error}"))?;
    let closure = read_ptr(top).filter(|&pointer| guest::memory::plausible_ptr(pointer));
    let Some(closure) = closure else {
        let _ = write_ptr(lua_state + LS_TOP, top);
        return Err(format!("{chunk} template closure is unreadable"));
    };
    // Root while the closure is still on the stack: the store may grow the
    // keepalive table and a collection in between would free it.
    let rooted = support::root(lua_state, &support::function_cell(closure));
    let _ = write_ptr(lua_state + LS_TOP, top);
    if !rooted { return Err(format!("{chunk} template could not be rooted")); }
    Ok(closure)
}

// ---------------------------------------------------------------------------
// Signal
// ---------------------------------------------------------------------------

fn build_connect(lua_state: usize, listeners: usize, once: bool) -> Option<usize> {
    support::push_closure(lua_state, thunk_of(&CONNECT_THUNK)?, c"Signal.Connect",
        &[support::table_cell(listeners), support::boolean_cell(once)])
}

fn signal_new(lua_state: usize) -> Result<usize, usize> {
    let top = read_ptr(lua_state + LS_TOP).ok_or(0usize)?;
    let listeners = support::create_table(lua_state, 0, 0).ok_or(0usize)?;
    let event = support::create_table(lua_state, 0, 4).ok_or(0usize)?;
    let connect = build_connect(lua_state, listeners, false).ok_or(0usize)?;
    let once = build_connect(lua_state, listeners, true).ok_or(0usize)?;
    let wait = support::push_closure(lua_state, thunk_of(&WAIT_THUNK).ok_or(0usize)?, c"Signal.Wait", &[])
        .ok_or(0usize)?;
    let fire = support::push_closure(lua_state, thunk_of(&EVENT_FIRE_THUNK).ok_or(0usize)?, c"Signal.Fire",
        &[support::table_cell(listeners)]).ok_or(0usize)?;
    set_field(lua_state, event, "Connect", &support::function_cell(connect));
    set_field(lua_state, event, "Once", &support::function_cell(once));
    set_field(lua_state, event, "Wait", &support::function_cell(wait));
    set_field(lua_state, event, "Fire", &support::function_cell(fire));
    let _ = write_ptr(lua_state + LS_TOP, top);
    Ok(if support::push_cell(lua_state, &support::table_cell(event)) { 1 } else { 0 })
}

fn signal_connect(lua_state: usize) -> Result<usize, usize> {
    let closure = support::current_closure(lua_state).ok_or(0usize)?;
    let listeners = support::upvalue(closure, 1)
        .as_ref().and_then(table_address).ok_or(0usize)?;
    let once = support::upvalue(closure, 2).as_ref().is_some_and(is_truthy);
    let callback = arg(lua_state, 1);
    if support::cell_tag(&callback) != TAG_FUNCTION {
        return Err(raise(lua_state, "Connect expects a function"));
    }
    let top = read_ptr(lua_state + LS_TOP).ok_or(0usize)?;
    let record = support::create_table(lua_state, 0, 3).ok_or(0usize)?;
    let connection = support::create_table(lua_state, 0, 3).ok_or(0usize)?;
    set_field(lua_state, record, "callback", &callback);
    set_field(lua_state, record, "once", &support::boolean_cell(once));
    set_field(lua_state, connection, "Connected", &support::boolean_cell(true));
    let disconnect = support::push_closure(lua_state, thunk_of(&DISCONNECT_THUNK).ok_or(0usize)?,
        c"Signal.Disconnect", &[support::table_cell(record), support::table_cell(listeners)])
        .ok_or(0usize)?;
    let connection_fire = support::push_closure(lua_state, thunk_of(&CONNECTION_FIRE_THUNK).ok_or(0usize)?,
        c"Signal.ConnectionFire", &[callback]).ok_or(0usize)?;
    set_field(lua_state, connection, "Disconnect", &support::function_cell(disconnect));
    set_field(lua_state, connection, "Fire", &support::function_cell(connection_fire));
    set_field(lua_state, record, "connection", &support::table_cell(connection));
    support::set_table_value(lua_state, &support::table_cell(listeners),
        &support::table_cell(record), &support::boolean_cell(true));
    let _ = write_ptr(lua_state + LS_TOP, top);
    Ok(if support::push_cell(lua_state, &support::table_cell(connection)) { 1 } else { 0 })
}

fn signal_disconnect(lua_state: usize) -> Result<usize, usize> {
    let closure = support::current_closure(lua_state).ok_or(0usize)?;
    let record = support::upvalue(closure, 1).ok_or(0usize)?;
    let listeners = support::upvalue(closure, 2).as_ref().and_then(table_address).ok_or(0usize)?;
    let connection = arg(lua_state, 1);
    if let Some(target) = table_address(&connection) {
        set_field(lua_state, target, "Connected", &support::boolean_cell(false));
    }
    support::set_table_value(lua_state, &support::table_cell(listeners), &record,
        &support::nil_cell());
    Ok(0)
}

fn signal_connection_fire(lua_state: usize) -> Result<usize, usize> {
    let closure = support::current_closure(lua_state).ok_or(0usize)?;
    let callback = support::upvalue(closure, 1).ok_or(0usize)?;
    let callback = function_address(&callback).ok_or(0usize)?;
    let arguments = collect_arguments(lua_state)?;
    support::call_lua(lua_state, callback, &arguments)
}

fn signal_wait(lua_state: usize) -> Result<usize, usize> {
    let self_cell = arg(lua_state, 1);
    let self_keep = support::Keep::store(lua_state, &self_cell).ok_or(0usize)?;
    let isyieldable = coroutine_function(lua_state, "isyieldable").ok_or(0usize)?;
    let count = support::call_lua(lua_state, isyieldable, &[])?;
    if !(count >= 1 && support::result_boolean(lua_state, 0)) {
        return Err(raise(lua_state, "Wait requires a yieldable thread"));
    }
    let running = coroutine_function(lua_state, "running").ok_or(0usize)?;
    let count = support::call_lua(lua_state, running, &[])?;
    let waiting = if count >= 1 {
        support::result_cell(lua_state, 0).unwrap_or_else(support::nil_cell)
    } else { support::nil_cell() };
    let waiter = support::push_closure(lua_state, thunk_of(&WAIT_SPAWN_THUNK).ok_or(0usize)?,
        c"Signal.WaitResume", &[waiting]).ok_or(0usize)?;
    let event = self_keep.get().ok_or(0usize)?;
    let _ = support::call_object(lua_state, &event, "Once", &[support::function_cell(waiter)])?;
    let yield_function = coroutine_function(lua_state, "yield").ok_or(0usize)?;
    support::call_lua(lua_state, yield_function, &[])
}

fn signal_wait_spawn(lua_state: usize) -> Result<usize, usize> {
    let closure = support::current_closure(lua_state).ok_or(0usize)?;
    let waiting = support::upvalue(closure, 1).ok_or(0usize)?;
    let arguments = collect_arguments(lua_state)?;
    let spawn = task_spawn(lua_state).ok_or(0usize)?;
    let mut forwarded = Vec::with_capacity(arguments.len() + 1);
    forwarded.push(waiting);
    forwarded.extend_from_slice(&arguments);
    let _ = support::call_lua(lua_state, spawn, &forwarded)?;
    Ok(0)
}

fn signal_fire(lua_state: usize) -> Result<usize, usize> {
    let closure = support::current_closure(lua_state).ok_or(0usize)?;
    let listeners = support::upvalue(closure, 1).as_ref().and_then(table_address).ok_or(0usize)?;
    let arguments = collect_arguments(lua_state)?;
    let spawn = task_spawn(lua_state).ok_or(0usize)?;
    let mut records = Vec::new();
    walk_table(listeners, |key, value| {
        if support::cell_tag(key) == TAG_TABLE && is_truthy(value)
            && records.len() < MAX_ENTRIES {
            records.push(*key);
        }
    });
    for record in records {
        let record_table = support::cell_address(&record);
        let Some(connection) = field(record_table, "connection").filter(|cell|
            support::cell_tag(cell) == TAG_TABLE) else { continue };
        let connection_table = support::cell_address(&connection);
        if !field_truthy(connection_table, "Connected") { continue; }
        if field_truthy(record_table, "once") {
            let _ = support::call_object(lua_state, &connection, "Disconnect", &[])?;
        }
        let Some(callback) = field(record_table, "callback").filter(|cell|
            support::cell_tag(cell) == TAG_FUNCTION) else { continue };
        let mut forwarded = Vec::with_capacity(arguments.len() + 1);
        forwarded.push(callback);
        forwarded.extend_from_slice(&arguments);
        let _ = support::call_lua(lua_state, spawn, &forwarded)?;
    }
    Ok(0)
}

unsafe extern "sysv64" fn signal_new_native(lua_state: usize) -> i32 {
    support::finish(signal_new(lua_state))
}

unsafe extern "sysv64" fn signal_connect_native(lua_state: usize) -> i32 {
    support::finish(signal_connect(lua_state))
}

unsafe extern "sysv64" fn signal_disconnect_native(lua_state: usize) -> i32 {
    support::finish(signal_disconnect(lua_state))
}

unsafe extern "sysv64" fn signal_connection_fire_native(lua_state: usize) -> i32 {
    support::finish(signal_connection_fire(lua_state))
}

unsafe extern "sysv64" fn signal_wait_native(lua_state: usize) -> i32 {
    support::finish(signal_wait(lua_state))
}

unsafe extern "sysv64" fn signal_wait_spawn_native(lua_state: usize) -> i32 {
    support::finish(signal_wait_spawn(lua_state))
}

unsafe extern "sysv64" fn signal_fire_native(lua_state: usize) -> i32 {
    support::finish(signal_fire(lua_state))
}

// ---------------------------------------------------------------------------
// DirectoryWatcher
// ---------------------------------------------------------------------------

fn directory_snapshot(lua_state: usize) -> Result<usize, usize> {
    let closure = support::current_closure(lua_state).ok_or(0usize)?;
    let path = support::upvalue(closure, 1).ok_or(0usize)?;
    let state = support::create_table(lua_state, 0, 0).ok_or(0usize)?;
    let state_keep = support::Keep::store(lua_state, &support::table_cell(state)).ok_or(0usize)?;
    let listfiles = support::global_function(lua_state, "listfiles").ok_or(0usize)?;
    let path_cell = text_cell(lua_state, &support::string_value(&path).unwrap_or_default());
    let Ok(count) = support::call_lua(lua_state, listfiles,
        &[path_cell, support::boolean_cell(true)]) else {
        return finish_kept(lua_state, &state_keep);
    };
    let entries = if count >= 1 { support::result_cell(lua_state, 0) } else { None };
    let Some(entries) = entries.filter(|cell| support::cell_tag(cell) == TAG_TABLE) else {
        return finish_kept(lua_state, &state_keep);
    };
    let entries_table = support::cell_address(&entries);
    let _entries_keep = support::Keep::store(lua_state, &entries).ok_or(0usize)?;
    let isfile = support::global_function(lua_state, "isfile");
    let readfile = support::global_function(lua_state, "readfile");
    let mut index = 1;
    while index <= array_count(entries_table).min(MAX_ENTRIES) {
        let Some((value, tag)) = support::lookup_number_field(entries_table, index) else { break };
        index += 1;
        let entry = support::cell_from(value, tag);
        let Some(isfile) = isfile else { continue };
        let Ok(count) = support::call_lua(lua_state, isfile, &[entry]) else { continue };
        if !(count >= 1 && support::result_boolean(lua_state, 0)) { continue }
        let Some(readfile) = readfile else { continue };
        let Ok(count) = support::call_lua(lua_state, readfile, &[entry]) else { continue };
        if count < 1 { continue }
        let Some(content) = support::result_cell(lua_state, 0) else { continue };
        let current = state_keep.get().ok_or(0usize)?;
        support::set_table_value(lua_state, &current, &entry, &content);
    }
    finish_kept(lua_state, &state_keep)
}

fn finish_kept(lua_state: usize, kept: &support::Keep) -> Result<usize, usize> {
    let Some(cell) = kept.get() else { return Ok(0) };
    Ok(if support::push_cell(lua_state, &cell) { 1 } else { 0 })
}

/// Drops an error the old `pcall` swallowed, but never a yield sentinel: a
/// yielding call has to keep unwinding so the continuation can resume it.
fn pcall_ignore(result: Result<usize, usize>) -> Result<(), usize> {
    match result {
        Err(address) if address == usize::MAX => Err(address),
        _ => Ok(()),
    }
}

fn directory_step(lua_state: usize) -> Result<usize, usize> {
    let closure = support::current_closure(lua_state).ok_or(0usize)?;
    let watcher = support::upvalue(closure, 1).ok_or(0usize)?;
    let watcher_table = table_address(&watcher).ok_or(0usize)?;
    let snapshot = support::upvalue(closure, 2).ok_or(0usize)?;
    let snapshot = function_address(&snapshot).ok_or(0usize)?;
    let count = support::call_lua(lua_state, snapshot, &[])?;
    let next = if count >= 1 { support::result_cell(lua_state, 0) } else { None };
    let Some(next) = next.filter(|cell| support::cell_tag(cell) == TAG_TABLE) else { return Ok(0) };
    let next_keep = support::Keep::store(lua_state, &next).ok_or(0usize)?;
    let next_table = support::cell_address(&next);
    let previous = field(watcher_table, "_snapshot").and_then(|cell| table_address(&cell));
    let mut changed: Vec<Cell> = Vec::new();
    walk_table(next_table, |key, value| {
        if support::cell_tag(key) != TAG_STRING { return; }
        let old = previous.and_then(|table| {
            support::lookup_string_field(table, &support::string_value(key).unwrap_or_default())
                .map(|(value, tag)| support::cell_from(value, tag))
        });
        if snapshot_changed(old.as_ref(), value) && changed.len() < MAX_ENTRIES {
            changed.push(*key);
        }
    });
    for key in changed {
        let Some(on_changed) = field(watcher_table, "OnChanged").filter(|cell|
            support::cell_tag(cell) == TAG_TABLE) else { break };
        pcall_ignore(support::call_object(lua_state, &on_changed, "Fire", &[key]))?;
    }
    let next = next_keep.get().ok_or(0usize)?;
    set_field(lua_state, watcher_table, "_snapshot", &next);
    Ok(0)
}

fn directory_destroy(lua_state: usize) -> Result<usize, usize> {
    let watcher = arg(lua_state, 1);
    if let Some(table) = table_address(&watcher) {
        set_field(lua_state, table, "_destroyed", &support::boolean_cell(true));
    }
    Ok(0)
}

fn directory_watcher_new(lua_state: usize) -> Result<usize, usize> {
    let path = arg(lua_state, 1);
    if support::cell_tag(&path) != TAG_STRING {
        return Err(raise(lua_state, "DirectoryWatcher.new expects a path"));
    }
    let top = read_ptr(lua_state + LS_TOP).ok_or(0usize)?;
    let watcher = support::create_table(lua_state, 0, 4).ok_or(0usize)?;
    let watcher_keep = support::Keep::store(lua_state, &support::table_cell(watcher)).ok_or(0usize)?;
    let signal = support::global_table(lua_state, "Signal").ok_or(0usize)?;
    let new_signal = support::table_field_function(signal, "new").ok_or(0usize)?;
    let count = support::call_lua(lua_state, new_signal, &[])?;
    let on_changed = if count >= 1 {
        support::result_cell(lua_state, 0).unwrap_or_else(support::nil_cell)
    } else { support::nil_cell() };
    let watcher = watcher_keep.get().ok_or(0usize)?;
    set_field(lua_state, support::cell_address(&watcher), "OnChanged", &on_changed);
    set_field(lua_state, support::cell_address(&watcher), "_destroyed",
        &support::boolean_cell(false));
    let snapshot = support::push_closure(lua_state, thunk_of(&SNAPSHOT_THUNK).ok_or(0usize)?,
        c"DirectoryWatcher.Snapshot", &[path]).ok_or(0usize)?;
    let destroy = support::push_closure(lua_state, thunk_of(&WATCH_DESTROY_THUNK).ok_or(0usize)?,
        c"DirectoryWatcher.Destroy", &[]).ok_or(0usize)?;
    let watcher = watcher_keep.get().ok_or(0usize)?;
    let watcher_table = support::cell_address(&watcher);
    set_field(lua_state, watcher_table, "Destroy", &support::function_cell(destroy));
    let count = support::call_lua(lua_state, snapshot, &[])?;
    let initial = if count >= 1 {
        support::result_cell(lua_state, 0).unwrap_or_else(support::nil_cell)
    } else { support::nil_cell() };
    set_field(lua_state, watcher_table, "_snapshot", &initial);
    let step = support::push_closure(lua_state, thunk_of(&WATCH_STEP_THUNK).ok_or(0usize)?,
        c"DirectoryWatcher.Step", &[watcher, support::function_cell(snapshot)]).ok_or(0usize)?;
    let loop_function = stored(&WATCH_LOOP).ok_or(0usize)?;
    let spawn = task_spawn(lua_state).ok_or(0usize)?;
    let _ = support::call_lua(lua_state, spawn,
        &[support::function_cell(loop_function), watcher, support::function_cell(step)])?;
    let _ = write_ptr(lua_state + LS_TOP, top);
    let watcher = watcher_keep.get().ok_or(0usize)?;
    Ok(if support::push_cell(lua_state, &watcher) { 1 } else { 0 })
}

unsafe extern "sysv64" fn directory_snapshot_native(lua_state: usize) -> i32 {
    support::finish(directory_snapshot(lua_state))
}

unsafe extern "sysv64" fn directory_step_native(lua_state: usize) -> i32 {
    support::finish(directory_step(lua_state))
}

unsafe extern "sysv64" fn directory_destroy_native(lua_state: usize) -> i32 {
    support::finish(directory_destroy(lua_state))
}

unsafe extern "sysv64" fn directory_watcher_new_native(lua_state: usize) -> i32 {
    support::finish(directory_watcher_new(lua_state))
}

// ---------------------------------------------------------------------------
// MessageBox
// ---------------------------------------------------------------------------

fn message_box_method(lua_state: usize, name: &str) -> Result<usize, usize> {
    let object = arg(lua_state, 1);
    let object_table = table_address(&object).ok_or(0usize)?;
    match name {
        "OnChoice" => {
            let callback = arg(lua_state, 2);
            if support::cell_tag(&callback) != TAG_FUNCTION {
                return Err(raise(lua_state, "OnChoice expects a function"));
            }
            set_field(lua_state, object_table, "_callback", &callback);
            Ok(0)
        }
        "Close" => {
            if field_truthy(object_table, "_done") { return Ok(0); }
            let _ = support::call_object(lua_state, &object, "__deliver",
                &[text_cell(lua_state, "ForceClosed")])?;
            Ok(0)
        }
        "__deliver" => {
            let choice = arg(lua_state, 2);
            deliver(lua_state, &object, &choice)
        }
        _ => Ok(0),
    }
}

fn deliver(lua_state: usize, object: &Cell, choice: &Cell) -> Result<usize, usize> {
    let object_table = table_address(object).ok_or(0usize)?;
    let keep = support::Keep::store(lua_state, object).ok_or(0usize)?;
    if field_truthy(object_table, "_done") { return Ok(0); }
    set_field(lua_state, object_table, "_done", &support::boolean_cell(true));
    set_field(lua_state, object_table, "_closed", &support::boolean_cell(true));
    let callback = field(object_table, "_callback");
    let Some(callback) = callback.filter(|cell| support::cell_tag(cell) == TAG_FUNCTION) else {
        return Ok(0);
    };
    let xpcall = support::global_function(lua_state, "xpcall").ok_or(0usize)?;
    let handler = stored(&ERROR_HANDLER).ok_or(0usize)?;
    let object = keep.get().ok_or(0usize)?;
    let _object_keep = support::Keep::store(lua_state, &object);
    let _ = support::call_lua(lua_state, xpcall,
        &[callback, support::function_cell(handler), *choice])?;
    Ok(0)
}

fn message_box_show(lua_state: usize) -> Result<usize, usize> {
    let object = arg(lua_state, 1);
    let object_table = table_address(&object).ok_or(0usize)?;
    let object_keep = support::Keep::store(lua_state, &object).ok_or(0usize)?;
    if field_truthy(object_table, "_done") || field_truthy(object_table, "_showing") {
        return Ok(0);
    }
    set_field(lua_state, object_table, "_showing", &support::boolean_cell(true));
    let yield_value = field(object_table, "_yield");
    if !yield_requested(yield_value.as_ref()) {
        let duration = duration_value(field(object_table, "_duration").as_ref());
        if let Some(duration) = duration.filter(|&duration| duration > 0.0) {
            let delay = task_delay(lua_state).ok_or(0usize)?;
            let timeout = support::push_closure(lua_state, thunk_of(&MESSAGE_TIMEOUT_THUNK).ok_or(0usize)?,
                c"MessageBox.Timeout", &[object]).ok_or(0usize)?;
            let _ = support::call_lua(lua_state, delay,
                &[support::number_cell(duration), support::function_cell(timeout)])?;
        }
        return Ok(0);
    }
    let started = read_clock(lua_state)?;
    let duration = duration_value(field(object_table, "_duration").as_ref());
    let duration_cell = duration.map(support::number_cell).unwrap_or_else(support::nil_cell);
    let poll = support::push_closure(lua_state, thunk_of(&MESSAGE_POLL_THUNK).ok_or(0usize)?,
        c"MessageBox.Poll", &[support::number_cell(started), duration_cell]).ok_or(0usize)?;
    let wait_loop = stored(&WAIT_LOOP).ok_or(0usize)?;
    let object = object_keep.get().ok_or(0usize)?;
    let _ = support::call_lua(lua_state, wait_loop,
        &[object, support::function_cell(poll)])?;
    Ok(0)
}

fn message_box_poll(lua_state: usize) -> Result<usize, usize> {
    let closure = support::current_closure(lua_state).ok_or(0usize)?;
    let started = support::upvalue(closure, 1).as_ref().and_then(number_value).unwrap_or(0.0);
    let duration = support::upvalue(closure, 2).as_ref().and_then(number_value);
    let object = arg(lua_state, 1);
    let keep = support::Keep::store(lua_state, &object).ok_or(0usize)?;
    let now = read_clock(lua_state)?;
    if timeout_reached(now - started, duration) {
        let object = keep.get().ok_or(0usize)?;
        let _ = support::call_object(lua_state, &object, "__deliver",
            &[text_cell(lua_state, "TimedOut")])?;
    }
    Ok(0)
}

fn message_box_timeout(lua_state: usize) -> Result<usize, usize> {
    let closure = support::current_closure(lua_state).ok_or(0usize)?;
    let object = support::upvalue(closure, 1).ok_or(0usize)?;
    let object_table = table_address(&object).ok_or(0usize)?;
    if !field_truthy(object_table, "_done") && !field_truthy(object_table, "_closed") {
        let _ = support::call_object(lua_state, &object, "__deliver",
            &[text_cell(lua_state, "TimedOut")])?;
    }
    Ok(0)
}

fn message_box_new(lua_state: usize) -> Result<usize, usize> {
    let options = arg(lua_state, 1);
    let tag = support::cell_tag(&options);
    if tag != TAG_TABLE && tag != TAG_NIL {
        return Err(raise(lua_state, "MessageBox.new expects an options table"));
    }
    let has_options = tag == TAG_TABLE;
    let _options_keep = if has_options {
        support::Keep::store(lua_state, &options)
    } else { None };
    let read = |name: &str| -> Result<Option<Cell>, usize> {
        if !has_options { return Ok(None); }
        support::index_object(lua_state, &options, name)
    };
    let callback = read("Callback")?;
    let yield_value = read("Yield")?;
    let duration = read("Duration")?;
    let title = read("Title")?;
    let text = read("Text")?;
    let icon = read("Icon")?;
    let buttons = read("Buttons")?;
    let metatable = stored(&MESSAGE_BOX_METATABLE).ok_or(0usize)?;
    let object = support::create_table(lua_state, 0, 11).ok_or(0usize)?;
    let _keep = support::Keep::store(lua_state, &support::table_cell(object));
    let fields: [(&str, Cell); 10] = [
        ("_callback", callback.unwrap_or_else(support::nil_cell)),
        ("_yield", support::boolean_cell(yield_requested(yield_value.as_ref()))),
        ("_duration", duration.unwrap_or_else(support::nil_cell)),
        ("_done", support::boolean_cell(false)),
        ("_closed", support::boolean_cell(false)),
        ("_showing", support::boolean_cell(false)),
        ("Title", title.unwrap_or_else(support::nil_cell)),
        ("Text", text.unwrap_or_else(support::nil_cell)),
        ("Icon", icon.unwrap_or_else(support::nil_cell)),
        ("Buttons", buttons.unwrap_or_else(support::nil_cell)),
    ];
    for (name, value) in fields {
        set_field(lua_state, object, name, &value);
    }
    if !support::set_metatable(lua_state, &support::table_cell(object),
        &support::table_cell(metatable)) {
        return Ok(0);
    }
    Ok(if support::push_cell(lua_state, &support::table_cell(object)) { 1 } else { 0 })
}

unsafe extern "sysv64" fn message_box_on_choice_native(lua_state: usize) -> i32 {
    support::finish(message_box_method(lua_state, "OnChoice"))
}

unsafe extern "sysv64" fn message_box_close_native(lua_state: usize) -> i32 {
    support::finish(message_box_method(lua_state, "Close"))
}

unsafe extern "sysv64" fn message_box_deliver_native(lua_state: usize) -> i32 {
    support::finish(message_box_method(lua_state, "__deliver"))
}

unsafe extern "sysv64" fn message_box_show_native(lua_state: usize) -> i32 {
    support::finish(message_box_show(lua_state))
}

unsafe extern "sysv64" fn message_box_poll_native(lua_state: usize) -> i32 {
    support::finish(message_box_poll(lua_state))
}

unsafe extern "sysv64" fn message_box_timeout_native(lua_state: usize) -> i32 {
    support::finish(message_box_timeout(lua_state))
}

unsafe extern "sysv64" fn message_box_new_native(lua_state: usize) -> i32 {
    support::finish(message_box_new(lua_state))
}

fn report_callback_error(lua_state: usize) -> Result<usize, usize> {
    let failure = arg(lua_state, 1);
    let mut message = String::from("unknown error");
    if let Some(tostring) = support::global_function(lua_state, "tostring") {
        if let Ok(count) = support::call_lua(lua_state, tostring, &[failure]) {
            if count >= 1 {
                if let Some(text) = support::result_cell(lua_state, 0)
                    .as_ref().and_then(support::string_value) {
                    message = text;
                }
            }
        }
    }
    let mut trace = message.clone();
    if let Some(debug_table) = support::global_table(lua_state, "debug") {
        if let Some(traceback) = support::table_field_function(debug_table, "traceback") {
            let text = text_cell(lua_state, &message);
            if let Ok(count) = support::call_lua(lua_state, traceback,
                &[text, support::number_cell(2.0)]) {
                if count >= 1 {
                    if let Some(traced) = support::result_cell(lua_state, 0)
                        .as_ref().and_then(support::string_value) {
                        if !traced.is_empty() { trace = traced; }
                    }
                }
            }
        }
    }
    let mut reported = false;
    if let Some(getgenv) = support::global_function(lua_state, "getgenv") {
        if let Ok(count) = support::call_lua(lua_state, getgenv, &[]) {
            if count >= 1 {
                if let Some(environment) = support::result_cell(lua_state, 0)
                    .as_ref().and_then(table_address) {
                    if let Some((value, tag)) = support::lookup_string_field(environment,
                        "__synx_report_error_raw") {
                        if tag & support::TAG_MASK == TAG_FUNCTION
                            && support::call_lua(lua_state, value,
                                &[text_cell(lua_state, "runtime"),
                                  text_cell(lua_state, "Synapse X User Script"),
                                  text_cell(lua_state, &message),
                                  text_cell(lua_state, &trace)]).is_ok() {
                            reported = true;
                        }
                    }
                }
            }
        }
    }
    if !reported {
        if let Some(warn) = support::global_function(lua_state, "warn") {
            let text = format!("[Synapse X] Runtime Error\n{trace}");
            let _ = support::call_lua(lua_state, warn, &[text_cell(lua_state, &text)]);
        }
    }
    Ok(if support::push_cell(lua_state, &text_cell(lua_state, &message)) { 1 } else { 0 })
}

unsafe extern "sysv64" fn report_callback_error_native(lua_state: usize) -> i32 {
    support::finish(report_callback_error(lua_state))
}

// ---------------------------------------------------------------------------
// hooksignal
// ---------------------------------------------------------------------------

fn signal_key(lua_state: usize, signal: &Cell) -> Result<String, usize> {
    let layout = if let Some(layout) = support::global_function(lua_state,
        "__synx_signal_layout_raw") {
        let count = support::call_lua(lua_state, layout, &[*signal])?;
        if count >= 1 {
            support::result_cell(lua_state, 0).as_ref().and_then(support::string_value)
        } else { None }
    } else { None };
    if layout.is_some() {
        return Ok(signal_key_text(layout, String::new()));
    }
    let tostring = support::global_function(lua_state, "tostring").ok_or(0usize)?;
    let count = support::call_lua(lua_state, tostring, &[*signal])?;
    let fallback = if count >= 1 {
        support::result_cell(lua_state, 0).as_ref().and_then(support::string_value)
            .unwrap_or_default()
    } else { String::new() };
    Ok(signal_key_text(None, fallback))
}

fn hook_states() -> Option<usize> {
    stored(&HOOK_STATES)
}

fn hook_signal(lua_state: usize) -> Result<usize, usize> {
    let signal = arg(lua_state, 1);
    let hook = arg(lua_state, 2);
    let signal_keep = support::Keep::store(lua_state, &signal).ok_or(0usize)?;
    let hook_keep = support::Keep::store(lua_state, &hook).ok_or(0usize)?;
    let typeof_fn = support::global_function(lua_state, "typeof").ok_or(0usize)?;
    let count = support::call_lua(lua_state, typeof_fn, &[signal])?;
    let kind = if count >= 1 {
        support::result_cell(lua_state, 0).as_ref().and_then(support::string_value)
    } else { None };
    if kind.as_deref() != Some("RBXScriptSignal") {
        return Err(raise(lua_state, "hooksignal expects an RBXScriptSignal"));
    }
    if support::cell_tag(&hook) != TAG_FUNCTION {
        return Err(raise(lua_state, "hooksignal expects a hook function"));
    }
    let signal = signal_keep.get().ok_or(0usize)?;
    let hook = hook_keep.get().ok_or(0usize)?;
    let restore = support::global_function(lua_state, "restoresignal").ok_or(0usize)?;
    let _ = support::call_lua(lua_state, restore, &[signal])?;
    let getconnections = support::global_function(lua_state, "getconnections").ok_or(0usize)?;
    let count = support::call_lua(lua_state, getconnections, &[signal])?;
    let connections = if count >= 1 {
        support::result_cell(lua_state, 0).filter(|cell| support::cell_tag(cell) == TAG_TABLE)
    } else { None };
    let Some(connections) = connections else {
        return Err(raise(lua_state, "hooksignal could not enumerate connections"));
    };
    let _connections_keep = support::Keep::store(lua_state, &connections).ok_or(0usize)?;
    let connections = support::cell_address(&connections);
    let entries = support::create_table(lua_state, 0, 0).ok_or(0usize)?;
    let entries_keep = support::Keep::store(lua_state, &support::table_cell(entries)).ok_or(0usize)?;
    let mut added = 0usize;
    for index in 1..=array_count(connections).min(MAX_ENTRIES) {
        let Some((value, tag)) = support::lookup_number_field(connections, index) else { break };
        let connection = support::cell_from(value, tag);
        if support::cell_tag(&connection) != TAG_TABLE { continue; }
        let lua_connection = support::index_object(lua_state, &connection, "LuaConnection")?;
        if !lua_connection.as_ref().is_some_and(is_truthy) { continue; }
        let enabled = support::index_object(lua_state, &connection, "Enabled")?;
        if !enabled.as_ref().is_some_and(is_truthy) { continue; }
        let original = support::index_object(lua_state, &connection, "Function")?;
        let Some(original) = original.filter(|cell| support::cell_tag(cell) == TAG_FUNCTION)
            else { continue };
        if support::call_object(lua_state, &connection, "Disable", &[]).is_err() { continue; }
        let entry = support::create_table(lua_state, 0, 2).ok_or(0usize)?;
        set_field(lua_state, entry, "connection", &connection);
        set_field(lua_state, entry, "callback", &original);
        added += 1;
        let entries = entries_keep.get().ok_or(0usize)?;
        support::set_table_value(lua_state, &entries, &support::number_cell(added as f64),
            &support::table_cell(entry));
    }
    let entries = entries_keep.get().ok_or(0usize)?;
    let proxy = support::push_closure(lua_state, thunk_of(&HOOK_PROXY_THUNK).ok_or(0usize)?,
        c"hooksignal.proxy", &[entries, hook]).ok_or(0usize)?;
    let signal = signal_keep.get().ok_or(0usize)?;
    let count = support::call_object(lua_state, &signal, "Connect",
        &[support::function_cell(proxy)])?;
    let proxy_connection = if count >= 1 {
        support::result_cell(lua_state, 0).unwrap_or_else(support::nil_cell)
    } else { support::nil_cell() };
    let state = support::create_table(lua_state, 0, 2).ok_or(0usize)?;
    let state_keep = support::Keep::store(lua_state, &support::table_cell(state)).ok_or(0usize)?;
    set_field(lua_state, state, "entries", &entries);
    set_field(lua_state, state, "proxy", &proxy_connection);
    let key = signal_key(lua_state, &signal)?;
    let states = hook_states().ok_or(0usize)?;
    let state = state_keep.get().ok_or(0usize)?;
    support::set_table_value(lua_state, &support::table_cell(states), &text_cell(lua_state, &key),
        &state);
    Ok(0)
}

fn hook_proxy(lua_state: usize) -> Result<usize, usize> {
    let closure = support::current_closure(lua_state).ok_or(0usize)?;
    let entries = support::upvalue(closure, 1).as_ref().and_then(table_address).ok_or(0usize)?;
    let hook = support::upvalue(closure, 2).as_ref().and_then(function_address).ok_or(0usize)?;
    let arguments = collect_arguments(lua_state)?;
    let count = array_count(entries).min(MAX_ENTRIES);
    for index in 1..=count {
        let Some((value, tag)) = support::lookup_number_field(entries, index) else { break };
        if tag & support::TAG_MASK != TAG_TABLE { continue; }
        let entry = value;
        let connection = field(entry, "connection").unwrap_or_else(support::nil_cell);
        let callback = field(entry, "callback").unwrap_or_else(support::nil_cell);
        let info = support::create_table(lua_state, 0, 3).ok_or(0usize)?;
        set_field(lua_state, info, "Connection", &connection);
        set_field(lua_state, info, "Function", &callback);
        set_field(lua_state, info, "Index", &support::number_cell(hook_entry_index(count, index) as f64));
        let mut hook_arguments = Vec::with_capacity(arguments.len() + 1);
        hook_arguments.push(support::table_cell(info));
        hook_arguments.extend_from_slice(&arguments);
        let hook_count = support::call_lua(lua_state, hook, &hook_arguments)?;
        let allow = if hook_count >= 1 { support::result_cell(lua_state, 0) } else { None };
        if !hook_allows(allow.as_ref()) { continue; }
        if support::cell_tag(&callback) != TAG_FUNCTION { continue; }
        let xpcall = support::global_function(lua_state, "xpcall").ok_or(0usize)?;
        let handler = stored(&ERROR_HANDLER).ok_or(0usize)?;
        let mut call_arguments = Vec::with_capacity(arguments.len() + 2);
        call_arguments.push(callback);
        call_arguments.push(support::function_cell(handler));
        call_arguments.extend_from_slice(&arguments);
        let _ = support::call_lua(lua_state, xpcall, &call_arguments)?;
    }
    Ok(0)
}

fn restore_signal(lua_state: usize) -> Result<usize, usize> {
    let signal = arg(lua_state, 1);
    let key = signal_key(lua_state, &signal)?;
    let Some(states) = hook_states() else { return Ok(0) };
    let Some((state, tag)) = support::lookup_string_field(states, &key) else { return Ok(0) };
    if tag & support::TAG_MASK != TAG_TABLE { return Ok(0); }
    let state_keep = support::Keep::store(lua_state, &support::table_cell(state)).ok_or(0usize)?;
    support::set_table_value(lua_state, &support::table_cell(states),
        &text_cell(lua_state, &key), &support::nil_cell());
    let state = support::cell_address(&state_keep.get().ok_or(0usize)?);
    if let Some(proxy) = field(state, "proxy").filter(is_truthy) {
        pcall_ignore(support::call_object(lua_state, &proxy, "Disconnect", &[]))?;
    }
    if let Some(entries) = field(state, "entries").and_then(|cell| table_address(&cell)) {
        for index in 1..=array_count(entries).min(MAX_ENTRIES) {
            let Some((value, tag)) = support::lookup_number_field(entries, index) else { break };
            if tag & support::TAG_MASK != TAG_TABLE { continue; }
            if let Some(connection) = field(value, "connection")
                .filter(|cell| support::cell_tag(cell) == TAG_TABLE) {
                pcall_ignore(support::call_object(lua_state, &connection, "Enable", &[]))?;
            }
        }
    }
    Ok(0)
}

fn is_signal_hooked(lua_state: usize) -> Result<usize, usize> {
    let signal = arg(lua_state, 1);
    let key = signal_key(lua_state, &signal)?;
    let hooked = hook_states().and_then(|states| support::lookup_string_field(states, &key))
        .is_some_and(|(_, tag)| tag & support::TAG_MASK != TAG_NIL);
    Ok(support::push_boolean(lua_state, hooked) as usize)
}

unsafe extern "sysv64" fn hook_signal_native(lua_state: usize) -> i32 {
    support::finish(hook_signal(lua_state))
}

unsafe extern "sysv64" fn hook_proxy_native(lua_state: usize) -> i32 {
    support::finish(hook_proxy(lua_state))
}

unsafe extern "sysv64" fn restore_signal_native(lua_state: usize) -> i32 {
    support::finish(restore_signal(lua_state))
}

unsafe extern "sysv64" fn is_signal_hooked_native(lua_state: usize) -> i32 {
    support::finish(is_signal_hooked(lua_state))
}

// ---------------------------------------------------------------------------
// Install
// ---------------------------------------------------------------------------

fn global_or_create(lua_state: usize, name: &str) -> Result<usize, String> {
    if let Some(table) = support::global_table(lua_state, name) { return Ok(table); }
    let table = support::create_table(lua_state, 0, 0)
        .ok_or_else(|| format!("{name} table is unavailable"))?;
    if !support::publish_value(lua_state, name, &support::table_cell(table)) {
        return Err(format!("{name} table could not be published"));
    }
    Ok(table)
}

fn install_message_box(lua_state: usize, callbacks: &mut support::Callbacks) -> Result<(), String> {
    let methods = support::create_table(lua_state, 0, 4)
        .ok_or("message box method table is unavailable")?;
    for (name, inner) in [
        ("OnChoice", message_box_on_choice_native as unsafe extern "sysv64" fn(usize) -> i32),
        ("Close", message_box_close_native),
        ("Show", message_box_show_native),
        ("__deliver", message_box_deliver_native),
    ] {
        let thunk = callbacks.thunk(inner).ok_or("message box thunk is unavailable")?;
        let closure = support::push_closure(lua_state, thunk, c"message box method", &[])
            .ok_or("message box method could not be built")?;
        if !set_field(lua_state, methods, name, &support::function_cell(closure)) {
            return Err(format!("message box method {name} could not be stored"));
        }
        pop_cells(lua_state, 1);
    }
    let metatable = support::create_table(lua_state, 0, 1)
        .ok_or("message box metatable is unavailable")?;
    if !set_field(lua_state, metatable, "__index", &support::table_cell(methods)) {
        return Err("message box metatable index could not be stored".into());
    }
    if !support::root(lua_state, &support::table_cell(metatable)) {
        return Err("message box metatable could not be rooted".into());
    }
    MESSAGE_BOX_METATABLE.store(metatable, Ordering::Release);
    let message_box = global_or_create(lua_state, "MessageBox")?;
    if field(message_box, "Icons").is_none() {
        let icons = support::create_table(lua_state, 0, 4)
            .ok_or("message box icon table is unavailable")?;
        for name in ["Error", "Question", "Warning", "Information"] {
            if !set_field(lua_state, icons, name, &text_cell(lua_state, name)) {
                return Err(format!("message box icon {name} could not be stored"));
            }
        }
        if !set_field(lua_state, message_box, "Icons", &support::table_cell(icons)) {
            return Err("message box icon table could not be stored".into());
        }
    }
    Ok(())
}

pub fn register() -> Result<(), String> {
    let snapshot = guest::exec::ready_snapshot()?;
    support::install(snapshot.image_base, snapshot.lua_state)?;
    let lua_state = snapshot.lua_state;
    let top = read_ptr(lua_state + LS_TOP).ok_or("signal family stack is unavailable")?;
    let mut callbacks = support::Callbacks::new().ok_or("signal family thunk page is unavailable")?;
    for (slot, inner) in [
        (&CONNECT_THUNK, signal_connect_native as unsafe extern "sysv64" fn(usize) -> i32),
        (&DISCONNECT_THUNK, signal_disconnect_native),
        (&CONNECTION_FIRE_THUNK, signal_connection_fire_native),
        (&WAIT_THUNK, signal_wait_native),
        (&WAIT_SPAWN_THUNK, signal_wait_spawn_native),
        (&EVENT_FIRE_THUNK, signal_fire_native),
        (&SNAPSHOT_THUNK, directory_snapshot_native),
        (&WATCH_STEP_THUNK, directory_step_native),
        (&WATCH_DESTROY_THUNK, directory_destroy_native),
        (&MESSAGE_POLL_THUNK, message_box_poll_native),
        (&MESSAGE_TIMEOUT_THUNK, message_box_timeout_native),
        (&HOOK_PROXY_THUNK, hook_proxy_native),
    ] {
        let thunk = callbacks.thunk(inner).ok_or("signal family thunk is unavailable")?;
        slot.store(thunk, Ordering::Release);
    }
    let handler = support::push_closure(lua_state,
        callbacks.thunk(report_callback_error_native).ok_or("error handler thunk is unavailable")?,
        c"report callback error", &[]).ok_or("error handler could not be built")?;
    if !support::root(lua_state, &support::function_cell(handler)) {
        return Err("error handler could not be rooted".into());
    }
    ERROR_HANDLER.store(handler, Ordering::Release);
    support::publish_function(lua_state, "__synx_report_callback_error", handler);

    let wait_loop = load_template(snapshot, MESSAGE_WAIT_SOURCE, "synx_message_box_wait")?;
    WAIT_LOOP.store(wait_loop, Ordering::Release);
    let watch_loop = load_template(snapshot, WATCH_LOOP_SOURCE, "synx_directory_watch")?;
    WATCH_LOOP.store(watch_loop, Ordering::Release);

    let hook_states = support::create_table(lua_state, 0, 0)
        .ok_or("hooksignal state table is unavailable")?;
    if !support::root(lua_state, &support::table_cell(hook_states)) {
        return Err("hooksignal state table could not be rooted".into());
    }
    HOOK_STATES.store(hook_states, Ordering::Release);

    let signal = global_or_create(lua_state, "Signal")?;
    let new_signal = support::push_closure(lua_state,
        callbacks.thunk(signal_new_native).ok_or("Signal.new thunk is unavailable")?,
        c"Signal.new", &[]).ok_or("Signal.new could not be built")?;
    if !set_field(lua_state, signal, "new", &support::function_cell(new_signal)) {
        return Err("Signal.new could not be stored".into());
    }
    pop_cells(lua_state, 1);

    let watcher = global_or_create(lua_state, "DirectoryWatcher")?;
    let new_watcher = support::push_closure(lua_state,
        callbacks.thunk(directory_watcher_new_native).ok_or("DirectoryWatcher thunk is unavailable")?,
        c"DirectoryWatcher.new", &[]).ok_or("DirectoryWatcher.new could not be built")?;
    if !set_field(lua_state, watcher, "new", &support::function_cell(new_watcher))
        || !set_field(lua_state, watcher, "New", &support::function_cell(new_watcher)) {
        return Err("DirectoryWatcher.new could not be stored".into());
    }
    pop_cells(lua_state, 1);

    install_message_box(lua_state, &mut callbacks)?;
    let message_box = global_or_create(lua_state, "MessageBox")?;
    let new_message_box = support::push_closure(lua_state,
        callbacks.thunk(message_box_new_native).ok_or("MessageBox thunk is unavailable")?,
        c"MessageBox.new", &[]).ok_or("MessageBox.new could not be built")?;
    if !set_field(lua_state, message_box, "new", &support::function_cell(new_message_box))
        || !set_field(lua_state, message_box, "New", &support::function_cell(new_message_box)) {
        return Err("MessageBox.new could not be stored".into());
    }
    pop_cells(lua_state, 1);

    let hook = support::push_closure(lua_state,
        callbacks.thunk(hook_signal_native).ok_or("hooksignal thunk is unavailable")?,
        c"hooksignal", &[]).ok_or("hooksignal could not be built")?;
    let restore = support::push_closure(lua_state,
        callbacks.thunk(restore_signal_native).ok_or("restoresignal thunk is unavailable")?,
        c"restoresignal", &[]).ok_or("restoresignal could not be built")?;
    let hooked = support::push_closure(lua_state,
        callbacks.thunk(is_signal_hooked_native).ok_or("issignalhooked thunk is unavailable")?,
        c"issignalhooked", &[]).ok_or("issignalhooked could not be built")?;
    for (name, value) in [
        ("hooksignal", hook), ("hook_signal", hook),
        ("restoresignal", restore), ("restore_signal", restore),
        ("issignalhooked", hooked), ("is_signal_hooked", hooked),
    ] {
        if !support::publish_function(lua_state, name, value) {
            return Err(format!("{name} could not be published"));
        }
    }
    pop_cells(lua_state, 3);
    let _ = write_ptr(lua_state + LS_TOP, top);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn string_at(address: usize) -> Cell {
        support::cell_from(address, TAG_STRING)
    }

    #[test]
    fn timeout_only_fires_for_reached_numeric_durations() {
        assert!(!timeout_reached(0.0, None));
        assert!(!timeout_reached(0.4, Some(1.0)));
        assert!(timeout_reached(1.0, Some(1.0)));
        assert!(timeout_reached(2.5, Some(0.0)));
        assert!(timeout_reached(9.0, Some(0.5)));
    }

    #[test]
    fn yield_defaults_to_true_unless_explicitly_false() {
        assert!(yield_requested(None));
        assert!(yield_requested(Some(&support::boolean_cell(true))));
        assert!(yield_requested(Some(&support::number_cell(0.0))));
        assert!(!yield_requested(Some(&support::boolean_cell(false))));
    }

    #[test]
    fn durations_accept_numbers_only() {
        assert_eq!(duration_value(None), None);
        assert_eq!(duration_value(Some(&support::number_cell(2.5))), Some(2.5));
        assert_eq!(duration_value(Some(&support::boolean_cell(true))), None);
        assert_eq!(duration_value(Some(&support::nil_cell())), None);
    }

    #[test]
    fn hook_only_skips_an_explicit_false() {
        assert!(hook_allows(None));
        assert!(hook_allows(Some(&support::boolean_cell(true))));
        assert!(hook_allows(Some(&support::nil_cell())));
        assert!(hook_allows(Some(&support::number_cell(0.0))));
        assert!(!hook_allows(Some(&support::boolean_cell(false))));
    }

    #[test]
    fn hook_indices_count_down_from_the_last_entry() {
        assert_eq!(hook_entry_index(3, 1), 2);
        assert_eq!(hook_entry_index(3, 3), 0);
        assert_eq!(hook_entry_index(0, 1), 0);
    }

    #[test]
    fn snapshot_changes_on_new_and_different_values() {
        let first = string_at(0x1000);
        let same = string_at(0x1000);
        let other = string_at(0x2000);
        assert!(snapshot_changed(None, &first));
        assert!(!snapshot_changed(Some(&first), &same));
        assert!(snapshot_changed(Some(&first), &other));
        assert!(snapshot_changed(Some(&support::nil_cell()), &first));
        assert!(!snapshot_changed(Some(&support::nil_cell()), &support::nil_cell()));
        assert!(!snapshot_changed(Some(&support::number_cell(1.0)), &support::number_cell(1.0)));
        assert!(snapshot_changed(Some(&support::number_cell(1.0)), &support::number_cell(2.0)));
        assert!(!snapshot_changed(Some(&support::boolean_cell(true)), &support::boolean_cell(true)));
        assert!(snapshot_changed(Some(&support::boolean_cell(true)), &support::boolean_cell(false)));
    }

    #[test]
    fn signal_keys_prefer_the_native_layout() {
        assert_eq!(signal_key_text(Some("class=Player|event=Kill".into()), "x".into()),
            "class=Player|event=Kill");
        assert_eq!(signal_key_text(None, "signal 0x1".into()), "signal 0x1");
    }
}
