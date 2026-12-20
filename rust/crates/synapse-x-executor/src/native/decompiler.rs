use std::any::Any;
use std::arch::asm;
use std::collections::HashMap;
use std::ffi::c_char;
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use guest::layout::{LS_BASE, LS_TOP, TAG_BOOLEAN, TAG_NIL, TAG_NUMBER, TAG_STRING, TSTRING_DATA, TSTRING_LEN, TVALUE_STRIDE};
use guest::memory::{read_ptr, read_u32, read_window, write_ptr, write_raw};

const PUSH_CCLOSURE_RVA: usize = 0x236_554f;
const SET_FIELD_RVA: usize = 0x236_4694;
const LUA_GLOBALSINDEX: i32 = -10002;
const MAX_BYTECODE_BYTES: usize = 16 * 1024 * 1024;
const MAX_SCRIPT_NAME_BYTES: usize = 4096;
const MAX_PENDING_JOBS: usize = 8;
const MAX_JOB_ID: u64 = 1 << 52;
const COMPLETED_REAP_GRACE: Duration = Duration::from_secs(60);

struct DecompileJob {
    result: Arc<Mutex<Option<FinishedDecompile>>>,
    worker: JoinHandle<()>,
}
struct FinishedDecompile {
    completed_at: Instant,
    source: Result<String, String>,
}
struct DecompilerRegistry {
    next_id: u64,
    generation: u64,
    jobs: HashMap<u64, DecompileJob>,
    retired: Vec<JoinHandle<()>>,
    stopped: bool,
}
enum PollResult {
    Invalid,
    Pending,
    Completed(Result<String, String>),
}

impl DecompilerRegistry {
    fn new() -> Self {
        Self { next_id: 1, generation: 0, jobs: HashMap::new(), retired: Vec::new(), stopped: false }
    }

    fn reap_retired(&mut self) {
        let mut index = 0;
        while index < self.retired.len() {
            if self.retired[index].is_finished() {
                let worker = self.retired.swap_remove(index);
                let _ = worker.join();
            } else {
                index += 1;
            }
        }
    }

    fn retire(&mut self, job: DecompileJob) {
        if job.worker.is_finished() {
            let _ = job.worker.join();
        } else {
            self.retired.push(job.worker);
        }
    }

    fn reset_generation(&mut self, generation: u64) {
        if self.generation == generation { return; }
        let jobs = std::mem::take(&mut self.jobs);
        for (_, job) in jobs { self.retire(job); }
        self.reap_retired();
        self.generation = generation;
    }

    fn reap_expired_completed(&mut self, now: Instant, preserve: Option<u64>) {
        let expired: Vec<u64> = self.jobs.iter().filter_map(|(&id, job)| {
            if Some(id) == preserve { return None; }
            let result = job.result.lock().unwrap_or_else(|poison| poison.into_inner());
            result.as_ref().filter(|finished|
                now.saturating_duration_since(finished.completed_at) >= COMPLETED_REAP_GRACE)
                .map(|_| id)
        }).collect();
        for id in expired {
            if let Some(job) = self.jobs.remove(&id) { self.retire(job); }
        }
    }

    fn begin_shutdown(&mut self) {
        self.stopped = true;
        let jobs = std::mem::take(&mut self.jobs);
        for (_, job) in jobs { self.retire(job); }
        self.reap_retired();
    }

    fn start(&mut self, request: DecompileRequest) -> Result<u64, String> {
        if self.stopped { return Err("Synapse v2.7 decompiler is stopping".into()); }
        self.reap_retired();
        self.reap_expired_completed(Instant::now(), None);
        if self.jobs.len() + self.retired.len() >= MAX_PENDING_JOBS {
            return Err("Synapse v2.7 decompiler queue is full".into());
        }
        if self.next_id > MAX_JOB_ID {
            return Err("Synapse v2.7 decompiler handle limit reached".into());
        }
        let result = Arc::new(Mutex::new(None));
        let worker_result = Arc::clone(&result);
        let worker = std::thread::Builder::new().name("synapse-decompiler".into())
            .stack_size(synapse_decompiler::DECOMPILE_STACK_BYTES)
            .spawn(move || {
                prepare_thread_pool();
                let source = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    synapse_decompiler::try_decompile_bytecode_with_options(
                        &request.bytecode,
                        request.encode_key,
                        request.script_name.as_deref(),
                        synapse_decompiler::DecompileOptions::default(),
                    )
                })).unwrap_or_else(|payload| Err(format!(
                    "Synapse v2.7 decompiler panicked: {}", panic_message(payload.as_ref()))));
                *worker_result.lock().unwrap_or_else(|poison| poison.into_inner()) =
                    Some(FinishedDecompile { completed_at: Instant::now(), source });
            }).map_err(|error| format!("Synapse v2.7 decompiler worker could not start: {error}"))?;
        let id = self.next_id;
        self.next_id += 1;
        self.jobs.insert(id, DecompileJob { result, worker });
        Ok(id)
    }

    fn poll(&mut self, id: u64) -> PollResult {
        self.reap_retired();
        self.reap_expired_completed(Instant::now(), Some(id));
        let Some(job) = self.jobs.get(&id) else { return PollResult::Invalid; };
        let finished = job.result.lock().unwrap_or_else(|poison| poison.into_inner()).take();
        let Some(finished) = finished else { return PollResult::Pending; };
        let job = self.jobs.remove(&id).expect("checked decompiler job");
        self.retire(job);
        PollResult::Completed(finished.source)
    }

    fn cancel(&mut self, id: u64) {
        if let Some(job) = self.jobs.remove(&id) { self.retire(job); }
        self.reap_retired();
    }
}

struct DecompileRequest {
    bytecode: Vec<u8>,
    script_name: Option<String>,
    encode_key: u8,
}

static DECOMPILER_JOBS: OnceLock<Mutex<DecompilerRegistry>> = OnceLock::new();
fn jobs() -> &'static Mutex<DecompilerRegistry> {
    DECOMPILER_JOBS.get_or_init(|| Mutex::new(DecompilerRegistry::new()))
}
static THREAD_POOL: OnceLock<()> = OnceLock::new();
fn prepare_thread_pool() {
    THREAD_POOL.get_or_init(|| {
        let _ = synapse_decompiler::configure_thread_pool(0);
    });
}

fn panic_message(payload: &(dyn Any + Send)) -> String {
    if let Some(message) = payload.downcast_ref::<&str>() { return (*message).to_string(); }
    if let Some(message) = payload.downcast_ref::<String>() { return message.clone(); }
    "unknown panic".into()
}

struct FsRestore(usize);
impl FsRestore {
    fn new() -> Self {
        let mut base = 0;
        unsafe { asm!("rdfsbase {}", out(reg) base, options(nostack, preserves_flags)); }
        if base == 0 { base = elixir_win::guard::expected_guest_fs(); }
        Self(base)
    }
    fn restore(&self) { unsafe { asm!("wrfsbase {}", in(reg) self.0, options(nostack, preserves_flags)); } }
}
impl Drop for FsRestore { fn drop(&mut self) { self.restore(); } }

fn slot(lua_state: usize, index: usize) -> Option<usize> {
    let base = read_ptr(lua_state + LS_BASE)?;
    let top = read_ptr(lua_state + LS_TOP)?;
    let address = base.checked_add((index - 1).checked_mul(TVALUE_STRIDE)?)?;
    if top < address + TVALUE_STRIDE { return None; }
    Some(address)
}

fn string_arg(lua_state: usize, index: usize, limit: usize) -> Result<Option<Vec<u8>>, String> {
    let Some(slot) = slot(lua_state, index) else { return Ok(None); };
    let tag = read_u32(slot + 12).ok_or("string argument is unreadable")?;
    if tag == TAG_NIL { return Ok(None); }
    if tag != TAG_STRING { return Err("expected a string argument".into()); }
    let string = read_ptr(slot).filter(|&pointer| pointer != 0).ok_or("string argument is unreadable")?;
    let size = read_u32(string + TSTRING_LEN).ok_or("string length is unreadable")? as usize;
    if size > limit { return Err("string argument is too large".into()); }
    let bytes = read_window(string + TSTRING_DATA, size);
    if bytes.len() != size { return Err("string argument is unreadable".into()); }
    Ok(Some(bytes))
}

fn key_arg(lua_state: usize, index: usize) -> Result<u8, String> {
    let Some(slot) = slot(lua_state, index) else { return Ok(203); };
    match read_u32(slot + 12) {
        Some(TAG_NUMBER) => {
            let bits = read_window(slot, 8);
            let value = f64::from_le_bytes(bits.try_into().map_err(|_| "encode key is unreadable")?);
            if value.is_finite() && value >= 0.0 && value <= 255.0 && value.fract() == 0.0 {
                Ok(value as u8)
            } else {
                Err("encode key must be an integer from 0 to 255".into())
            }
        }
        Some(TAG_NIL) => Ok(203),
        _ => Err("encode key must be a number".into()),
    }
}

fn job_id_arg(lua_state: usize) -> Option<u64> {
    let slot = slot(lua_state, 1)?;
    if read_u32(slot + 12)? != TAG_NUMBER { return None; }
    let bits = read_window(slot, 8);
    let number = f64::from_le_bytes(bits.try_into().ok()?);
    (number.is_finite() && number >= 1.0 && number <= MAX_JOB_ID as f64
        && number.fract() == 0.0).then_some(number as u64)
}

fn push_number(lua_state: usize, number: f64) -> bool {
    let Some(top) = read_ptr(lua_state + LS_TOP) else { return false; };
    let mut value = [0u8; TVALUE_STRIDE];
    value[..8].copy_from_slice(&number.to_bits().to_le_bytes());
    value[12..].copy_from_slice(&TAG_NUMBER.to_le_bytes());
    write_raw(top, &value) && write_ptr(lua_state + LS_TOP, top + TVALUE_STRIDE)
}
fn push_bool(lua_state: usize, boolean: bool) -> bool {
    let Some(top) = read_ptr(lua_state + LS_TOP) else { return false; };
    let mut value = [0u8; TVALUE_STRIDE];
    value[..8].copy_from_slice(&(boolean as u64).to_le_bytes());
    value[12..].copy_from_slice(&TAG_BOOLEAN.to_le_bytes());
    write_raw(top, &value) && write_ptr(lua_state + LS_TOP, top + TVALUE_STRIDE)
}
fn push_nil(lua_state: usize) -> bool {
    let Some(top) = read_ptr(lua_state + LS_TOP) else { return false; };
    write_raw(top, &[0u8; TVALUE_STRIDE]) && write_ptr(lua_state + LS_TOP, top + TVALUE_STRIDE)
}
fn push_string(lua_state: usize, data: &[u8]) -> i32 {
    if crate::native::fs::push_bytes(lua_state, data) == 1 { 1 } else { 0 }
}
fn push_error(lua_state: usize, reason: &str) -> i32 {
    if !push_nil(lua_state) { return 0; }
    if push_string(lua_state, reason.as_bytes()) == 1 { 2 } else { 1 }
}

fn request_args(lua_state: usize) -> Result<DecompileRequest, String> {
    let bytecode = string_arg(lua_state, 1, MAX_BYTECODE_BYTES)?
        .ok_or("decompile_bytecode expects bytecode")?;
    let script_name = match string_arg(lua_state, 2, MAX_SCRIPT_NAME_BYTES)? {
        Some(bytes) => Some(String::from_utf8(bytes).map_err(|_| "script name is not UTF-8")?),
        None => None,
    };
    let encode_key = key_arg(lua_state, 3)?;
    Ok(DecompileRequest { bytecode, script_name, encode_key })
}

unsafe extern "sysv64" fn start_callback(lua_state: usize) -> i32 {
    let fs = FsRestore::new();
    let result: Result<u64, String> = (|| {
        let request = request_args(lua_state)?;
        let generation = guest::exec::session_generation();
        if generation == 0 { return Err("decompiler session is unavailable".into()); }
        let mut registry = jobs().lock().unwrap_or_else(|poison| poison.into_inner());
        registry.reset_generation(generation);
        registry.start(request)
    })();
    fs.restore();
    match result {
        Ok(id) if push_number(lua_state, id as f64) => 1,
        Ok(_) => 0,
        Err(error) => push_error(lua_state, &error),
    }
}

unsafe extern "sysv64" fn poll_callback(lua_state: usize) -> i32 {
    let fs = FsRestore::new();
    let result = match job_id_arg(lua_state) {
        Some(id) => jobs().lock().unwrap_or_else(|poison| poison.into_inner()).poll(id),
        None => PollResult::Invalid,
    };
    fs.restore();
    match result {
        PollResult::Pending => i32::from(push_bool(lua_state, false)),
        PollResult::Invalid => {
            if !push_bool(lua_state, true) { return 0; }
            if !push_bool(lua_state, false) { return 1; }
            2 + push_string(lua_state, b"invalid Synapse v2.7 decompiler handle")
        }
        PollResult::Completed(Err(error)) => {
            if !push_bool(lua_state, true) { return 0; }
            if !push_bool(lua_state, false) { return 1; }
            2 + push_string(lua_state, error.as_bytes())
        }
        PollResult::Completed(Ok(source)) => {
            if !push_bool(lua_state, true) { return 0; }
            if !push_bool(lua_state, true) { return 1; }
            2 + push_string(lua_state, source.as_bytes())
        }
    }
}

unsafe extern "sysv64" fn cancel_callback(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    if let Some(id) = job_id_arg(lua_state) {
        jobs().lock().unwrap_or_else(|poison| poison.into_inner()).cancel(id);
    }
    0
}

pub fn register() -> Result<(), String> {
    let snapshot = guest::exec::ready_snapshot()?;
    {
        let mut registry = jobs().lock().unwrap_or_else(|poison| poison.into_inner());
        registry.reset_generation(snapshot.data_model_generation);
        registry.stopped = false;
    }
    guest::exec::with_guest_fs(|| unsafe {
        let push: unsafe extern "sysv64" fn(usize, unsafe extern "sysv64" fn(usize) -> i32, *const c_char, i32, usize) =
            std::mem::transmute(snapshot.image_base + PUSH_CCLOSURE_RVA);
        let set: unsafe extern "sysv64" fn(usize, i32, *const c_char) =
            std::mem::transmute(snapshot.image_base + SET_FIELD_RVA);
        for (name, callback) in [
            (c"__elixir_decompile_start", start_callback as unsafe extern "sysv64" fn(usize) -> i32),
            (c"__elixir_decompile_poll", poll_callback),
            (c"__elixir_decompile_cancel", cancel_callback),
        ] {
            push(snapshot.lua_state, callback, name.as_ptr(), 0, 0);
            set(snapshot.lua_state, LUA_GLOBALSINDEX, name.as_ptr());
        }
    });
    Ok(())
}

pub fn stop() {
    jobs().lock().unwrap_or_else(|poison| poison.into_inner()).begin_shutdown();
}
