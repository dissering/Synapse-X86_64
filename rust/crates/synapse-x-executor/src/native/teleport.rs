                                                                     
   
                                                                             
                                                                            
                                                              

use std::arch::asm;
use std::collections::VecDeque;
use std::ffi::c_char;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use guest::layout::{LS_TOP, TVALUE_STRIDE};
use guest::memory::{read_ptr, write_ptr, write_raw};

use crate::{communication::pipe, logging::trace, native::fs};

const PUSH_CCLOSURE_RVA: usize = 0x236_554f;
const SET_FIELD_RVA: usize = 0x236_4694;
const LUA_GLOBALSINDEX: i32 = -10002;
const MAX_SOURCES: usize = 64;
// The queue carries executable source too: keep its aggregate bound at one
// full script so many queued entries cannot multiply the cap.
const MAX_TOTAL_BYTES: usize = crate::MAX_SCRIPT_BYTES;
const POLL_INTERVAL: Duration = Duration::from_millis(250);


struct QueuedSource {
    id: u64,
    generation: u64,
    source: String,
}

static QUEUE: Mutex<VecDeque<QueuedSource>> = Mutex::new(VecDeque::new());
static NEXT_ID: AtomicU64 = AtomicU64::new(1);
static WATCHER_STARTED: AtomicBool = AtomicBool::new(false);
static STOPPED: AtomicBool = AtomicBool::new(false);

struct FsRestore(usize);
impl FsRestore {
    fn new() -> Self {
        let mut base;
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

fn push_cell(lua_state: usize, value: bool) -> bool {
    let Some(top) = read_ptr(lua_state + LS_TOP) else { return false; };
    let mut cell = [0u8; TVALUE_STRIDE];
    if value {
        cell[..8].copy_from_slice(&1u64.to_le_bytes());
        cell[12..].copy_from_slice(&1u32.to_le_bytes());
    }
    write_raw(top, &cell) && write_ptr(lua_state + LS_TOP, top + TVALUE_STRIDE)
}

fn push_error(lua_state: usize, reason: &str) -> i32 {
    if !push_cell(lua_state, false) { return 0; }
    if fs::push_bytes(lua_state, reason.as_bytes()) == 1 { 2 } else { 1 }
}

fn queue_source(source: String, generation: u64) -> Result<(), &'static str> {
    if source.is_empty() { return Err("teleport source must not be empty"); }
    if generation == 0 { return Err("current DataModel is unavailable"); }
    if STOPPED.load(Ordering::Acquire) { return Err("executor is stopping"); }
    start_watcher()?;
    let mut queue = QUEUE.lock().unwrap_or_else(|p| p.into_inner());
    if queue.len() >= MAX_SOURCES || queue.iter().map(|item| item.source.len()).sum::<usize>()
        .saturating_add(source.len()) > MAX_TOTAL_BYTES {
        return Err("teleport queue capacity exceeded");
    }
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    queue.push_back(QueuedSource { id, generation, source });
    Ok(())
}

fn start_watcher() -> Result<(), &'static str> {
    if WATCHER_STARTED.swap(true, Ordering::AcqRel) { return Ok(()); }
    if std::thread::Builder::new().name("synapse-teleport-queue".into())
        .spawn(watch_teleports).is_err() {
        WATCHER_STARTED.store(false, Ordering::Release);
        return Err("teleport watcher could not start");
    }
    Ok(())
}

fn watch_teleports() {
    let mut last_pending_warn: Option<Instant> = None;
    while !STOPPED.load(Ordering::Acquire) {
        std::thread::sleep(POLL_INTERVAL);
        if STOPPED.load(Ordering::Acquire) { break; }
        let expected = {
            let queue = QUEUE.lock().unwrap_or_else(|p| p.into_inner());
            queue.front().map(|entry| entry.generation)
        };
        let Some(expected) = expected else { continue; };
        let current = guest::exec::poll_session_generation();
        if current == 0 || current <= expected { continue; }
        let next = {
            let queue = QUEUE.lock().unwrap_or_else(|p| p.into_inner());
            queue.front().map(|entry| (entry.id, entry.source.clone()))
        };
        let Some((id, source)) = next else { continue; };
        if STOPPED.load(Ordering::Acquire) { break; }
        let operation_result = {
            let still_queued = {
                let queue = QUEUE.lock().unwrap_or_else(|p| p.into_inner());
                queue.front().is_some_and(|entry| entry.id == id)
            };
            if still_queued { pipe::execute_queued(&source) } else { Ok((true, String::new())) }
        };
        let pending_reason = match operation_result {
            Err(reason) => Some(reason),
            Ok((ok, diagnostic)) => {
                let mut queue = QUEUE.lock().unwrap_or_else(|p| p.into_inner());
                if queue.front().is_some_and(|entry| entry.id == id) { queue.pop_front(); }
                if ok {
                    trace::info(&format!("teleport queued source executed: {diagnostic}"));
                } else {
                    trace::error(&format!("teleport queued source failed: {diagnostic}"));
                }
                None
            }
        };
        if let Some(reason) = pending_reason {
            let now = Instant::now();
            if last_pending_warn.is_none_or(|previous| now.duration_since(previous) >= Duration::from_secs(5)) {
                last_pending_warn = Some(now);
                trace::warn(&format!("teleport queue dispatch pending: {reason}"));
            }
        } else {
            last_pending_warn = None;
        }
    }
    WATCHER_STARTED.store(false, Ordering::Release);
}

unsafe extern "sysv64" fn queue_on_teleport_raw(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let Some(bytes) = fs::bytes_arg(lua_state, 1) else {
        return push_error(lua_state, "queue_on_teleport expects a string");
    };
    let Ok(source) = String::from_utf8(bytes) else {
        return push_error(lua_state, "teleport source is not valid UTF-8");
    };
    let generation = guest::exec::session_generation();
    match queue_source(source, generation) {
        Ok(()) => i32::from(push_cell(lua_state, true)),
        Err(reason) => push_error(lua_state, reason),
    }
}

unsafe extern "sysv64" fn clear_queue_on_teleport_raw(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let current = guest::exec::session_generation();
    QUEUE.lock().unwrap_or_else(|p| p.into_inner())
        .retain(|entry| current != 0 && entry.generation > current);
    i32::from(push_cell(lua_state, true))
}

pub fn register() -> Result<(), String> {
    STOPPED.store(false, Ordering::Release);
    let snapshot = guest::exec::ready_snapshot()?;
    guest::exec::with_guest_fs(|| unsafe {
        let push: unsafe extern "sysv64" fn(usize, unsafe extern "sysv64" fn(usize) -> i32, *const c_char, i32, usize) =
            std::mem::transmute(snapshot.image_base + PUSH_CCLOSURE_RVA);
        let set: unsafe extern "sysv64" fn(usize, i32, *const c_char) =
            std::mem::transmute(snapshot.image_base + SET_FIELD_RVA);
        push(snapshot.lua_state, queue_on_teleport_raw, c"__synx_queue_on_teleport_raw".as_ptr(), 0, 0);
        set(snapshot.lua_state, LUA_GLOBALSINDEX, c"__synx_queue_on_teleport_raw".as_ptr());
        push(snapshot.lua_state, clear_queue_on_teleport_raw,
            c"__synx_clear_queue_on_teleport_raw".as_ptr(), 0, 0);
        set(snapshot.lua_state, LUA_GLOBALSINDEX, c"__synx_clear_queue_on_teleport_raw".as_ptr());
    });
    Ok(())
}

pub fn stop() {
    STOPPED.store(true, Ordering::Release);
    QUEUE.lock().unwrap_or_else(|p| p.into_inner()).clear();
}

            
           
           
                                     
                                                                                                        
     
 

/// Former `-- @wrapper teleport.WRAPPER` block, now owned by this module.
pub(crate) const WRAPPER_SOURCE: &str = r#"local native_queue_on_teleport = __synx_queue_on_teleport_raw
local native_clear_queue_on_teleport = __synx_clear_queue_on_teleport_raw
function queue_on_teleport(source)
    local ok, reason = native_queue_on_teleport(source)
    assert(ok, reason or "queue_on_teleport is unavailable")
end
queueonteleport, queue_teleport, queueteleport = queue_on_teleport, queue_on_teleport, queue_on_teleport
function clearqueueonteleport()
    local ok, reason = native_clear_queue_on_teleport()
    assert(ok, reason or "clearqueueonteleport is unavailable")
end
clear_teleport_queue, clearteleportqueue = clearqueueonteleport, clearqueueonteleport"#;