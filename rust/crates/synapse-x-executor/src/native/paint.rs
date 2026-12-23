//! DrawingImmediate: the paint registry, the RenderStepped frame driver, the
//! locked paint handles and the geometry validators.

use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};

use guest::layout::{TAG_FUNCTION, TAG_NIL, TAG_NUMBER, TAG_TABLE, TVALUE_STRIDE};

use crate::native::support::{self, Cell};

const MAX_PAINT_CONNECTIONS: usize = 256;
const MAX_GEOMETRY_ARGUMENTS: usize = 24;

const PRIMITIVE_LINE: f64 = 1.0;
const PRIMITIVE_CIRCLE: f64 = 2.0;
const PRIMITIVE_FILLED_CIRCLE: f64 = 3.0;
const PRIMITIVE_TRIANGLE: f64 = 4.0;
const PRIMITIVE_FILLED_TRIANGLE: f64 = 5.0;
const PRIMITIVE_RECTANGLE: f64 = 6.0;
const PRIMITIVE_FILLED_RECTANGLE: f64 = 7.0;
const PRIMITIVE_QUAD: f64 = 8.0;
const PRIMITIVE_FILLED_QUAD: f64 = 9.0;
const PRIMITIVE_TEXT: f64 = 10.0;
const PRIMITIVE_OUTLINED_TEXT: f64 = 11.0;

static CALLBACKS: AtomicUsize = AtomicUsize::new(0);
static HANDLE_DATA: AtomicUsize = AtomicUsize::new(0);
static METHODS: AtomicUsize = AtomicUsize::new(0);
static HANDLE_METATABLE: AtomicUsize = AtomicUsize::new(0);
static DISCONNECT_THUNK: AtomicUsize = AtomicUsize::new(0);
static FRAME_THUNK: AtomicUsize = AtomicUsize::new(0);
static NEXT_CONNECTION_ID: AtomicU64 = AtomicU64::new(1);
static CONNECTION_KEY: AtomicU64 = AtomicU64::new(0);
static LOOP_RUNNING: AtomicBool = AtomicBool::new(false);
static FRAME_ACTIVE: AtomicBool = AtomicBool::new(false);
static PAINT_DEPTH: AtomicUsize = AtomicUsize::new(0);

struct DepthGuard;

impl DepthGuard {
    fn enter() -> Self { PAINT_DEPTH.fetch_add(1, Ordering::AcqRel); Self }
}

impl Drop for DepthGuard {
    fn drop(&mut self) { PAINT_DEPTH.fetch_sub(1, Ordering::AcqRel); }
}

fn paint_depth() -> usize { PAINT_DEPTH.load(Ordering::Acquire) }

fn stored(slot: &AtomicUsize) -> Option<usize> {
    Some(slot.load(Ordering::Acquire)).filter(|&value| value != 0)
}

fn field(table: usize, name: &str) -> Option<Cell> {
    support::lookup_string_field(table, name).map(|(value, tag)| support::cell_from(value, tag))
}

fn set_field(lua_state: usize, table: usize, name: &str, value: &Cell) -> bool {
    support::set_field_value(lua_state, table, name, value)
}

fn number_field(table: usize, name: &str) -> Option<f64> {
    field(table, name).and_then(|cell| number_value(&cell))
}

fn number_value(cell: &Cell) -> Option<f64> {
    (support::cell_tag(cell) == TAG_NUMBER)
        .then(|| f64::from_bits(u64::from_le_bytes(cell[..8].try_into().unwrap())))
}

fn truthy(cell: Option<Cell>) -> bool { support::truthy(cell) }

fn table_length(table: usize) -> usize {
    let mut length = 0usize;
    while length < MAX_PAINT_CONNECTIONS * 4
        && support::lookup_number_field(table, length + 1).is_some() {
        length += 1;
    }
    length
}

fn pop_cells(lua_state: usize, count: usize) {
    if let Some(top) = guest::memory::read_ptr(lua_state + guest::layout::LS_TOP) {
        let _ = guest::memory::write_ptr(lua_state + guest::layout::LS_TOP,
            top.saturating_sub(count * TVALUE_STRIDE));
    }
}

fn raise(lua_state: usize, message: &str) -> usize {
    let _ = support::push_text(lua_state, message);
    0
}

fn safe_index(lua_state: usize, object: &Cell, name: &str) -> Result<Option<Cell>, usize> {
    match support::index_object(lua_state, object, name) {
        Ok(value) => Ok(value),
        Err(address) if address == usize::MAX => Err(address),
        Err(_) => {
            if let Some(base) = guest::memory::read_ptr(lua_state + guest::layout::LS_BASE) {
                let _ = guest::memory::write_ptr(lua_state + guest::layout::LS_TOP, base);
            }
            Ok(None)
        }
    }
}

fn call_global(lua_state: usize, name: &str, arguments: &[Cell])
    -> Result<Option<usize>, usize> {
    let Some(function) = support::global_function(lua_state, name) else { return Ok(None); };
    support::call_lua(lua_state, function, arguments).map(Some)
}

fn handle_data_of(handle: &Cell) -> Option<Cell> {
    let weak = stored(&HANDLE_DATA)?;
    support::lookup_object_field(weak, support::cell_address(handle),
        support::cell_tag(handle) & support::TAG_MASK)
        .map(|(value, tag)| support::cell_from(value, tag))
        .filter(|cell| support::cell_tag(cell) == TAG_TABLE)
}

fn callbacks_table() -> Option<usize> { stored(&CALLBACKS) }

fn append_callback(lua_state: usize, record: usize) -> Option<usize> {
    let callbacks = callbacks_table()?;
    let index = table_length(callbacks) + 1;
    if index > MAX_PAINT_CONNECTIONS { return None; }
    support::set_table_value(lua_state, &support::table_cell(callbacks),
        &support::number_cell(index as f64), &support::table_cell(record));
    Some(index)
}

fn remove_callback(lua_state: usize, id: f64) {
    let Some(callbacks) = callbacks_table() else { return; };
    let length = table_length(callbacks);
    let mut write = 1usize;
    for index in 1..=length {
        let Some((value, tag)) = support::lookup_number_field(callbacks, index) else { break; };
        let record = support::cell_from(value, tag);
        let keep = support::cell_tag(&record) == TAG_TABLE
            && number_field(support::cell_address(&record), "id") != Some(id);
        if keep {
            support::set_table_value(lua_state, &support::table_cell(callbacks),
                &support::number_cell(write as f64), &record);
            write += 1;
        }
    }
    for index in write..=length {
        support::set_table_value(lua_state, &support::table_cell(callbacks),
            &support::number_cell(index as f64), &support::nil_cell());
    }
}

fn record_active(record: &Cell) -> bool {
    support::cell_tag(record) == TAG_TABLE
        && truthy(field(support::cell_address(record), "active"))
}

fn report_callback_error(lua_state: usize, failure: Cell) {
    let message = match call_global(lua_state, "tostring", &[failure]) {
        Ok(Some(count)) if count >= 1 => support::result_cell(lua_state, 0)
            .and_then(|cell| support::string_value(&cell)).unwrap_or_else(|| "unknown error".into()),
        _ => "unknown error".into(),
    };
    let mut trace = message.clone();
    if let Some(traceback) = support::global_table(lua_state, "debug")
        .and_then(|table| support::table_field_function(table, "traceback")) {
        let message_cell = text_cell(lua_state, &message).unwrap_or_else(support::nil_cell);
        if let Ok(Some(count)) = call_global(lua_state, "pcall",
            &[support::function_cell(traceback), message_cell, support::number_cell(2.0)]) {
            if count >= 2 && support::result_boolean(lua_state, 0) {
                if let Some(traced) = support::result_cell(lua_state, 1)
                    .and_then(|cell| support::string_value(&cell)) {
                    if !traced.is_empty() { trace = traced; }
                }
            }
        }
    }
    let environment = call_global(lua_state, "getgenv", &[]).ok().flatten()
        .filter(|&count| count >= 1)
        .and_then(|_| support::result_cell(lua_state, 0));
    let report = environment
        .and_then(|environment| field(support::cell_address(&environment), "__synx_report_error_raw"))
        .filter(|cell| support::cell_tag(cell) == TAG_FUNCTION)
        .map(|cell| support::cell_address(&cell));
    if let Some(report) = report {
        if let (Some(kind), Some(source), Some(message_cell), Some(trace_cell)) =
            (text_cell(lua_state, "runtime"), text_cell(lua_state, "Drawing callback"),
                text_cell(lua_state, &message), text_cell(lua_state, &trace)) {
            let _ = call_global(lua_state, "pcall",
                &[support::function_cell(report), kind, source, message_cell, trace_cell]);
        }
    } else {
        let text = format!("[Synapse X] Runtime Error\n{trace}");
        if let Some(text_cell) = text_cell(lua_state, &text) {
            let _ = call_global(lua_state, "pcall", &[support::function_cell(warn_target(lua_state).unwrap_or(0)), text_cell]);
        }
    }
}

fn warn_target(lua_state: usize) -> Option<usize> {
    support::global_function(lua_state, "warn")
}

fn text_cell(lua_state: usize, text: &str) -> Option<Cell> {
    support::push_text(lua_state, text)
}

fn run_frame(lua_state: usize) -> Result<usize, usize> {
    if FRAME_ACTIVE.swap(true, Ordering::AcqRel) { return Ok(0); }
    let result = (|| -> Result<usize, usize> {
        let Some(callbacks) = callbacks_table() else { return Ok(0); };
        let mut ordered: Vec<(f64, f64, Cell)> = Vec::new();
        for index in 1..=(MAX_PAINT_CONNECTIONS * 4) {
            let Some((value, tag)) = support::lookup_number_field(callbacks, index) else { break; };
            let record = support::cell_from(value, tag);
            if !record_active(&record) { continue; }
            let address = support::cell_address(&record);
            ordered.push((number_field(address, "zIndex").unwrap_or(0.0),
                number_field(address, "id").unwrap_or(0.0), record));
        }
        ordered.sort_by(|left, right| left.0.total_cmp(&right.0)
            .then(left.1.total_cmp(&right.1)));
        let mut keeps = Vec::with_capacity(ordered.len());
        for (_, _, record) in &ordered {
            if let Some(keep) = support::Keep::store(lua_state, record) { keeps.push(keep); }
        }
        let _guard = DepthGuard::enter();
        for (index, (_, _, _)) in ordered.iter().enumerate() {
            let Some(record) = keeps.get(index).and_then(|keep| keep.get()) else { continue; };
            if !record_active(&record) { continue; }
            let Some(callback) = field(support::cell_address(&record), "callback")
                .filter(|cell| support::cell_tag(cell) == TAG_FUNCTION) else { continue; };
            let Some(create) = support::global_function(lua_state, "coroutine")
                .and_then(|coroutine| support::table_field_function(coroutine, "create")) else { continue; };
            let count = support::call_lua(lua_state, create, &[callback])?;
            if count < 1 { continue; }
            let Some(thread) = support::result_cell(lua_state, 0) else { continue; };
            let Some(resume) = support::global_function(lua_state, "coroutine")
                .and_then(|coroutine| support::table_field_function(coroutine, "resume")) else { continue; };
            let resume_count = support::call_lua(lua_state, resume, &[thread])?;
            if resume_count >= 2 && !support::result_boolean(lua_state, 0) {
                if let Some(failure) = support::result_cell(lua_state, 1) {
                    report_callback_error(lua_state, failure);
                }
            }
        }
        if table_length(callbacks) == 0 {
            disconnect_loop(lua_state);
        }
        Ok(0)
    })();
    FRAME_ACTIVE.store(false, Ordering::Release);
    result
}

fn disconnect_loop(lua_state: usize) {
    let key = CONNECTION_KEY.swap(0, Ordering::AcqRel);
    LOOP_RUNNING.store(false, Ordering::Release);
    if key == 0 { return; }
    if let Some(connection) = support::kept(key) {
        let _ = support::call_object(lua_state, &connection, "Disconnect", &[]);
    }
    support::release(lua_state, key);
}

fn ensure_loop(lua_state: usize) -> Result<(), usize> {
    if LOOP_RUNNING.swap(true, Ordering::AcqRel) { return Ok(()); }
    let thunk = FRAME_THUNK.load(Ordering::Acquire);
    if thunk == 0 { LOOP_RUNNING.store(false, Ordering::Release); return Ok(()); }
    let Some(frame) = support::push_closure(lua_state, thunk, c"paint frame", &[]) else {
        LOOP_RUNNING.store(false, Ordering::Release);
        return Ok(());
    };
    let connected = (|| -> Result<bool, usize> {
        let Some(game) = support::global_value(lua_state, "game") else { return Ok(false); };
        let Some(run_service) = support::call_object(lua_state, &game, "GetService",
            &[text_cell(lua_state, "RunService").unwrap_or_else(support::nil_cell)])
            .ok().filter(|&count| count >= 1)
            .and_then(|_| support::result_cell(lua_state, 0)) else { return Ok(false); };
        let Some(render_stepped) = support::index_object(lua_state, &run_service, "RenderStepped")
            .map_err(|_| 0usize)? else { return Ok(false); };
        let count = support::call_object(lua_state, &render_stepped, "Connect",
            &[support::function_cell(frame)]).map_err(|_| 0usize)?;
        if count < 1 { return Ok(false); }
        let Some(connection) = support::result_cell(lua_state, 0) else { return Ok(false); };
        let Some(key) = support::keep(lua_state, &connection) else { return Ok(false); };
        CONNECTION_KEY.store(key, Ordering::Release);
        Ok(true)
    })().unwrap_or(false);
    if !connected {
        // Without RenderStepped there is no frame to drive; leave the registry
        // intact so a later call can retry the connection.
        LOOP_RUNNING.store(false, Ordering::Release);
    }
    Ok(())
}

fn connect(lua_state: usize) -> Result<usize, usize> {
    let handle = support::argument_cell(lua_state, 1).unwrap_or_else(support::nil_cell);
    let Some(_handle_keep) = support::Keep::store(lua_state, &handle) else { return Ok(0); };
    let handle = _handle_keep.get().unwrap_or(handle);
    let Some(data) = handle_data_of(&handle) else {
        return Err(raise(lua_state, "Connect: invalid PaintHandle"));
    };
    let Some(callback) = support::argument_cell(lua_state, 2)
        .filter(|cell| support::cell_tag(cell) == TAG_FUNCTION) else {
        return Err(raise(lua_state, "Connect expects a function"));
    };
    let Some(z_index) = number_field(support::cell_address(&data), "zIndex") else { return Ok(0); };
    let id = NEXT_CONNECTION_ID.fetch_add(1, Ordering::AcqRel);
    if id > MAX_PAINT_CONNECTIONS as u64 * 1024 { return Ok(0); }
    let Some(record) = support::create_table(lua_state, 0, 5) else { return Ok(0); };
    for (name, value) in [("id", support::number_cell(id as f64)),
        ("callback", callback), ("zIndex", support::number_cell(z_index)),
        ("handle", handle), ("active", support::boolean_cell(true))] {
        let _ = set_field(lua_state, record, name, &value);
    }
    let Some(connections) = field(support::cell_address(&data), "connections")
        .filter(|cell| support::cell_tag(cell) == TAG_TABLE) else { return Ok(0); };
    let length = table_length(support::cell_address(&connections));
    support::set_table_value(lua_state, &support::table_cell(support::cell_address(&connections)),
        &support::number_cell((length + 1) as f64), &support::table_cell(record));
    let _ = append_callback(lua_state, record);
    ensure_loop(lua_state)?;
    let thunk = DISCONNECT_THUNK.load(Ordering::Acquire);
    if thunk == 0 { return Ok(0); }
    let Some(closure) = support::push_closure(lua_state, thunk, c"paint disconnect",
        &[handle, support::number_cell(id as f64)]) else { return Ok(0); };
    let Some(result) = support::create_table(lua_state, 0, 1) else { return Ok(0); };
    let _ = set_field(lua_state, result, "Disconnect", &support::function_cell(closure));
    pop_cells(lua_state, 2);
    Ok(if support::push_cell(lua_state, &support::table_cell(result)) { 1 } else { 0 })
}

fn disconnect_record(lua_state: usize, handle: &Cell, id: f64) {
    let Some(data) = handle_data_of(handle) else { return; };
    let data_address = support::cell_address(&data);
    let Some(connections) = field(data_address, "connections").filter(|cell| support::cell_tag(cell) == TAG_TABLE)
        else { return; };
    let connections = support::cell_address(&connections);
    let length = table_length(connections);
    let mut write = 1usize;
    for index in 1..=length {
        let Some((value, tag)) = support::lookup_number_field(connections, index) else { break; };
        let record = support::cell_from(value, tag);
        let record_address = support::cell_address(&record);
        let same = number_field(record_address, "id") == Some(id);
        if same {
            if record_active(&record) {
                let _ = set_field(lua_state, record_address, "active", &support::boolean_cell(false));
                remove_callback(lua_state, id);
            }
        } else if support::cell_tag(&record) == TAG_TABLE {
            support::set_table_value(lua_state, &support::table_cell(connections),
                &support::number_cell(write as f64), &record);
            write += 1;
        }
    }
    for index in write..=length {
        support::set_table_value(lua_state, &support::table_cell(connections),
            &support::number_cell(index as f64), &support::nil_cell());
    }
}

fn disconnect(lua_state: usize) -> Result<usize, usize> {
    let handle = support::argument_cell(lua_state, 1).unwrap_or_else(support::nil_cell);
    let Some(_handle_keep) = support::Keep::store(lua_state, &handle) else { return Ok(0); };
    let handle = _handle_keep.get().unwrap_or(handle);
    let Some(data) = handle_data_of(&handle) else {
        return Err(raise(lua_state, "Disconnect: invalid PaintHandle"));
    };
    let _ = data;
    let Some(id) = support::argument_cell(lua_state, 2).and_then(|cell| number_value(&cell)) else {
        return Err(raise(lua_state, "Disconnect expects an id"));
    };
    disconnect_record(lua_state, &handle, id);
    Ok(0)
}

fn clear(lua_state: usize) -> Result<usize, usize> {
    let handle = support::argument_cell(lua_state, 1).unwrap_or_else(support::nil_cell);
    let Some(_handle_keep) = support::Keep::store(lua_state, &handle) else { return Ok(0); };
    let handle = _handle_keep.get().unwrap_or(handle);
    let Some(data) = handle_data_of(&handle) else {
        return Err(raise(lua_state, "Clear: invalid PaintHandle"));
    };
    let data_address = support::cell_address(&data);
    let Some(connections) = field(data_address, "connections").filter(|cell| support::cell_tag(cell) == TAG_TABLE)
        else { return Ok(0); };
    let connections = support::cell_address(&connections);
    let length = table_length(connections);
    for index in 1..=length {
        let Some((value, tag)) = support::lookup_number_field(connections, index) else { break; };
        let record = support::cell_from(value, tag);
        let record_address = support::cell_address(&record);
        if record_active(&record) {
            let _ = set_field(lua_state, record_address, "active", &support::boolean_cell(false));
            if let Some(id) = number_field(record_address, "id") { remove_callback(lua_state, id); }
        }
    }
    let _ = support::set_field_value(lua_state, data_address, "connections",
        &support::table_cell(0));
    Ok(0)
}

fn returned_disconnect(lua_state: usize) -> Result<usize, usize> {
    let Some(closure) = support::current_closure(lua_state) else { return Ok(0); };
    let Some(handle) = support::upvalue(closure, 1) else { return Ok(0); };
    let Some(id) = support::upvalue(closure, 2).as_ref().and_then(number_value) else { return Ok(0); };
    let Some(_handle_keep) = support::Keep::store(lua_state, &handle) else { return Ok(0); };
    let handle = _handle_keep.get().unwrap_or(handle);
    disconnect_record(lua_state, &handle, id);
    Ok(0)
}

fn get_paint(lua_state: usize) -> Result<usize, usize> {
    let z_index = match support::argument_cell(lua_state, 1) {
        None => 0.0,
        Some(cell) => match number_value(&cell) {
            Some(value) => value.floor(),
            None => return Err(raise(lua_state, "GetPaint expects a number")),
        },
    };
    let Some(handle) = support::create_table(lua_state, 0, 0) else { return Ok(0); };
    let Some(metatable) = stored(&HANDLE_METATABLE) else { return Ok(0); };
    if !support::set_metatable(lua_state, &support::table_cell(handle), &support::table_cell(metatable)) {
        return Ok(0);
    }
    let Some(data) = support::create_table(lua_state, 0, 2) else { return Ok(0); };
    let _ = set_field(lua_state, data, "zIndex", &support::number_cell(z_index));
    let Some(connections) = support::create_table(lua_state, 0, 0) else { return Ok(0); };
    let _ = set_field(lua_state, data, "connections", &support::table_cell(connections));
    let Some(weak) = stored(&HANDLE_DATA) else { return Ok(0); };
    support::set_table_value(lua_state, &support::table_cell(weak),
        &support::table_cell(handle), &support::table_cell(data));
    pop_cells(lua_state, 2);
    Ok(if support::push_cell(lua_state, &support::table_cell(handle)) { 1 } else { 0 })
}

// ---------------------------------------------------------------------------
// Geometry validators
// ---------------------------------------------------------------------------

fn read_vector(lua_state: usize, value: &Cell, message: &str) -> Result<(f64, f64), usize> {
    if support::cell_tag(value) == TAG_NIL { return Err(raise(lua_state, message)); }
    let x = safe_index(lua_state, value, "X")?;
    let y = safe_index(lua_state, value, "Y")?;
    match (x.and_then(|cell| number_value(&cell)), y.and_then(|cell| number_value(&cell))) {
        (Some(x), Some(y)) => Ok((x, y)),
        _ => Err(raise(lua_state, message)),
    }
}

fn read_color(lua_state: usize, value: Option<&Cell>) -> (f64, f64, f64) {
    let Some(value) = value else { return (1.0, 1.0, 1.0); };
    let read = |name: &str| -> Option<f64> {
        safe_index(lua_state, value, name).ok().flatten().and_then(|cell| number_value(&cell))
    };
    match (read("R"), read("G"), read("B")) {
        (Some(r), Some(g), Some(b)) => (r, g, b),
        _ => (1.0, 1.0, 1.0),
    }
}

fn check_number(lua_state: usize, value: &Cell, message: &str) -> Result<f64, usize> {
    if let Some(number) = number_value(value) { return Ok(number); }
    match support::global_function(lua_state, "tonumber") {
        Some(tonumber) => {
            let count = support::call_lua(lua_state, tonumber, &[*value])?;
            if count >= 1 {
                if let Some(number) = support::result_cell(lua_state, 0).as_ref().and_then(number_value) {
                    return Ok(number);
                }
            }
            Err(raise(lua_state, message))
        }
        None => Err(raise(lua_state, message)),
    }
}

fn optional_number(lua_state: usize, value: Option<&Cell>, default: f64) -> Result<f64, usize> {
    match value {
        None => Ok(default),
        Some(cell) if support::cell_tag(cell) == TAG_NIL => Ok(default),
        Some(cell) => check_number(lua_state, cell, "number expected"),
    }
}

fn check_text(lua_state: usize, value: &Cell) -> Result<String, usize> {
    if let Some(text) = support::string_value(value) { return Ok(text); }
    if support::cell_tag(value) == TAG_NUMBER {
        let text = support::global_function(lua_state, "tostring")
            .map(|tostring| support::call_lua(lua_state, tostring, &[*value]))
            .transpose()?
            .filter(|&count| count >= 1)
            .and_then(|_| support::result_cell(lua_state, 0))
            .and_then(|cell| support::string_value(&cell));
        if let Some(text) = text { return Ok(text); }
    }
    Err(raise(lua_state, "string expected"))
}

fn primitive(lua_state: usize, kind: f64) -> Result<usize, usize> {
    if paint_depth() == 0 { return Err(raise(lua_state, "drawing function called outside of paint callback")); }
    let packed = pack_arguments(lua_state, 1).ok_or(0usize)?;
    let _packed_keep = support::Keep::store(lua_state, &support::table_cell(packed)).ok_or(0usize)?;
    let argument = |index: usize| support::lookup_number_field(packed, index)
        .map(|(value, tag)| support::cell_from(value, tag));
    let vector = |index: usize, message: &str| -> Result<(f64, f64), usize> {
        let value = argument(index).unwrap_or_else(support::nil_cell);
        read_vector(lua_state, &value, message)
    };
    let number = |index: usize, message: &str| -> Result<f64, usize> {
        let value = argument(index).unwrap_or_else(support::nil_cell);
        check_number(lua_state, &value, message)
    };
    let optional = |index: usize, default: f64| -> Result<f64, usize> {
        optional_number(lua_state, argument(index).as_ref(), default)
    };
    let color = |index: usize| { let value = argument(index); read_color(lua_state, value.as_ref()); };
    match kind {
        PRIMITIVE_LINE => {
            vector(1, "Line: invalid Vector2 arguments")?;
            vector(2, "Line: invalid Vector2 arguments")?;
            color(3);
            optional(4, 1.0)?;
        }
        PRIMITIVE_CIRCLE => {
            vector(1, "Circle: invalid Vector2 position")?;
            number(2, "Circle: radius must be a number")?;
            color(3);
            optional(4, 1.0)?;
            optional(5, 24.0)?;
        }
        PRIMITIVE_FILLED_CIRCLE => {
            vector(1, "FilledCircle: invalid Vector2 position")?;
            number(2, "FilledCircle: radius must be a number")?;
            color(3);
            optional(4, 24.0)?;
        }
        PRIMITIVE_TRIANGLE => {
            vector(1, "Triangle: invalid Vector2 arguments")?;
            vector(2, "Triangle: invalid Vector2 arguments")?;
            vector(3, "Triangle: invalid Vector2 arguments")?;
            color(4);
            optional(5, 1.0)?;
        }
        PRIMITIVE_FILLED_TRIANGLE => {
            vector(1, "FilledTriangle: invalid Vector2 arguments")?;
            vector(2, "FilledTriangle: invalid Vector2 arguments")?;
            vector(3, "FilledTriangle: invalid Vector2 arguments")?;
            color(4);
        }
        PRIMITIVE_RECTANGLE => {
            vector(1, "Rectangle: invalid Vector2 arguments")?;
            vector(2, "Rectangle: invalid Vector2 arguments")?;
            color(3);
            optional(4, 1.0)?;
            optional(5, 0.0)?;
        }
        PRIMITIVE_FILLED_RECTANGLE => {
            vector(1, "FilledRectangle: invalid Vector2 arguments")?;
            vector(2, "FilledRectangle: invalid Vector2 arguments")?;
            color(3);
            optional(4, 0.0)?;
        }
        PRIMITIVE_QUAD => {
            vector(1, "Quad: invalid Vector2 arguments")?;
            vector(2, "Quad: invalid Vector2 arguments")?;
            vector(3, "Quad: invalid Vector2 arguments")?;
            vector(4, "Quad: invalid Vector2 arguments")?;
            color(5);
            optional(6, 1.0)?;
        }
        PRIMITIVE_FILLED_QUAD => {
            vector(1, "FilledQuad: invalid Vector2 arguments")?;
            vector(2, "FilledQuad: invalid Vector2 arguments")?;
            vector(3, "FilledQuad: invalid Vector2 arguments")?;
            vector(4, "FilledQuad: invalid Vector2 arguments")?;
            color(5);
        }
        PRIMITIVE_TEXT => {
            vector(1, "DrawingText: invalid Vector2 position")?;
            let text = argument(2).unwrap_or_else(support::nil_cell);
            check_text(lua_state, &text)?;
            color(3);
            optional(4, 14.0)?;
        }
        PRIMITIVE_OUTLINED_TEXT => {
            vector(1, "DrawingText: invalid Vector2 position")?;
            let text = argument(2).unwrap_or_else(support::nil_cell);
            check_text(lua_state, &text)?;
            color(3);
            color(4);
            optional(5, 14.0)?;
        }
        _ => {}
    }
    Ok(0)
}

fn pack_arguments(lua_state: usize, first: usize) -> Option<usize> {
    let count = support::argument_count(lua_state)?;
    if count > MAX_GEOMETRY_ARGUMENTS { return None; }
    let kept = count.saturating_sub(first.saturating_sub(1));
    let table = support::create_table(lua_state, kept as i32, 0)?;
    for index in first..=count {
        let cell = support::argument_cell(lua_state, index)?;
        support::set_table_value(lua_state, &support::table_cell(table),
            &support::number_cell((index - first + 1) as f64), &cell);
    }
    Some(table)
}

// ---------------------------------------------------------------------------
// Natives
// ---------------------------------------------------------------------------

unsafe extern "sysv64" fn frame_native(lua_state: usize) -> i32 {
    support::finish(run_frame(lua_state))
}
unsafe extern "sysv64" fn disconnect_native(lua_state: usize) -> i32 {
    support::finish(returned_disconnect(lua_state))
}
unsafe extern "sysv64" fn connect_native(lua_state: usize) -> i32 {
    support::finish(connect(lua_state))
}
unsafe extern "sysv64" fn handle_disconnect_native(lua_state: usize) -> i32 {
    support::finish(disconnect(lua_state))
}
unsafe extern "sysv64" fn clear_native(lua_state: usize) -> i32 {
    support::finish(clear(lua_state))
}
unsafe extern "sysv64" fn get_paint_native(lua_state: usize) -> i32 {
    support::finish(get_paint(lua_state))
}
unsafe extern "sysv64" fn primitive_native(lua_state: usize) -> i32 {
    let Some(closure) = support::current_closure(lua_state) else { return 0; };
    let kind = support::upvalue(closure, 1).as_ref().and_then(number_value).unwrap_or(0.0);
    support::finish(primitive(lua_state, kind))
}

pub fn register() -> Result<(), String> {
    let snapshot = guest::exec::ready_snapshot()?;
    support::install(snapshot.image_base, snapshot.lua_state)?;
    let lua_state = snapshot.lua_state;
    let top = guest::memory::read_ptr(lua_state + guest::layout::LS_TOP)
        .ok_or("paint stack is unavailable")?;
    let callbacks = support::create_table(lua_state, 0, MAX_PAINT_CONNECTIONS as i32)
        .ok_or("paint callback table is unavailable")?;
    let handle_data = support::create_weak_table(lua_state, "k")
        .ok_or("paint handle table is unavailable")?;
    let methods = support::create_table(lua_state, 0, 3)
        .ok_or("paint method table is unavailable")?;
    let metatable = support::create_table(lua_state, 0, 3)
        .ok_or("paint metatable is unavailable")?;
    for (slot, cell) in [(&CALLBACKS, callbacks), (&HANDLE_DATA, handle_data),
        (&METHODS, methods), (&HANDLE_METATABLE, metatable)] {
        let _ = support::push_cell(lua_state, &support::table_cell(cell));
        if !support::root(lua_state, &support::table_cell(cell)) {
            return Err("paint table could not be rooted".into());
        }
        pop_cells(lua_state, 1);
        slot.store(cell, Ordering::Release);
    }
    let mut callbacks_native = support::Callbacks::new()
        .ok_or("paint thunk is unavailable")?;
    let frame_thunk = callbacks_native.thunk(frame_native).ok_or("paint frame thunk is unavailable")?;
    FRAME_THUNK.store(frame_thunk, Ordering::Release);
    let disconnect_thunk = callbacks_native.thunk(disconnect_native)
        .ok_or("paint disconnect thunk is unavailable")?;
    DISCONNECT_THUNK.store(disconnect_thunk, Ordering::Release);
    let _ = support::set_field_value(lua_state, methods, "Connect",
        &support::function_cell(support::push_closure(lua_state, callbacks_native.thunk(connect_native)
            .ok_or("paint connect thunk is unavailable")?, c"paint connect", &[])
            .ok_or("paint connect closure is unavailable")?));
    pop_cells(lua_state, 1);
    let _ = support::set_field_value(lua_state, methods, "Disconnect",
        &support::function_cell(support::push_closure(lua_state, callbacks_native.thunk(handle_disconnect_native)
            .ok_or("paint disconnect method thunk is unavailable")?, c"paint disconnect method", &[])
            .ok_or("paint disconnect method is unavailable")?));
    pop_cells(lua_state, 1);
    let _ = support::set_field_value(lua_state, methods, "Clear",
        &support::function_cell(support::push_closure(lua_state, callbacks_native.thunk(clear_native)
            .ok_or("paint clear thunk is unavailable")?, c"paint clear", &[])
            .ok_or("paint clear closure is unavailable")?));
    pop_cells(lua_state, 1);
    let _ = support::set_field_value(lua_state, metatable, "__index", &support::table_cell(methods));
    let _ = support::set_field_value(lua_state, metatable, "__type",
        &text_cell(lua_state, "PaintHandle").unwrap_or_else(support::nil_cell));
    pop_cells(lua_state, 1);
    let _ = support::set_field_value(lua_state, metatable, "__metatable",
        &text_cell(lua_state, "The metatable is locked").unwrap_or_else(support::nil_cell));
    pop_cells(lua_state, 1);

    let drawing = support::create_table(lua_state, 0, 8)
        .ok_or("DrawingImmediate table is unavailable")?;
    let _ = support::set_field_value(lua_state, drawing, "GetPaint",
        &support::function_cell(support::push_closure(lua_state, callbacks_native.thunk(get_paint_native)
            .ok_or("paint get thunk is unavailable")?, c"DrawingImmediate.GetPaint", &[])
            .ok_or("DrawingImmediate.GetPaint is unavailable")?));
    pop_cells(lua_state, 1);
    let primitive_thunk = callbacks_native.thunk(primitive_native)
        .ok_or("paint primitive thunk is unavailable")?;
    for (name, kind) in [("Line", PRIMITIVE_LINE), ("Circle", PRIMITIVE_CIRCLE),
        ("FilledCircle", PRIMITIVE_FILLED_CIRCLE), ("Triangle", PRIMITIVE_TRIANGLE),
        ("FilledTriangle", PRIMITIVE_FILLED_TRIANGLE), ("Rectangle", PRIMITIVE_RECTANGLE),
        ("FilledRectangle", PRIMITIVE_FILLED_RECTANGLE), ("Quad", PRIMITIVE_QUAD),
        ("FilledQuad", PRIMITIVE_FILLED_QUAD), ("Text", PRIMITIVE_TEXT),
        ("OutlinedText", PRIMITIVE_OUTLINED_TEXT)] {
        let Some(closure) = support::push_closure(lua_state, primitive_thunk,
            c"DrawingImmediate primitive", &[support::number_cell(kind)]) else { continue; };
        let _ = support::set_field_value(lua_state, drawing, name, &support::function_cell(closure));
        pop_cells(lua_state, 1);
    }
    let Some(fonts) = support::create_table(lua_state, 0, 5) else { return Err("DrawingImmediate.Fonts is unavailable".into()); };
    for (name, value) in [("Default", 0.0), ("SansSerif", 1.0), ("Monospace", 2.0),
        ("UI", 3.0), ("Code", 4.0)] {
        let _ = support::set_field_value(lua_state, fonts, name, &support::number_cell(value));
    }
    let _ = support::set_field_value(lua_state, drawing, "Fonts", &support::table_cell(fonts));
    pop_cells(lua_state, 1);
    if !support::publish_value(lua_state, "DrawingImmediate", &support::table_cell(drawing)) {
        return Err("DrawingImmediate could not be published".into());
    }
    let _ = guest::memory::write_ptr(lua_state + guest::layout::LS_TOP, top);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paint_order_sorts_by_z_then_id() {
        let mut records: Vec<(f64, f64)> = vec![(2.0, 5.0), (1.0, 9.0), (1.0, 2.0), (0.0, 7.0)];
        records.sort_by(|left, right| left.0.total_cmp(&right.0)
            .then(left.1.total_cmp(&right.1)));
        assert_eq!(records, vec![(0.0, 7.0), (1.0, 2.0), (1.0, 9.0), (2.0, 5.0)]);
    }

    #[test]
    fn paint_depth_guard_unwinds() {
        assert_eq!(paint_depth(), 0);
        {
            let _guard = DepthGuard::enter();
            assert_eq!(paint_depth(), 1);
        }
        assert_eq!(paint_depth(), 0);
    }
}
