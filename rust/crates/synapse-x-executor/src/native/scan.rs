//! Shared machinery for the script-enumeration native family.
//!
//! The public functions of the family (`filtergc`, `getscripts`,
//! `getinstances`, the instance cache helpers, `cloneref`, ...) are driven by
//! resumable jobs. A job runs a bounded batch, then yields through the native
//! continuation when its scan budget expires; the continuation re-enters the
//! job on resume. Scan state (budget counters, visited objects, the current
//! script environment) lives in Rust, never in Lua.

use std::arch::asm;
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use guest::layout::{LS_TOP, TAG_BOOLEAN, TAG_FUNCTION, TAG_NIL, TAG_NUMBER, TAG_STRING,
    TAG_TABLE, TAG_THREAD, TVALUE_STRIDE};
use guest::memory::{plausible_ptr, read_f32, read_ptr, read_raw, read_u8, read_u32,
    write_ptr, write_raw};

use crate::native::support;

pub(crate) type Cell = [u8; TVALUE_STRIDE];

pub(crate) const TAG_LIGHTUSERDATA: u32 = 2;
pub(crate) const TAG_VECTOR: u32 = 4;
pub(crate) const TAG_USERDATA: u32 = 8;
pub(crate) const TAG_BUFFER: u32 = 10;
pub(crate) const MAX_TEXT_BYTES: usize = 1024 * 1024;
pub(crate) const MAX_TABLE_ENTRIES: usize = 1 << 24;
pub(crate) const MAX_NODE_BITS: usize = 24;

pub(crate) struct FsRestore(usize);
impl FsRestore {
    pub(crate) fn new() -> Self {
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

// ---------------------------------------------------------------------------
// TValue helpers
// ---------------------------------------------------------------------------

pub(crate) fn cell_tag(cell: &Cell) -> u32 { support::cell_tag(cell) }
pub(crate) fn cell_address(cell: &Cell) -> usize { support::cell_address(cell) }

pub(crate) fn type_name(cell: &Cell) -> &'static str {
    match cell_tag(cell) {
        TAG_NIL => "nil",
        TAG_BOOLEAN => "boolean",
        TAG_LIGHTUSERDATA => "userdata",
        TAG_NUMBER => "number",
        TAG_VECTOR => "vector",
        TAG_STRING => "string",
        TAG_TABLE => "table",
        TAG_FUNCTION => "function",
        TAG_USERDATA => "userdata",
        TAG_THREAD => "thread",
        TAG_BUFFER => "buffer",
        _ => "nil",
    }
}

pub(crate) fn is_nil(cell: &Cell) -> bool { cell_tag(cell) == TAG_NIL }

pub(crate) fn truthy(cell: &Cell) -> bool {
    let tag = cell_tag(cell);
    tag != TAG_NIL && !(tag == TAG_BOOLEAN && cell[0] == 0)
}

pub(crate) fn number_of(cell: &Cell) -> Option<f64> {
    if cell_tag(cell) != TAG_NUMBER { return None; }
    Some(f64::from_bits(u64::from_le_bytes(cell[..8].try_into().ok()?)))
}

pub(crate) fn boolean_of(cell: &Cell) -> Option<bool> {
    (cell_tag(cell) == TAG_BOOLEAN).then(|| cell[0] != 0)
}

pub(crate) fn string_bytes(cell: &Cell) -> Option<Vec<u8>> {
    if cell_tag(cell) != TAG_STRING { return None; }
    let string = cell_address(cell);
    if !plausible_ptr(string) || read_u8(string + 1) != Some(TAG_STRING as u8) { return None; }
    let length = read_u32(string + guest::layout::TSTRING_LEN)? as usize;
    if length > MAX_TEXT_BYTES { return None; }
    let mut bytes = vec![0u8; length];
    if length > 0 && !read_raw(string + guest::layout::TSTRING_DATA, &mut bytes) { return None; }
    Some(bytes)
}

pub(crate) fn string_text(cell: &Cell) -> Option<String> {
    String::from_utf8(string_bytes(cell)?).ok()
}

pub(crate) fn string_is(cell: &Cell, expected: &str) -> bool {
    string_bytes(cell).is_some_and(|bytes| bytes == expected.as_bytes())
}

/// Lua number equality: `-0` differs from `0`, NaN equals NaN when the bit
/// patterns match (the Lua filtergc compares NaN through a f64 buffer).
pub(crate) fn lua_number_equal(left: f64, right: f64) -> bool {
    if left == right {
        return left != 0.0 || 1.0 / left == 1.0 / right;
    }
    if left.is_nan() && right.is_nan() { return left.to_bits() == right.to_bits(); }
    false
}

fn vector_components(cell: &Cell) -> Option<[f32; 3]> {
    if cell_tag(cell) != TAG_VECTOR { return None; }
    let pointer = cell_address(cell);
    if !plausible_ptr(pointer) { return None; }
    Some([read_f32(pointer)?, read_f32(pointer + 4)?, read_f32(pointer + 8)?])
}

fn vector_equal(left: &Cell, right: &Cell) -> bool {
    let (Some(a), Some(b)) = (vector_components(left), vector_components(right)) else {
        return false;
    };
    (0..3).all(|index| {
        let (x, y) = (a[index] as f64, b[index] as f64);
        if x == y { return x != 0.0 || 1.0 / x == 1.0 / y; }
        x.is_nan() && y.is_nan() && a[index].to_bits() == b[index].to_bits()
    })
}

pub(crate) fn raw_equal(left: &Cell, right: &Cell) -> bool {
    let (a, b) = (cell_tag(left), cell_tag(right));
    if a != b { return false; }
    match a {
        TAG_NUMBER => match (number_of(left), number_of(right)) {
            (Some(x), Some(y)) => x == y,
            _ => false,
        },
        TAG_VECTOR => vector_equal(left, right),
        TAG_NIL => true,
        _ => cell_address(left) == cell_address(right),
    }
}

/// The `equal` used by filtergc: type-aware, bit-exact for NaN, component
/// wise for vectors, rawequal for everything else.
pub(crate) fn filter_equal(left: &Cell, right: &Cell) -> bool {
    let (a, b) = (cell_tag(left), cell_tag(right));
    if a != b { return false; }
    match a {
        TAG_NUMBER => match (number_of(left), number_of(right)) {
            (Some(x), Some(y)) => lua_number_equal(x, y),
            _ => false,
        },
        TAG_VECTOR => vector_equal(left, right),
        _ => raw_equal(left, right),
    }
}

// ---------------------------------------------------------------------------
// Table access
// ---------------------------------------------------------------------------

fn table_header(table: usize) -> Option<(usize, usize, usize, usize)> {
    if !support::is_table_object(table) { return None; }
    let array_count = read_u32(table + support::TABLE_ARRAY_COUNT_OFFSET)? as usize;
    if array_count > MAX_TABLE_ENTRIES { return None; }
    let array = read_ptr(table + support::TABLE_ARRAY_POINTER_OFFSET).unwrap_or(0);
    if array_count > 0 && !plausible_ptr(array) { return None; }
    let lsizenode = read_u8(table + support::TABLE_LSIZENODE_OFFSET)? as usize;
    if lsizenode > MAX_NODE_BITS { return None; }
    let nodes = read_ptr(table + support::TABLE_NODE_OFFSET).unwrap_or(0);
    let node_count = 1usize << lsizenode;
    if node_count > 1 && !plausible_ptr(nodes) { return None; }
    Some((array_count, array, node_count, nodes))
}

fn read_cell(address: usize) -> Option<Cell> {
    let mut cell = [0u8; TVALUE_STRIDE];
    read_raw(address, &mut cell).then_some(cell)
}

fn array_slot(array: usize, index: usize) -> Option<usize> {
    array.checked_add(index.checked_sub(1)?.checked_mul(TVALUE_STRIDE)?)
}

fn node_slot(nodes: usize, index: usize) -> Option<usize> {
    nodes.checked_add(index.checked_mul(support::TABLE_NODE_STRIDE)?)
}

/// `next(table, previous)` for a guest table, following Luau's order: the
/// array part in index order, then the hash nodes in storage order.
pub(crate) fn table_next(table: usize, previous: Option<&Cell>) -> Result<Option<(Cell, Cell)>, ()> {
    let (array_count, array, node_count, nodes) = table_header(table).ok_or(())?;
    let mut array_index = 1usize;
    let mut node_index = 0usize;
    if let Some(previous) = previous {
        let mut found = false;
        if let Some(number) = number_of(previous) {
            if number >= 1.0 && number.fract() == 0.0 && number <= array_count as f64 {
                array_index = number as usize + 1;
                found = true;
            }
        }
        if !found {
            for index in 0..node_count {
                let Some(entry) = node_slot(nodes, index) else { return Err(()); };
                let Some(key) = read_cell(entry + 0x10) else { continue; };
                if is_nil(&key) { continue; }
                if raw_equal(&key, previous) {
                    node_index = index + 1;
                    found = true;
                    break;
                }
            }
            if !found { return Err(()); }
        }
    }
    for index in array_index..=array_count {
        let Some(slot) = array_slot(array, index) else { return Err(()); };
        let Some(value) = read_cell(slot) else { return Err(()); };
        if is_nil(&value) { continue; }
        return Ok(Some((support::number_cell(index as f64), value)));
    }
    for index in node_index..node_count {
        let Some(entry) = node_slot(nodes, index) else { return Err(()); };
        let (Some(key), Some(value)) = (read_cell(entry + 0x10), read_cell(entry)) else {
            continue;
        };
        if is_nil(&key) { continue; }
        return Ok(Some((key, value)));
    }
    Ok(None)
}

/// Sequential `next` cursor over a guest table: the array part in order, then
/// the hash nodes in storage order. Constant cost per step.
#[derive(Default)]
pub(crate) struct TableCursor {
    array_index: usize,
    node_index: usize,
}

impl TableCursor {
    pub(crate) fn new() -> Self { Self::default() }

    pub(crate) fn next(&mut self, table: usize) -> Result<Option<(Cell, Cell)>, ()> {
        let (array_count, array, node_count, nodes) = table_header(table).ok_or(())?;
        while self.array_index < array_count {
            let index = self.array_index + 1;
            self.array_index = index;
            let Some(slot) = array_slot(array, index) else { return Err(()); };
            let Some(value) = read_cell(slot) else { return Err(()); };
            if is_nil(&value) { continue; }
            return Ok(Some((support::number_cell(index as f64), value)));
        }
        while self.node_index < node_count {
            let index = self.node_index;
            self.node_index = index + 1;
            let Some(entry) = node_slot(nodes, index) else { return Err(()); };
            let (Some(key), Some(value)) = (read_cell(entry + 0x10), read_cell(entry)) else {
                continue;
            };
            if is_nil(&key) { continue; }
            return Ok(Some((key, value)));
        }
        Ok(None)
    }
}

/// Iterates every live entry once. Returns `Ok(true)` when the whole table was
/// visited, `Ok(false)` when `visit` asked to stop, `Err` on a bad table.
pub(crate) fn each_entry(table: usize,
    mut visit: impl FnMut(&Cell, &Cell) -> bool) -> Result<bool, ()> {
    let (array_count, array, node_count, nodes) = table_header(table).ok_or(())?;
    for index in 1..=array_count {
        let Some(slot) = array_slot(array, index) else { return Err(()); };
        let Some(value) = read_cell(slot) else { return Err(()); };
        if is_nil(&value) { continue; }
        if !visit(&support::number_cell(index as f64), &value) { return Ok(false); }
    }
    for index in 0..node_count {
        let Some(entry) = node_slot(nodes, index) else { return Err(()); };
        let (Some(key), Some(value)) = (read_cell(entry + 0x10), read_cell(entry)) else {
            continue;
        };
        if is_nil(&key) { continue; }
        if !visit(&key, &value) { return Ok(false); }
    }
    Ok(true)
}

fn lookup_string_bytes(table: usize, wanted: &[u8]) -> Option<Cell> {
    let (_, _, node_count, nodes) = table_header(table)?;
    for index in 0..node_count {
        let entry = node_slot(nodes, index)?;
        let key = read_cell(entry + 0x10)?;
        if cell_tag(&key) != TAG_STRING { continue; }
        let bytes = string_bytes(&key)?;
        if bytes != wanted { continue; }
        return read_cell(entry);
    }
    None
}

/// `rawget(table, key)` for every key type the family can meet.
pub(crate) fn raw_get(table: usize, key: &Cell) -> Option<Cell> {
    match cell_tag(key) {
        TAG_NUMBER => {
            let number = number_of(key)?;
            if number < 1.0 || number.fract() != 0.0 || number > u32::MAX as f64 {
                return None;
            }
            support::lookup_number_field(table, number as usize)
                .map(|(value, tag)| support::cell_from(value, tag))
        }
        TAG_STRING => lookup_string_bytes(table, &string_bytes(key)?),
        tag => support::lookup_object_field(table, cell_address(key), tag)
            .map(|(value, tag)| support::cell_from(value, tag)),
    }
}

/// `rawget(table, bytes)` without materializing a Lua string for the key.
pub(crate) fn raw_get_string(table: usize, key: &[u8]) -> Option<Cell> {
    lookup_string_bytes(table, key)
}

/// Values of the array part in `ipairs` order (stops at the first nil).
pub(crate) fn array_items(table: usize) -> Vec<Cell> {
    let mut items = Vec::new();
    let Some((array_count, array, _, _)) = table_header(table) else { return items; };
    for index in 1..=array_count {
        let Some(slot) = array_slot(array, index) else { break; };
        let Some(value) = read_cell(slot) else { break; };
        if is_nil(&value) { break; }
        items.push(value);
    }
    items
}

pub(crate) fn set_array_entry(lua_state: usize, table: &Cell, index: usize, value: &Cell) -> bool {
    if cell_tag(table) != TAG_TABLE { return false; }
    let table = cell_address(table);
    support::set_table_value(lua_state, &support::table_cell(table),
        &support::number_cell(index as f64), value)
}

/// Builds a dense sequence table and returns its cell. The table is left on
/// the stack top by `create_table`, so the caller can root it.
pub(crate) fn build_sequence(lua_state: usize, values: &[Cell]) -> Option<Cell> {
    if values.len() >= i32::MAX as usize { return None; }
    let table = support::create_table(lua_state, values.len() as i32, 0)?;
    let table_cell = support::table_cell(table);
    for (index, value) in values.iter().enumerate() {
        if !set_array_entry(lua_state, &table_cell, index + 1, value) { return None; }
    }
    Some(table_cell)
}

// ---------------------------------------------------------------------------
// Calls into the guest
// ---------------------------------------------------------------------------

pub(crate) fn global_table(lua_state: usize, name: &str) -> Option<usize> {
    support::global_table(lua_state, name)
}

pub(crate) fn call_global(lua_state: usize, name: &str, arguments: &[Cell])
    -> Result<usize, usize> {
    let function = support::global_function(lua_state, name).ok_or(0usize)?;
    support::call_lua(lua_state, function, arguments)
}

pub(crate) fn call_function(lua_state: usize, function: usize, arguments: &[Cell])
    -> Result<usize, usize> {
    support::call_lua(lua_state, function, arguments)
}

/// `pcall(function, ...)` through the real pcall, so error values and yields
/// behave exactly as they do in Lua.
pub(crate) fn pcall_value(lua_state: usize, function: &Cell,
    arguments: &[Cell]) -> Option<Vec<Cell>> {
    let pcall = support::global_function(lua_state, "pcall")?;
    let mut call_arguments = Vec::with_capacity(arguments.len() + 1);
    call_arguments.push(*function);
    call_arguments.extend_from_slice(arguments);
    let count = support::call_lua(lua_state, pcall, &call_arguments).ok()?;
    (0..count).map(|index| support::result_cell(lua_state, index)).collect()
}

pub(crate) fn pcall_function(lua_state: usize, function: usize,
    arguments: &[Cell]) -> Option<Vec<Cell>> {
    pcall_value(lua_state, &support::function_cell(function), arguments)
}

pub(crate) fn pcall_global(lua_state: usize, name: &str,
    arguments: &[Cell]) -> Option<Vec<Cell>> {
    let function = support::global_function(lua_state, name)?;
    pcall_function(lua_state, function, arguments)
}

pub(crate) fn tostring(lua_state: usize, cell: &Cell) -> String {
    match call_global(lua_state, "tostring", &[*cell]) {
        Ok(count) if count >= 1 => support::result_cell(lua_state, 0)
            .and_then(|value| string_text(&value))
            .unwrap_or_else(|| format!("<{}>", type_name(cell))),
        _ => format!("<{}>", type_name(cell)),
    }
}

// ---------------------------------------------------------------------------
// Scan budget
// ---------------------------------------------------------------------------

pub(crate) fn scan_parameters(expected: Option<usize>) -> (usize, Duration) {
    let large = expected.is_some_and(|count| count >= 4096);
    if large {
        (512, Duration::from_millis(8))
    } else {
        (64, Duration::from_millis(2))
    }
}

/// Cooperative-yield counter. `tick` returns true when the caller should yield;
/// the deadline restarts on the next tick after the resume.
pub(crate) struct Budget {
    batch: usize,
    slice: Duration,
    count: usize,
    deadline: Instant,
    pending_reset: bool,
    enabled: bool,
}

impl Budget {
    pub(crate) fn new(lua_state: usize, expected: Option<usize>) -> Self {
        let (batch, slice) = scan_parameters(expected);
        Self::with_parameters(lua_state, batch, slice)
    }

    pub(crate) fn fixed(lua_state: usize, batch: usize, slice: Duration) -> Self {
        Self::with_parameters(lua_state, batch, slice)
    }

    fn with_parameters(lua_state: usize, batch: usize, slice: Duration) -> Self {
        Self {
            batch: batch.max(1),
            slice,
            count: 0,
            deadline: Instant::now() + slice,
            pending_reset: false,
            enabled: can_yield(lua_state),
        }
    }

    pub(crate) fn enabled(&self) -> bool { self.enabled }

    pub(crate) fn tick(&mut self) -> bool {
        if !self.enabled { return false; }
        if self.pending_reset {
            self.pending_reset = false;
            self.deadline = Instant::now() + self.slice;
        }
        self.count += 1;
        if self.count < self.batch { return false; }
        self.count = 0;
        if Instant::now() < self.deadline { return false; }
        self.pending_reset = true;
        true
    }
}

fn can_yield(lua_state: usize) -> bool {
    // A native with a continuation can yield even while
    // `coroutine.isyieldable()` reports false (it only counts C calls), so the
    // budget is armed whenever the scheduler's wait exists; a wait that the
    // current context refuses is caught by the driver and the scan continues.
    let Some(task) = global_table(lua_state, "task") else { return false; };
    support::table_field_function(task, "wait").is_some()
}

// ---------------------------------------------------------------------------
// Rooting
// ---------------------------------------------------------------------------

/// Keeps Lua values alive for the lifetime of a job. The executor keepalive
/// table is reachable from the globals, so values stored there survive yields.
pub(crate) struct Roots {
    lua_state: usize,
    keys: Vec<u64>,
}

impl Roots {
    pub(crate) fn new(lua_state: usize) -> Self { Self { lua_state, keys: Vec::new() } }

    pub(crate) fn root(&mut self, cell: &Cell) -> Option<u64> {
        let key = support::keep(self.lua_state, cell)?;
        self.keys.push(key);
        Some(key)
    }

    pub(crate) fn release_all(&mut self) {
        for key in self.keys.drain(..) { support::release(self.lua_state, key); }
    }
}

impl Drop for Roots {
    fn drop(&mut self) { self.release_all(); }
}

// ---------------------------------------------------------------------------
// Resumable jobs
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Outcome {
    /// The job made progress and wants another turn without yielding.
    #[allow(dead_code)]
    Continue,
    /// The scan budget expired; the driver yields, then the job continues.
    Wait,
    /// The job finished; the C function returns this result count.
    Done(i32),
    /// The job failed; the C function returns this code.
    Error(i32),
}

pub(crate) trait ScanJob: Send {
    fn advance(&mut self, lua_state: usize) -> Outcome;
}

type Session = Box<dyn ScanJob>;

fn sessions() -> &'static Mutex<HashMap<usize, Vec<Session>>> {
    static SESSIONS: OnceLock<Mutex<HashMap<usize, Vec<Session>>>> = OnceLock::new();
    SESSIONS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn take(lua_state: usize) -> Option<Session> {
    let mut map = sessions().lock().unwrap_or_else(|poison| poison.into_inner());
    let stack = map.get_mut(&lua_state)?;
    let job = stack.pop();
    if stack.is_empty() { map.remove(&lua_state); }
    job
}

fn put(lua_state: usize, job: Session) {
    let mut map = sessions().lock().unwrap_or_else(|poison| poison.into_inner());
    map.entry(lua_state).or_default().push(job);
}

fn drop_session(lua_state: usize) {
    let mut map = sessions().lock().unwrap_or_else(|poison| poison.into_inner());
    map.remove(&lua_state);
}

pub(crate) fn run(lua_state: usize, job: impl ScanJob + 'static) -> i32 {
    put(lua_state, Box::new(job));
    drive(lua_state)
}

fn drive(lua_state: usize) -> i32 {
    drive_with(lua_state, |lua_state| {
        let wait = support::global_table(lua_state, "task")
            .and_then(|task| support::table_field_function(task, "wait"));
        let Some(wait) = wait else { return Ok(()); };
        // A continuation makes the yield legal, but some call contexts still
        // refuse it; catching the error keeps the scan running instead of
        // failing it. Yields must still propagate so the VM can resume the
        // job through scan_continue.
        let Some(pcall) = support::global_function(lua_state, "pcall") else {
            return Ok(());
        };
        match support::call_lua(lua_state, pcall, &[support::function_cell(wait)]) {
            Ok(_) => Ok(()),
            Err(address) if address == usize::MAX => Err(usize::MAX),
            Err(_) => Ok(()),
        }
    })
}

/// Runs a job to completion, yielding through `wait` whenever the job asks
/// for it. Split out so the resume bookkeeping is testable without a guest.
fn drive_with(lua_state: usize, mut wait: impl FnMut(usize) -> Result<(), usize>) -> i32 {
    loop {
        let Some(mut job) = take(lua_state) else { return 0; };
        match job.advance(lua_state) {
            Outcome::Continue => put(lua_state, job),
            Outcome::Wait => {
                put(lua_state, job);
                match wait(lua_state) {
                    Ok(()) => {}
                    // A yield keeps the pending job; scan_continue resumes it.
                    Err(address) if address == usize::MAX => return -1,
                    Err(address) => {
                        drop_session(lua_state);
                        return finish(address);
                    }
                }
            }
            Outcome::Done(count) => return count,
            Outcome::Error(code) => return code,
        }
    }
}

pub(crate) fn finish(address: usize) -> i32 {
    if address == usize::MAX { -1 } else { support::ERROR_SENTINEL }
}

pub(crate) fn error_result(lua_state: usize, message: &str) -> i32 {
    support::fail(lua_state, message)
}

static SCAN_CONTINUATION: AtomicUsize = AtomicUsize::new(0);

unsafe extern "sysv64" fn scan_continue(lua_state: usize, status: i32) -> i32 {
    let _fs = FsRestore::new();
    let synchronous = crate::native::newcclosure::synchronous_call_active();
    if status != 0 {
        // A nested helper call failed while a scan job is still on the Rust
        // stack; hand the error back to that helper without dropping the job.
        if synchronous { return -2; }
        drop_session(lua_state);
        return -3;
    }
    if synchronous {
        // lua_pcallyieldable also runs this continuation when a nested call
        // finishes synchronously. Report its results instead of re-entering
        // the scheduler while the outer advance() is still active.
        return crate::native::newcclosure::completed_result_count(lua_state);
    }
    match drive(lua_state) {
        // The continuation thunk only understands -3 as "throw"; the error
        // object pushed by the failed nested call is on top of the stack.
        support::ERROR_SENTINEL => -3,
        count => count,
    }
}

/// Emits the family continuation into `page`; all resumable scan closures
/// share it. MUST be called after the newcclosure bridge is registered.
pub(crate) fn install_continuation(page: &mut guest::abi::ThunkPage) -> Result<usize, String> {
    let error_target = crate::native::newcclosure::runtime_error_address();
    if error_target == 0 { return Err("scan error target is unavailable".into()); }
    let continuation = page.yieldable_continuation(scan_continue as *const () as usize,
        error_target).ok_or("scan continuation could not be emitted")?;
    SCAN_CONTINUATION.store(continuation, Ordering::Release);
    Ok(continuation)
}

pub(crate) fn continuation() -> usize { SCAN_CONTINUATION.load(Ordering::Acquire) }

/// Pushes a C closure over `upvalues` with an explicit continuation.
pub(crate) fn push_native(lua_state: usize, callback: usize,
    name: &std::ffi::CStr, upvalues: &[Cell], continuation: usize) -> Option<usize> {
    let image = support::image();
    if image == 0 || continuation == 0 { return None; }
    let callback: unsafe extern "sysv64" fn(usize) -> i32 = unsafe { std::mem::transmute(callback) };
    let slot = read_ptr(lua_state + guest::layout::LS_TOP).filter(|&p| plausible_ptr(p))?;
    let last = read_ptr(lua_state + guest::layout::LS_STACK_LAST)?;
    let mut top = slot;
    for cell in upvalues {
        if top.checked_add(TVALUE_STRIDE).is_none_or(|next| next > last) { return None; }
        if !write_raw(top, cell) || !write_ptr(lua_state + LS_TOP, top + TVALUE_STRIDE) {
            return None;
        }
        top += TVALUE_STRIDE;
    }
    guest::exec::with_guest_fs(|| unsafe {
        let push: unsafe extern "sysv64" fn(usize,
            unsafe extern "sysv64" fn(usize) -> i32, *const std::ffi::c_char, i32, usize) =
            std::mem::transmute(image + support::PUSH_CCLOSURE_RVA);
        push(lua_state, callback, name.as_ptr(), upvalues.len() as i32, continuation);
    });
    read_ptr(slot).filter(|&p| plausible_ptr(p))
}

pub(crate) fn publish_native(lua_state: usize, name: &str,
    callback: usize, continuation: usize) -> Result<(), String> {
    let cname = std::ffi::CString::new(name).map_err(|_| "native name contains a NUL".to_string())?;
    push_native(lua_state, callback, &cname, &[], continuation)
        .ok_or_else(|| format!("could not push native {name}"))?;
    let set: unsafe extern "sysv64" fn(usize, i32, *const std::ffi::c_char) = unsafe {
        std::mem::transmute(support::image() + support::SET_FIELD_RVA)
    };
    guest::exec::with_guest_fs(|| unsafe {
        set(lua_state, support::LUA_GLOBALSINDEX, cname.as_ptr());
    });
    Ok(())
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn cell(tag: u32, address: u64) -> Cell {
        let mut cell = [0u8; TVALUE_STRIDE];
        cell[..8].copy_from_slice(&address.to_le_bytes());
        cell[12..16].copy_from_slice(&tag.to_le_bytes());
        cell
    }

    #[test]
    fn scan_parameters_switch_on_the_expected_count() {
        assert_eq!(scan_parameters(None), (64, Duration::from_millis(2)));
        assert_eq!(scan_parameters(Some(4095)), (64, Duration::from_millis(2)));
        assert_eq!(scan_parameters(Some(4096)), (512, Duration::from_millis(8)));
        assert_eq!(scan_parameters(Some(1_000_000)), (512, Duration::from_millis(8)));
    }

    #[test]
    fn numbers_compare_like_lua() {
        assert!(lua_number_equal(1.0, 1.0));
        assert!(lua_number_equal(0.0, 0.0));
        assert!(!lua_number_equal(0.0, -0.0));
        assert!(!lua_number_equal(-0.0, 0.0));
        assert!(lua_number_equal(-0.0, -0.0));
        assert!(!lua_number_equal(1.0, f64::NAN));
        // Lua compares NaNs bit-exactly through a f64 buffer, so equal
        // payloads are "equal" and different payloads are not.
        assert!(lua_number_equal(f64::from_bits(0x7ff8_0000_0000_0001),
            f64::from_bits(0x7ff8_0000_0000_0001)));
        assert!(!lua_number_equal(f64::from_bits(0x7ff8_0000_0000_0001),
            f64::from_bits(0x7ff8_0000_0000_0002)));
    }

    #[test]
    fn tags_map_to_lua_type_names() {
        assert_eq!(type_name(&cell(TAG_NIL, 0)), "nil");
        assert_eq!(type_name(&cell(TAG_BOOLEAN, 1)), "boolean");
        assert_eq!(type_name(&cell(TAG_LIGHTUSERDATA, 0x1000)), "userdata");
        assert_eq!(type_name(&cell(TAG_NUMBER, 0)), "number");
        assert_eq!(type_name(&cell(TAG_VECTOR, 0x1000)), "vector");
        assert_eq!(type_name(&cell(TAG_STRING, 0x1000)), "string");
        assert_eq!(type_name(&cell(TAG_TABLE, 0x1000)), "table");
        assert_eq!(type_name(&cell(TAG_FUNCTION, 0x1000)), "function");
        assert_eq!(type_name(&cell(TAG_USERDATA, 0x1000)), "userdata");
        assert_eq!(type_name(&cell(TAG_THREAD, 0x1000)), "thread");
        assert_eq!(type_name(&cell(TAG_BUFFER, 0x1000)), "buffer");
        // Tags carry variant bits in the high nibble; only the low nibble is
        // the base type, and an unknown base reads as nil.
        assert_eq!(type_name(&cell(11, 0x1000)), "nil");
        assert_eq!(type_name(&cell(0x13, 0x1000)), "number");
    }

    #[test]
    fn raw_equality_matches_lua() {
        assert!(raw_equal(&cell(TAG_USERDATA, 10), &cell(TAG_USERDATA, 10)));
        assert!(!raw_equal(&cell(TAG_USERDATA, 10), &cell(TAG_USERDATA, 11)));
        assert!(!raw_equal(&cell(TAG_USERDATA, 10), &cell(TAG_LIGHTUSERDATA, 10)));
        assert!(raw_equal(&cell(TAG_NIL, 0), &cell(TAG_NIL, 0)));
        assert!(raw_equal(&cell(TAG_BOOLEAN, 1), &cell(TAG_BOOLEAN, 1)));
        assert!(!raw_equal(&cell(TAG_BOOLEAN, 0), &cell(TAG_BOOLEAN, 1)));
    }

    #[test]
    fn filter_equality_is_stricter_than_number_equality() {
        let zero = support::number_cell(0.0);
        let negative_zero = support::number_cell(-0.0);
        assert!(!filter_equal(&zero, &negative_zero));
        let nan = support::number_cell(f64::NAN);
        assert!(filter_equal(&nan, &nan));
        let one = support::number_cell(1.0);
        assert!(filter_equal(&one, &support::number_cell(1.0)));
    }

    #[test]
    fn truthiness_matches_lua() {
        assert!(!truthy(&cell(TAG_NIL, 0)));
        assert!(!truthy(&cell(TAG_BOOLEAN, 0)));
        assert!(truthy(&cell(TAG_BOOLEAN, 1)));
        assert!(truthy(&cell(TAG_NUMBER, 0)));
        assert!(truthy(&cell(TAG_STRING, 0x1000)));
    }

    struct CountingJob { waits: usize, remaining: usize }
    impl ScanJob for CountingJob {
        fn advance(&mut self, _lua_state: usize) -> Outcome {
            self.waits += 1;
            if self.remaining == 0 { return Outcome::Done(7); }
            self.remaining -= 1;
            Outcome::Wait
        }
    }

    #[test]
    fn a_waiting_job_is_resumed_until_it_finishes() {
        let lua_state = 0x5ca11;
        let mut waits = 0;
        let count = drive_with(lua_state, |_| { waits += 1; Ok(()) });
        // No job installed: an empty drive is a no-op.
        assert_eq!(count, 0);
        assert_eq!(waits, 0);

        put(lua_state, Box::new(CountingJob { waits: 0, remaining: 3 }));
        let count = drive_with(lua_state, |_| { waits += 1; Ok(()) });
        assert_eq!(count, 7);
        assert_eq!(waits, 3);
        // The finished job is gone from the session map.
        assert!(take(lua_state).is_none());
    }

    #[test]
    fn a_yield_keeps_the_pending_job_for_resume() {
        let lua_state = 0x5ca13;
        put(lua_state, Box::new(CountingJob { waits: 0, remaining: 1 }));
        let code = drive_with(lua_state, |_| Err(usize::MAX));
        assert_eq!(code, -1);
        // The job stays queued so scan_continue can resume it after the yield.
        let count = drive_with(lua_state, |_| Ok(()));
        assert_eq!(count, 7);
        assert!(take(lua_state).is_none());
    }

    #[test]
    fn a_failed_wait_drops_the_session() {
        let lua_state = 0x5ca12;
        put(lua_state, Box::new(CountingJob { waits: 0, remaining: 3 }));
        let code = drive_with(lua_state, |_| Err(0x5ca12));
        assert_eq!(code, support::ERROR_SENTINEL);
        assert!(take(lua_state).is_none());
    }
}
