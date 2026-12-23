                                                                    
                                                              

use std::ffi::{c_char, CString};
use std::arch::asm;
use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::{mpsc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use guest::layout::{LS_BASE, LS_GLOBAL, LS_GLOBALS, LS_TOP, TAG_FUNCTION, TAG_NIL, TAG_NUMBER, TAG_STRING, TSTRING_DATA, TSTRING_LEN, TVALUE_STRIDE};
use guest::memory::{plausible_ptr, read_ptr, read_u32, read_u64, write_ptr, write_raw};
use crate::{logging::trace, native::support, scripts::luau, MAX_SCRIPT_BYTES};

const PUSH_CCLOSURE_RVA: usize = 0x236_554f;
const SET_FIELD_RVA: usize = 0x236_4694;
const PUSH_LSTRING_RVA: usize = 0x236_4f3d;
const LUA_GLOBALSINDEX: i32 = -10002;
const MAX_CHUNK_NAME_BYTES: usize = 4096;
// Luau's luaO_chunkid buffer size; compile errors must read exactly like the
// guest VM's own short_src truncation.
const LUA_IDSIZE: usize = 256;
const MAX_COMPILE_JOBS: usize = 16;
const LARGE_SOURCE_BYTES: usize = 16 * 1024;
const SLOW_COMPILE_POLL: Duration = Duration::from_secs(2);
const READY_JOB_RETENTION: Duration = Duration::from_secs(120);
                                                                               
                                                                             
const TAG_STEP_BUDGET: Duration = Duration::from_millis(5);
const MAX_LUA_JOB_ID: u64 = 1 << 53;
const MODULE_PIN_FLAGS: u32 = 0x0000_0004 | 0x0000_0001;


static IMAGE_BASE: OnceLock<usize> = OnceLock::new();
static LOADER_SESSION: Mutex<Option<(guest::exec::Snapshot, guest::exec::DeferredTagContext)>> =
    Mutex::new(None);
static WORKSPACE: OnceLock<PathBuf> = OnceLock::new();
static COMPILE_JOBS: OnceLock<Mutex<CompileJobs>> = OnceLock::new();
static COMPILE_SENDER: OnceLock<Result<mpsc::SyncSender<CompileTask>, String>> = OnceLock::new();
static MODULE_PIN: OnceLock<Result<(), String>> = OnceLock::new();

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetModuleHandleExW(flags: u32, address: *const u16, module: *mut usize) -> i32;
}

fn pin_executor_module() -> Result<(), String> {
    MODULE_PIN.get_or_init(|| {
        let mut module = 0usize;
        let ok = unsafe { GetModuleHandleExW(MODULE_PIN_FLAGS,
            pin_executor_module as *const () as *const u16, &mut module) };
        if ok != 0 && module != 0 { return Ok(()); }
        // A memory-mapped executor is not registered with the Windows loader, so
        // GetModuleHandleExW cannot pin it; our mapping is never unloaded.
        if !crate::module().is_null() { return Ok(()); }
        Err(format!("could not pin Luau compiler module: {}", std::io::Error::last_os_error()))
    }).clone()
}

struct CompileTask {
    id: u64,
    source: Vec<u8>,
}

struct CompileJob {
    generation: u64,
    chunk: String,
    source_len: usize,
    created_at: Instant,
    pending_reported: bool,
    ready: Option<(Instant, Result<Vec<u8>, String>)>,
    tagging: Option<ProgressiveLoad>,
    last_polled: Instant,
}

struct ProgressiveLoad {
    closure: usize,
    tag: guest::exec::ProgressiveLoadedTag,
    steps: u32,
    max_step: Duration,
}

struct CompileJobs {
    next_id: u64,
    entries: HashMap<u64, CompileJob>,
}

fn compile_jobs() -> &'static Mutex<CompileJobs> {
    COMPILE_JOBS.get_or_init(|| Mutex::new(CompileJobs {
        next_id: 1,
        entries: HashMap::new(),
    }))
}

fn compile_sender() -> Result<&'static mpsc::SyncSender<CompileTask>, String> {
    match COMPILE_SENDER.get_or_init(|| {
        pin_executor_module()?;
        let (sender, receiver) = mpsc::sync_channel::<CompileTask>(MAX_COMPILE_JOBS);
        std::thread::Builder::new().name("synx-luau-compiler".into())
            .spawn(move || {
                for task in receiver {
                                                                              
                                                                              
                    if !compile_jobs().lock().unwrap_or_else(|p| p.into_inner())
                        .entries.contains_key(&task.id) {
                        continue;
                    }
                    let source_len = task.source.len();
                    let started = Instant::now();
                    if source_len >= LARGE_SOURCE_BYTES {
                        trace::info(&format!("loadstring compiler begin job={} source_bytes={source_len}", task.id));
                    }
                    let result = String::from_utf8(task.source)
                        .map_err(|_| "source is not valid UTF-8".to_string())
                        .and_then(|source| luau::compile_user(&source));
                    if source_len >= LARGE_SOURCE_BYTES {
                        trace::info(&format!(
                            "loadstring compiler done job={} source_bytes={source_len} compile_ms={} bytecode_bytes={} ok={}",
                            task.id, started.elapsed().as_millis(),
                            result.as_ref().map_or(0, Vec::len), result.is_ok()));
                    }
                    let mut jobs = compile_jobs().lock().unwrap_or_else(|p| p.into_inner());
                    if let Some(job) = jobs.entries.get_mut(&task.id) {
                        job.ready = Some((Instant::now(), result));
                    }
                }
            })
            .map_err(|error| format!("could not start Luau compiler worker: {error}"))?;
        Ok(sender)
    }) {
        Ok(sender) => Ok(sender),
        Err(error) => Err(error.clone()),
    }
}

                                                                             
                                                                        
struct GuestFsRestore(usize);

impl GuestFsRestore {
    fn new() -> Self {
        let base: usize;
        unsafe { asm!("rdfsbase {}", out(reg) base, options(nostack, preserves_flags)); }
                                                                             
                                                                          
        let restore = if base == 0 {
            elixir_win::guard::expected_guest_fs()
        } else {
            base
        };
        Self(restore)
    }

    fn restore(&self) {
        unsafe { asm!("wrfsbase {}", in(reg) self.0, options(nostack, preserves_flags)); }
    }
}

impl Drop for GuestFsRestore {
    fn drop(&mut self) { self.restore(); }
}

type GuestCallback = unsafe extern "sysv64" fn(usize) -> i32;
type PushCClosure = unsafe extern "sysv64" fn(usize, GuestCallback, *const c_char, i32, usize);
type SetField = unsafe extern "sysv64" fn(usize, i32, *const c_char);
type PushLString = unsafe extern "sysv64" fn(usize, *const u8, usize);

pub(crate) fn workspace() -> &'static Path {
    WORKSPACE.get_or_init(|| {
        let base = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        // Workspace and autoexec live side by side under the Synapse X folder
        // as separate directories, so scripts cannot see the autoexec files.
        base.join("Synapse X").join("workspace")
    })
}

fn resolve_path(path: &str) -> Option<PathBuf> {
    resolve_under(workspace(), path, false).ok()
}

fn resolve_under(root: &Path, path: &str, allow_root: bool) -> Result<PathBuf, String> {
    if path.contains('\0') { return Err("path contains a NUL byte".into()); }
    let mut relative = PathBuf::new();
    for component in Path::new(path).components() {
        match component {
            Component::Normal(part) => {
                let name = part.to_str().ok_or("path is not valid UTF-8")?;
                                                                               
                                                               
                if name.chars().any(|c| c < ' ' || "<>:\"|?*".contains(c))
                    || name.ends_with(['.', ' ']) {
                    return Err("path contains an invalid Windows filename".into());
                }
                let stem = name.split('.').next().unwrap_or("").to_ascii_uppercase();
                if matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$")
                    || ((stem.starts_with("COM") || stem.starts_with("LPT"))
                        && stem.len() == 4 && matches!(stem.as_bytes()[3], b'1'..=b'9')) {
                    return Err("path names a reserved Windows device".into());
                }
                relative.push(part);
            },
            Component::CurDir => {},
            Component::ParentDir => {
                if !relative.pop() {
                    return Err("path must stay inside the executor workspace".into());
                }
            },
            Component::Prefix(_) | Component::RootDir =>
                return Err("path must be relative to the executor workspace".into()),
        }
    }
    if relative.as_os_str().is_empty() && !allow_root {
        return Err("path must name a file or folder inside the workspace".into());
    }
    Ok(root.join(relative))
}

fn slot(lua_state: usize, arg: usize) -> Option<usize> {
    let base = read_ptr(lua_state + LS_BASE)?;
    let top = read_ptr(lua_state + LS_TOP)?;
    let address = base.checked_add((arg - 1).checked_mul(TVALUE_STRIDE)?)?;
    (plausible_ptr(base) && top >= address + TVALUE_STRIDE).then_some(address)
}

/// The guest string length is a u32; the cap must accept it exactly and
/// refuse one byte more.
fn checked_length(length: u32, limit: usize) -> Option<usize> {
    let length = length as usize;
    (length <= limit).then_some(length)
}

fn bytes_arg_with_limit(lua_state: usize, arg: usize, limit: usize) -> Option<Vec<u8>> {
    let slot = slot(lua_state, arg)?;
    if read_u32(slot + 0x0c)? != TAG_STRING { return None; }
    let string = read_ptr(slot)?;
    let length = checked_length(read_u32(string + TSTRING_LEN)?, limit)?;
    if length == 0 { return Some(Vec::new()); }
    let mut out = vec![0; length];
    guest::memory::read_raw(string + TSTRING_DATA, &mut out).then_some(out)
}

pub(crate) fn bytes_arg(lua_state: usize, arg: usize) -> Option<Vec<u8>> {
    bytes_arg_with_limit(lua_state, arg, MAX_SCRIPT_BYTES)
}

pub(crate) fn path_arg(lua_state: usize, arg: usize) -> Option<PathBuf> {
    let bytes = bytes_arg(lua_state, arg)?;
    resolve_path(std::str::from_utf8(&bytes).ok()?)
}

fn checked_path_arg(lua_state: usize, allow_root: bool) -> Result<PathBuf, String> {
    checked_path_arg_at(lua_state, 1, allow_root)
}

fn checked_path_arg_at(lua_state: usize, index: usize, allow_root: bool) -> Result<PathBuf, String> {
    let bytes = bytes_arg(lua_state, index)
        .ok_or_else(|| format!("argument #{index} must be a path string (at most 256 MiB)"))?;
    let path = std::str::from_utf8(&bytes).map_err(|_| "path is not valid UTF-8")?;
    resolve_under(workspace(), path, allow_root)
}

fn io_error(operation: &str, error: std::io::Error) -> String {
    format!("{operation}: {error}")
}

const BLOCKED_PROGRAM_EXTENSIONS: &[&str] = &[
    "exe", "bat", "cmd", "com", "scr", "ps1", "vbs", "lnk", "msi", "js", "jse",
    "vbe", "wsf", "hta", "dll", "jar", "reg", "cpl", "application", "appref-ms",
    "chm", "settingcontent-ms", "diagcab", "library-ms", "searchconnector-ms",
    "website", "xbap", "mst", "pyw", "jnlp", "vhd", "vhdx",
];

fn blocked_program_path(path: &Path) -> bool {
    path.extension().and_then(|extension| extension.to_str())
        .map(|extension| extension.to_ascii_lowercase())
        .is_some_and(|extension| BLOCKED_PROGRAM_EXTENSIONS.contains(&extension.as_str()))
}

/// Reads a whole file but never buffers more than `limit` bytes: the metadata
/// check rejects the common case early, and the `take` bound still holds if
/// the file grows between the check and the read.
fn read_file_bounded(path: &Path, limit: usize, operation: &str) -> Result<Vec<u8>, String> {
    let metadata = fs::metadata(path).map_err(|error| io_error(operation, error))?;
    if metadata.len() > limit as u64 {
        return Err("file is too large".into());
    }
    let file = fs::File::open(path).map_err(|error| io_error(operation, error))?;
    let mut bytes = Vec::new();
    file.take(limit as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| io_error(operation, error))?;
    if bytes.len() > limit {
        return Err("file is too large".into());
    }
    Ok(bytes)
}

fn write_path(path: &Path, bytes: &[u8], append: bool) -> Result<(), String> {
    let operation = if append { "appendfile" } else { "writefile" };
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| io_error(operation, e))?;
    }
    let mut file = OpenOptions::new().create(true).write(true)
        .append(append).truncate(!append).open(path).map_err(|e| io_error(operation, e))?;
    file.write_all(bytes).map_err(|e| io_error(operation, e))
}

/// Resolves a guest path with the same rules `writefile` uses.
pub(crate) fn resolve_workspace_path(path: &str, allow_root: bool) -> Result<PathBuf, String> {
    resolve_under(workspace(), path, allow_root)
}

/// Writes a whole file inside the workspace, refusing program extensions.
pub(crate) fn write_workspace_file(path: &str, bytes: &[u8]) -> Result<PathBuf, String> {
    let full_path = resolve_workspace_path(path, false)?;
    if blocked_program_path(&full_path) {
        return Err("writefile: writing executable or program files is blocked".into());
    }
    write_path(&full_path, bytes, false)?;
    Ok(full_path)
}

fn path_kind(path: &Path, folder: bool) -> Result<bool, String> {
    match fs::metadata(path) {
        Ok(info) => Ok(if folder { info.is_dir() } else { info.is_file() }),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(io_error(if folder { "isfolder" } else { "isfile" }, error)),
    }
}

fn directory_entries(root: &Path, path: &Path) -> Result<Vec<u8>, String> {
    let directory = fs::read_dir(path).map_err(|e| io_error("listfiles", e))?;
    let mut entries = Vec::new();
    for entry in directory {
        let entry = entry.map_err(|e| io_error("listfiles", e))?;
        let full_path = entry.path();
        let relative = full_path.strip_prefix(root).map_err(|_| "listfiles: entry is outside workspace")?;
        let name = relative.to_str().ok_or("listfiles: filename is not valid UTF-8")?;
        entries.push(name.replace('\\', "/"));
    }
    entries.sort();
    Ok(entries.join("\0").into_bytes())
}

fn push_unit_result(lua_state: usize, result: Result<(), String>) -> i32 {
    match result {
        Ok(()) => push_bool(lua_state, true),
        Err(error) => push_load_error(lua_state, &error),
    }
}

fn push_bool(lua_state: usize, value: bool) -> i32 {
    let Some(top) = read_ptr(lua_state + LS_TOP) else { return 0; };
    let mut cell = [0u8; TVALUE_STRIDE];
    cell[..8].copy_from_slice(&(value as u64).to_le_bytes());
    cell[12..16].copy_from_slice(&1u32.to_le_bytes());
    if !write_raw(top, &cell) || !guest::memory::write_ptr(lua_state + LS_TOP, top + TVALUE_STRIDE) {
        return 0;
    }
    1
}

fn set_bool_slot(slot: usize, value: bool) -> bool {
    let mut cell = [0u8; TVALUE_STRIDE];
    cell[..8].copy_from_slice(&(value as u64).to_le_bytes());
    cell[12..16].copy_from_slice(&1u32.to_le_bytes());
    write_raw(slot, &cell)
}

fn push_number(lua_state: usize, value: u64) -> i32 {
    let Some(top) = read_ptr(lua_state + LS_TOP) else { return 0; };
    let mut cell = [0u8; TVALUE_STRIDE];
    cell[..8].copy_from_slice(&(value as f64).to_bits().to_le_bytes());
    cell[12..16].copy_from_slice(&TAG_NUMBER.to_le_bytes());
    if !write_raw(top, &cell) || !write_ptr(lua_state + LS_TOP, top + TVALUE_STRIDE) {
        return 0;
    }
    1
}

fn job_id_arg(lua_state: usize) -> Option<u64> {
    let cell = slot(lua_state, 1)?;
    if read_u32(cell + 12)? != TAG_NUMBER { return None; }
    let value = f64::from_bits(read_u64(cell)?);
    (value.is_finite() && value >= 1.0 && value <= MAX_LUA_JOB_ID as f64
        && value.fract() == 0.0).then_some(value as u64)
}

// Chunk names become VM strings, so everything from the first NUL is
// invisible to the guest, exactly as it is to Lua's C-string APIs.
fn nul_terminated_text(bytes: &[u8]) -> Option<&str> {
    let end = bytes.iter().position(|&byte| byte == 0).unwrap_or(bytes.len());
    std::str::from_utf8(&bytes[..end]).ok()
}

fn select_chunk_name(explicit: Option<&str>, source: Option<&[u8]>) -> String {
    // Stock loadstring is luaL_optstring(L, 2, s): an explicit name wins,
    // otherwise the source text itself is the chunk name.
    if let Some(explicit) = explicit { return explicit.to_string(); }
    if let Some(source) = source.and_then(nul_terminated_text) { return source.to_string(); }
    "loadstring".to_string()
}

fn chunk_arg(lua_state: usize, source: Option<&[u8]>) -> String {
    let explicit = (|| {
        let second = slot(lua_state, 2)?;
        if read_u32(second + 12) == Some(TAG_NIL) { return None; }
        let bytes = bytes_arg_with_limit(lua_state, 2, MAX_CHUNK_NAME_BYTES)?;
        nul_terminated_text(&bytes).map(str::to_string)
    })();
    select_chunk_name(explicit.as_deref(), source)
}

fn push_nil(lua_state: usize) -> bool {
    let Some(top) = read_ptr(lua_state + LS_TOP) else { return false; };
    write_raw(top, &[0u8; TVALUE_STRIDE])
        && guest::memory::write_ptr(lua_state + LS_TOP, top + TVALUE_STRIDE)
}

fn push_load_error(lua_state: usize, message: &str) -> i32 {
    if !push_nil(lua_state) { return 0; }
    if push_bytes(lua_state, message.as_bytes()) == 1 { 2 } else { 1 }
}

#[derive(Clone, Copy)]
struct LargeLoadProfile {
    route: &'static str,
    source_len: usize,
    job_id: Option<u64>,
}

fn load_compiled(lua_state: usize, bytecode: &[u8], chunk: &str,
    snapshot: guest::exec::Snapshot, context: guest::exec::DeferredTagContext,
    profile: Option<LargeLoadProfile>) -> i32 {
    let started = Instant::now();
    let mut guest_load_ms = 0;
    let mut tag_ms = None;
    let outcome = (|| {
        let load_result = guest::exec::load_into_state(&snapshot, lua_state, bytecode, chunk);
        guest_load_ms = started.elapsed().as_millis();
        if let Some(profile) = profile {
            trace::info(&format!(
                "loadstring VM guest load complete route={} job={} source_bytes={} guest_load_ms={guest_load_ms} ok={}",
                profile.route, profile.job_id.map_or_else(|| "-".to_string(), |id| id.to_string()),
                profile.source_len, load_result.is_ok()));
        }
        match load_result {
            Ok(()) => {
                let tag_started = Instant::now();
                let mut phases = guest::exec::LoadedSourceTiming::default();
                let tag_result = guest::exec::tag_loaded_source_closure_with_timing(
                    lua_state, context, snapshot.image_base, &mut phases);
                tag_ms = Some(tag_started.elapsed().as_millis());
                if let Some(profile) = profile {
                    trace::info(&format!(
                        "loadstring tag phases route={} job={} ownership_ms={} namecall_ms={} capability_ms={}",
                        profile.route, profile.job_id.map_or_else(|| "-".to_string(), |id| id.to_string()),
                        phases.ownership_ms, phases.namecall_ms, phases.capability_ms));
                }
                match tag_result {
                    Ok(()) => 1,
                    Err(error) => {
                                                                                       
                                                                                   
                        let Some(top) = read_ptr(lua_state + LS_TOP) else { return 0; };
                        let Some(previous_top) = top.checked_sub(TVALUE_STRIDE) else { return 0; };
                        if !write_ptr(lua_state + LS_TOP, previous_top)
                            || read_ptr(lua_state + LS_TOP) != Some(previous_top) {
                            return 0;
                        }
                        push_load_error(lua_state, &error)
                    },
                }
            },
            Err(error) => push_load_error(lua_state, &error),
        }
    })();
    if let Some(profile) = profile {
        trace::info(&format!(
            "loadstring VM load/tag route={} job={} source_bytes={} bytecode_bytes={} guest_load_ms={guest_load_ms} tag_ms={} vm_total_ms={} ok={}",
            profile.route, profile.job_id.map_or_else(|| "-".to_string(), |id| id.to_string()),
            profile.source_len, bytecode.len(), tag_ms.unwrap_or(0),
            started.elapsed().as_millis(), outcome == 1));
    }
    outcome
}

// Mirror of Luau's luaO_chunkid with LUA_IDSIZE, so compile errors carry the
// same short_src the guest VM would print for this chunk name.
fn chunk_id(name: &str) -> String {
    let bytes = name.as_bytes();
    match bytes.first() {
        Some(b'=') => {
            let body = &bytes[1..];
            if body.len() < LUA_IDSIZE { return String::from_utf8_lossy(body).into_owned(); }
            String::from_utf8_lossy(&body[..LUA_IDSIZE - 1]).into_owned()
        }
        Some(b'@') => {
            let body = &bytes[1..];
            if body.len() < LUA_IDSIZE { return String::from_utf8_lossy(body).into_owned(); }
            let keep = LUA_IDSIZE - 4;
            let mut out = String::from("...");
            out.push_str(&String::from_utf8_lossy(&body[body.len() - keep..]));
            out
        }
        _ => {
            let line_end = bytes.iter()
                .position(|&byte| byte == b'\n' || byte == b'\r')
                .unwrap_or(bytes.len());
            let limit = LUA_IDSIZE - "[string \"...\"]".len() - 1;
            let kept = line_end.min(limit);
            let mut out = String::from("[string \"");
            out.push_str(&String::from_utf8_lossy(&bytes[..kept]));
            if kept < bytes.len() { out.push_str("..."); }
            out.push_str("\"]");
            out
        }
    }
}

fn format_compile_error(chunk: &str, error: String) -> String {
    let id = chunk_id(chunk);
    let error = error.trim_start_matches('\0').to_string();
    if !id.is_empty() && error.contains(&id) { return error; }
    if error.starts_with(':') { return format!("{id}{error}"); }
    format!("{id}: {error}")
}

fn load_source(lua_state: usize, source: &[u8], chunk: &str, route: &'static str) -> i32 {
    let session = *LOADER_SESSION.lock().unwrap_or_else(|poison| poison.into_inner());
    let Some((snapshot, context)) = session else {
        return push_load_error(lua_state, "guest loader is unavailable");
    };
    let large = source.len() >= LARGE_SOURCE_BYTES;
    if large {
        trace::info(&format!("loadstring raw start route={route} source_bytes={}", source.len()));
    }
    let source = match std::str::from_utf8(source) {
        Ok(value) => value,
        Err(_) => return push_load_error(lua_state, "source is not valid UTF-8"),
    };
    let compile_started = Instant::now();
    let bytecode = match luau::compile_user(source) {
        Ok(value) => value,
        Err(error) => {
            if large {
                trace::info(&format!("loadstring raw compile route={route} source_bytes={} compile_ms={} ok=false",
                    source.len(), compile_started.elapsed().as_millis()));
            }
            return push_load_error(lua_state, &format_compile_error(chunk, error));
        },
    };
    if large {
        trace::info(&format!("loadstring raw compile route={route} source_bytes={} compile_ms={} bytecode_bytes={} ok=true",
            source.len(), compile_started.elapsed().as_millis(), bytecode.len()));
    }
    load_compiled(lua_state, &bytecode, chunk, snapshot, context,
        large.then_some(LargeLoadProfile { route, source_len: source.len(), job_id: None }))
}

pub(crate) fn push_bytes(lua_state: usize, value: &[u8]) -> i32 {
    let Some(base) = IMAGE_BASE.get().copied() else { return 0; };
    unsafe {
        let push: PushLString = std::mem::transmute(base + PUSH_LSTRING_RVA);
        guest::exec::with_guest_fs(|| push(lua_state, value.as_ptr(), value.len()));
    }
    1
}

unsafe extern "sysv64" fn isfolder(lua_state: usize) -> i32 {
    let fs_base = GuestFsRestore::new();
    let result = checked_path_arg(lua_state, true).and_then(|path| path_kind(&path, true));
    fs_base.restore();
    match result { Ok(value) => push_bool(lua_state, value), Err(error) => push_load_error(lua_state, &error) }
}

unsafe extern "sysv64" fn isfile(lua_state: usize) -> i32 {
    let fs_base = GuestFsRestore::new();
    let result = checked_path_arg(lua_state, true).and_then(|path| path_kind(&path, false));
    fs_base.restore();
    match result { Ok(value) => push_bool(lua_state, value), Err(error) => push_load_error(lua_state, &error) }
}

unsafe extern "sysv64" fn makefolder(lua_state: usize) -> i32 {
    let fs_base = GuestFsRestore::new();
    let result = checked_path_arg(lua_state, true).and_then(|path|
        fs::create_dir_all(path).map_err(|e| io_error("makefolder", e)));
    fs_base.restore();
    push_unit_result(lua_state, result)
}

unsafe extern "sysv64" fn delfolder(lua_state: usize) -> i32 {
    let fs_base = GuestFsRestore::new();
    let result = checked_path_arg(lua_state, false).and_then(|path|
        fs::remove_dir_all(path).map_err(|e| io_error("delfolder", e)));
    fs_base.restore();
    push_unit_result(lua_state, result)
}

unsafe extern "sysv64" fn delfile(lua_state: usize) -> i32 {
    let fs_base = GuestFsRestore::new();
    let result = checked_path_arg(lua_state, false).and_then(|path|
        fs::remove_file(path).map_err(|e| io_error("delfile", e)));
    fs_base.restore();
    push_unit_result(lua_state, result)
}

unsafe extern "sysv64" fn writefile(lua_state: usize) -> i32 {
    write_callback(lua_state, false)
}

unsafe extern "sysv64" fn appendfile(lua_state: usize) -> i32 {
    write_callback(lua_state, true)
}

fn write_callback(lua_state: usize, append: bool) -> i32 {
    let fs_base = GuestFsRestore::new();
    let result = checked_path_arg(lua_state, false).and_then(|path| {
        if blocked_program_path(&path) {
            return Err("writefile: writing executable or program files is blocked".into());
        }
        let bytes = bytes_arg_with_limit(lua_state, 2, MAX_SCRIPT_BYTES)
            .ok_or("argument #2 must be a data string (at most 256 MiB)")?;
        write_path(&path, &bytes, append)
    });
    fs_base.restore();
    push_unit_result(lua_state, result)
}

unsafe extern "sysv64" fn getfilesize(lua_state: usize) -> i32 {
    let fs_base = GuestFsRestore::new();
    let result = checked_path_arg(lua_state, false).map(|path| {
        fs::metadata(path).ok()
            .filter(|info| info.is_file())
            .map_or(0u64, |info| info.len())
    });
    fs_base.restore();
    match result {
        Ok(size) => push_number(lua_state, size),
        Err(error) => push_load_error(lua_state, &error),
    }
}

fn rename_callback(lua_state: usize, operation: &'static str) -> i32 {
    let fs_base = GuestFsRestore::new();
    let result = (|| -> Result<(), String> {
        let source = checked_path_arg(lua_state, false)?;
        let raw_target = bytes_arg_with_limit(lua_state, 2, MAX_SCRIPT_BYTES)
            .ok_or("argument #2 must be a path string (at most 256 MiB)")?;
        let target_text = std::str::from_utf8(&raw_target)
            .map_err(|_| "path is not valid UTF-8")?;
        let target = resolve_under(workspace(), target_text, false)?;
        if blocked_program_path(&target) {
            return Err(format!("{operation}: writing executable or program files is blocked"));
        }
        let source_info = fs::metadata(&source).map_err(|error| io_error(operation, error))?;
        if !source_info.is_file() {
            return Err(format!("{operation}: source path is not a file"));
        }
        if source == target {
            return Err(format!("{operation}: source and destination paths are identical"));
        }
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|error| io_error(operation, error))?;
        }
        match fs::symlink_metadata(&target) {
            Ok(info) if info.is_dir() => {
                return Err(format!("{operation}: destination path is a folder"));
            },
            Ok(info) if info.file_type().is_symlink() => {
                return Err(format!("{operation}: destination path is a symlink"));
            },
            Ok(_) => fs::remove_file(&target).map_err(|error| io_error(operation, error))?,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {},
            Err(error) => return Err(io_error(operation, error)),
        }
        fs::rename(&source, &target).map_err(|error| io_error(operation, error))
    })();
    fs_base.restore();
    push_unit_result(lua_state, result)
}

unsafe extern "sysv64" fn renamefile(lua_state: usize) -> i32 {
    rename_callback(lua_state, "renamefile")
}

unsafe extern "sysv64" fn movefile(lua_state: usize) -> i32 {
    rename_callback(lua_state, "movefile")
}

fn copy_paths(lua_state: usize) -> Result<(), String> {
    let source = checked_path_arg_at(lua_state, 1, false)?;
    let dest = checked_path_arg_at(lua_state, 2, false)?;
    if blocked_program_path(&dest) {
        return Err("copyfile: writing executable or program files is blocked".into());
    }
    let source_info = fs::metadata(&source).map_err(|error| io_error("copyfile", error))?;
    if !source_info.is_file() { return Err("copyfile: source path is not a file".into()); }
    if source == dest {
        return Err("copyfile: source and destination paths are identical".into());
    }
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent).map_err(|error| io_error("copyfile", error))?;
    }
    match fs::symlink_metadata(&dest) {
        Ok(info) if info.is_dir() => return Err("copyfile: destination path is a folder".into()),
        Ok(info) if info.file_type().is_symlink() =>
            return Err("copyfile: destination path is a symlink".into()),
        Ok(_) => {},
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {},
        Err(error) => return Err(io_error("copyfile", error)),
    }
    fs::copy(&source, &dest).map_err(|error| io_error("copyfile", error))?;
    Ok(())
}

unsafe extern "sysv64" fn copyfile(lua_state: usize) -> i32 {
    let fs_base = GuestFsRestore::new();
    let result = copy_paths(lua_state);
    fs_base.restore();
    push_unit_result(lua_state, result)
}

unsafe extern "sysv64" fn copyfile_api(lua_state: usize) -> i32 {
    let fs_base = GuestFsRestore::new();
    let result = copy_paths(lua_state);
    fs_base.restore();
    match result {
        Ok(()) => 0,
        Err(reason) => support::fail(lua_state, &reason),
    }
}

unsafe extern "sysv64" fn readfile(lua_state: usize) -> i32 {
    let fs_base = GuestFsRestore::new();
    let bytes = checked_path_arg(lua_state, false)
        .and_then(|path| read_file_bounded(&path, MAX_SCRIPT_BYTES, "readfile"));
    fs_base.restore();
    match bytes {
        Ok(bytes) => push_bytes(lua_state, &bytes),
        Err(error) => push_load_error(lua_state, &error),
    }
}

unsafe extern "sysv64" fn listfiles_raw(lua_state: usize) -> i32 {
    let fs_base = GuestFsRestore::new();
    let result = checked_path_arg(lua_state, true)
        .and_then(|path| directory_entries(workspace(), &path));
    fs_base.restore();
    match result { Ok(value) => push_bytes(lua_state, &value), Err(error) => push_load_error(lua_state, &error) }
}

fn push_compile_done_error(lua_state: usize, message: &str) -> i32 {
    if push_bool(lua_state, true) != 1 { return 0; }
    1 + push_load_error(lua_state, message)
}

                                                                                
                                                                       
unsafe extern "sysv64" fn compile_start(lua_state: usize) -> i32 {
    let submit_started = Instant::now();
    let fs_base = GuestFsRestore::new();
    let session = *LOADER_SESSION.lock().unwrap_or_else(|p| p.into_inner());
    let Some((snapshot, _)) = session else {
        fs_base.restore();
        return push_load_error(lua_state, "guest loader is unavailable");
    };
    let sender = match compile_sender() {
        Ok(sender) => sender,
        Err(error) => {
            fs_base.restore();
            return push_load_error(lua_state, &error);
        },
    };
    let id = {
        let mut jobs = compile_jobs().lock().unwrap_or_else(|p| p.into_inner());
        jobs.entries.retain(|_, job| {
            if job.tagging.is_some() {
                job.last_polled.elapsed() < READY_JOB_RETENTION
            } else {
                job.ready.as_ref()
                    .is_none_or(|(finished, _)| finished.elapsed() < READY_JOB_RETENTION)
            }
        });
        if jobs.entries.len() >= MAX_COMPILE_JOBS {
            fs_base.restore();
            return push_bool(lua_state, false);
        }
        if jobs.next_id > MAX_LUA_JOB_ID {
            fs_base.restore();
            return push_load_error(lua_state, "loadstring job identifiers exhausted");
        }
        let id = jobs.next_id;
        jobs.next_id += 1;
        jobs.entries.insert(id, CompileJob {
            generation: snapshot.data_model_generation,
            chunk: String::new(),
            source_len: 0,
            created_at: Instant::now(),
            pending_reported: false,
            ready: None,
            tagging: None,
            last_polled: Instant::now(),
        });
        id
    };
    let source = match bytes_arg(lua_state, 1) {
        Some(source) => source,
        None => {
            compile_jobs().lock().unwrap_or_else(|p| p.into_inner()).entries.remove(&id);
            fs_base.restore();
            return push_load_error(lua_state, "loadstring expects a source string");
        },
    };
    let source_len = source.len();
    let chunk = chunk_arg(lua_state, Some(&source));
    {
        let mut jobs = compile_jobs().lock().unwrap_or_else(|p| p.into_inner());
        let Some(job) = jobs.entries.get_mut(&id) else {
            fs_base.restore();
            return push_load_error(lua_state, "loadstring session changed before compilation");
        };
        job.chunk = chunk;
        job.source_len = source_len;
    }
    match sender.try_send(CompileTask { id, source }) {
        Ok(()) => {
            if source_len >= LARGE_SOURCE_BYTES {
                trace::info(&format!("loadstring async start job={id} source_bytes={source_len} submit_ms={}",
                    submit_started.elapsed().as_millis()));
            }
            fs_base.restore();
            push_number(lua_state, id)
        },
        Err(mpsc::TrySendError::Full(_)) => {
            compile_jobs().lock().unwrap_or_else(|p| p.into_inner()).entries.remove(&id);
            fs_base.restore();
            push_bool(lua_state, false)
        },
        Err(mpsc::TrySendError::Disconnected(_)) => {
            compile_jobs().lock().unwrap_or_else(|p| p.into_inner()).entries.remove(&id);
            fs_base.restore();
            push_load_error(lua_state, "Luau compiler worker stopped")
        },
    }
}

fn current_loader(generation: u64) -> Result<(guest::exec::Snapshot, guest::exec::DeferredTagContext), String> {
    let (registered, context) = LOADER_SESSION.lock().unwrap_or_else(|p| p.into_inner())
        .as_ref().copied().ok_or("guest loader is unavailable")?;
    let live = guest::exec::ready_snapshot()?;
    if registered.data_model_generation != generation
        || live.data_model_generation != generation
        || live.lua_state != registered.lua_state || live.image_base != registered.image_base {
        return Err("loadstring session changed during compilation".into());
    }
    Ok((live, context))
}

fn remove_compile_job(id: u64) {
    compile_jobs().lock().unwrap_or_else(|p| p.into_inner()).entries.remove(&id);
}

fn discard_loaded_closure(lua_state: usize) -> bool {
    let Some(top) = read_ptr(lua_state + LS_TOP) else { return false; };
    let Some(previous_top) = top.checked_sub(TVALUE_STRIDE) else { return false; };
    write_ptr(lua_state + LS_TOP, previous_top)
        && read_ptr(lua_state + LS_TOP) == Some(previous_top)
}

                                                                            
                                                                          
                                                                     
unsafe extern "sysv64" fn compile_poll(lua_state: usize) -> i32 {
    #[allow(clippy::large_enum_variant)]
    enum Work {
        Missing,
        Pending,
        Compiled {
            generation: u64, chunk: String, source_len: usize,
            created_at: Instant, ready_at: Instant, result: Result<Vec<u8>, String>,
        },
        Tagging { generation: u64, source_len: usize, progress: ProgressiveLoad },
    }
    let fs_base = GuestFsRestore::new();
    let Some(id) = job_id_arg(lua_state) else {
        fs_base.restore();
        return push_compile_done_error(lua_state, "invalid loadstring job identifier");
    };
    let mut pending_notice = None;
    let work = {
        let mut jobs = compile_jobs().lock().unwrap_or_else(|p| p.into_inner());
        match jobs.entries.get_mut(&id) {
            None => Work::Missing,
            Some(job) => {
                job.last_polled = Instant::now();
                if let Some(progress) = job.tagging.take() {
                    Work::Tagging { generation: job.generation, source_len: job.source_len, progress }
                } else if let Some((ready_at, result)) = job.ready.take() {
                    Work::Compiled {
                        generation: job.generation, chunk: job.chunk.clone(),
                        source_len: job.source_len, created_at: job.created_at,
                        ready_at, result,
                    }
                } else {
                    let wait = job.created_at.elapsed();
                    if job.source_len >= LARGE_SOURCE_BYTES
                        && !job.pending_reported && wait >= SLOW_COMPILE_POLL {
                        job.pending_reported = true;
                        pending_notice = Some((job.source_len, wait.as_millis()));
                    }
                    Work::Pending
                }
            },
        }
    };
    if let Some((source_len, wait_ms)) = pending_notice {
        trace::info(&format!("loadstring async pending job={id} source_bytes={source_len} wait_ms={wait_ms}"));
    }
    match work {
        Work::Missing => {
            fs_base.restore();
            push_compile_done_error(lua_state, "loadstring job is unavailable")
        },
        Work::Pending => {
            fs_base.restore();
            push_bool(lua_state, false)
        },
        Work::Compiled { generation, chunk, source_len, created_at, ready_at, result } => {
            if source_len >= LARGE_SOURCE_BYTES {
                trace::info(&format!(
                    "loadstring async ready job={id} source_bytes={source_len} worker_ready_ms={} caller_wait_ms={} ok={}",
                    ready_at.saturating_duration_since(created_at).as_millis(),
                    created_at.elapsed().as_millis(), result.is_ok()));
            }
            let (live, context) = match current_loader(generation) {
                Ok(session) => session,
                Err(error) => {
                    remove_compile_job(id);
                    fs_base.restore();
                    return push_compile_done_error(lua_state, &error);
                },
            };
            let bytecode = match result {
                Ok(bytecode) => bytecode,
                Err(error) => {
                    remove_compile_job(id);
                    fs_base.restore();
                    return push_compile_done_error(lua_state, &format_compile_error(&chunk, error));
                },
            };
            fs_base.restore();
            if push_bool(lua_state, true) != 1 {
                remove_compile_job(id);
                return 0;
            }
            let started = Instant::now();
            if let Err(error) = guest::exec::load_into_state(&live, lua_state, &bytecode, &chunk) {
                trace::warn(&format!("loadstring async load failed job={id}: {error}"));
                remove_compile_job(id);
                return 1 + push_load_error(lua_state, &error);
            }
            let tag = match guest::exec::ProgressiveLoadedTag::begin(lua_state, context, live.image_base) {
                Ok(tag) => tag,
                Err(error) => {
                    trace::warn(&format!("loadstring progressive begin failed job={id}: {error}"));
                    remove_compile_job(id);
                    if !discard_loaded_closure(lua_state) { return 0; }
                    return 1 + push_load_error(lua_state, &error);
                },
            };
            if source_len >= LARGE_SOURCE_BYTES {
                trace::info(&format!(
                    "loadstring progressive load job={id} source_bytes={source_len} bytecode_bytes={} setup_ms={} incremental={}",
                    bytecode.len(), started.elapsed().as_millis(), tag.is_some()));
            }
            let Some(mut tag) = tag else {
                remove_compile_job(id);
                return 2;                                                                  
            };
            let Some(top) = read_ptr(lua_state + LS_TOP) else { remove_compile_job(id); return 0; };
            let Some(function_slot) = top.checked_sub(TVALUE_STRIDE) else { remove_compile_job(id); return 0; };
            let Some(status_slot) = function_slot.checked_sub(TVALUE_STRIDE) else { remove_compile_job(id); return 0; };
            let closure = read_ptr(function_slot).filter(|&ptr| plausible_ptr(ptr));
            if read_u32(function_slot + 12) != Some(TAG_FUNCTION) || closure.is_none()
                || !set_bool_slot(status_slot, false) {
                let _ = tag.cancel();
                remove_compile_job(id);
                if !discard_loaded_closure(lua_state) { return 0; }
                return 1 + push_load_error(lua_state, "loadstring could not retain its loaded closure");
            }
            let progress = ProgressiveLoad {
                closure: closure.unwrap(), tag, steps: 0, max_step: Duration::ZERO,
            };
            let stored = {
                let mut jobs = compile_jobs().lock().unwrap_or_else(|p| p.into_inner());
                match jobs.entries.get_mut(&id) {
                    Some(job) if job.generation == generation && job.tagging.is_none() => {
                        job.tagging = Some(progress);
                        true
                    },
                    _ => false,
                }
            };
            if !stored {
                                                                            
                                                                               
                                                                                 
                if !discard_loaded_closure(lua_state) { return 0; }
                if !set_bool_slot(status_slot, true) { return 0; }
                return 1 + push_load_error(lua_state, "loadstring session changed while tagging");
            }
            2                          
        },
        Work::Tagging { generation, source_len, mut progress } => {
            let (live, _) = match current_loader(generation) {
                Ok(session) => session,
                Err(error) => {
                    remove_compile_job(id);
                    fs_base.restore();
                    return push_compile_done_error(lua_state, &error);
                },
            };
            let function_slot = slot(lua_state, 2);
            if live.data_model_generation != generation
                || function_slot.and_then(|slot| read_u32(slot + 12)) != Some(TAG_FUNCTION)
                || function_slot.and_then(read_ptr) != Some(progress.closure) {
                remove_compile_job(id);
                fs_base.restore();
                return push_compile_done_error(lua_state, "loadstring pending closure changed");
            }
            fs_base.restore();
            let started = Instant::now();
            let result = progress.tag.step(lua_state, function_slot.unwrap(), TAG_STEP_BUDGET);
            progress.steps = progress.steps.saturating_add(1);
            progress.max_step = progress.max_step.max(started.elapsed());
            match result {
                Ok(true) => {
                    remove_compile_job(id);
                    if source_len >= LARGE_SOURCE_BYTES {
                        trace::info(&format!(
                            "loadstring progressive tag complete job={id} steps={} max_step_us={}",
                            progress.steps, progress.max_step.as_micros()));
                    }
                    push_bool(lua_state, true)
                },
                Ok(false) => {
                    let stored = {
                        let mut jobs = compile_jobs().lock().unwrap_or_else(|p| p.into_inner());
                        match jobs.entries.get_mut(&id) {
                            Some(job) if job.generation == generation => {
                                job.tagging = Some(progress);
                                true
                            },
                            _ => false,
                        }
                    };
                    if stored { push_bool(lua_state, false) }
                    else { push_compile_done_error(lua_state, "loadstring session changed while tagging") }
                },
                Err(error) => {
                    let rollback = progress.tag.cancel().err();
                    remove_compile_job(id);
                    let reason = rollback.map_or(error.clone(), |rollback| format!("{error}; rollback failed: {rollback}"));
                    trace::warn(&format!("loadstring progressive tag failed job={id}: {reason}"));
                    push_compile_done_error(lua_state, &reason)
                },
            }
        },
    }
}

unsafe extern "sysv64" fn loadstring(lua_state: usize) -> i32 {
    let fs_base = GuestFsRestore::new();
    let source = bytes_arg(lua_state, 1);
    let chunk = chunk_arg(lua_state, source.as_deref());
    fs_base.restore();
    match source {
        Some(source) => load_source(lua_state, &source, &chunk, "raw_loadstring"),
        None => push_load_error(lua_state, "loadstring expects a source string"),
    }
}

unsafe extern "sysv64" fn loadfile(lua_state: usize) -> i32 {
    let fs_base = GuestFsRestore::new();
    let path_text = bytes_arg(lua_state, 1)
        .and_then(|bytes| nul_terminated_text(&bytes).map(str::to_string));
    let source = checked_path_arg(lua_state, false)
        .and_then(|path| read_file_bounded(&path, MAX_SCRIPT_BYTES, "loadfile"));
    fs_base.restore();
    match source {
        // Lua's loadfile names the chunk after the path it was given.
        Ok(source) => {
            let chunk = path_text.map_or_else(|| "loadfile".to_string(), |path| format!("@{path}"));
            load_source(lua_state, &source, &chunk, "raw_loadfile")
        }
        Err(error) => push_load_error(lua_state, &error),
    }
}

pub fn register() -> Result<(), String> {
    let fs_base = GuestFsRestore::new();
    fs::create_dir_all(workspace()).map_err(|error| io_error("create executor workspace", error))?;
    fs_base.restore();
    let snapshot = guest::exec::ready_snapshot()?;
    IMAGE_BASE.get_or_init(|| snapshot.image_base);
    let context = guest::exec::DeferredTagContext {
        generation: snapshot.data_model_generation,
        root_lua_state: snapshot.lua_state,
        global_state: read_ptr(snapshot.lua_state + LS_GLOBAL)
            .filter(|&ptr| plausible_ptr(ptr))
            .ok_or("guest global state is unreadable")?,
        executor_globals: read_ptr(snapshot.lua_state + LS_GLOBALS)
            .filter(|&ptr| plausible_ptr(ptr))
            .ok_or("executor global table is unreadable")?,
    };
    let functions: &[(&str, GuestCallback)] = &[
        ("__synx_isfolder_raw", isfolder), ("__synx_isfile_raw", isfile), ("__synx_makefolder_raw", makefolder),
        ("__synx_delfolder_raw", delfolder), ("__synx_delfile_raw", delfile), ("__synx_writefile_raw", writefile),
        ("__synx_appendfile_raw", appendfile), ("__synx_readfile_raw", readfile),
        ("__synx_getfilesize_raw", getfilesize), ("__synx_renamefile_raw", renamefile),
        ("__synx_movefile_raw", movefile), ("__synx_copyfile_raw", copyfile),
        ("__synx_listfiles_raw", listfiles_raw),
        ("__synx_loadstring_raw", loadstring), ("__synx_loadfile_raw", loadfile),
        ("__synx_compile_start_raw", compile_start), ("__synx_compile_poll_raw", compile_poll),
        ("loadstring", loadstring), ("loadfile", loadfile),
    ];
    guest::exec::with_guest_fs(|| unsafe {
        let push: PushCClosure = std::mem::transmute(snapshot.image_base + PUSH_CCLOSURE_RVA);
        let set: SetField = std::mem::transmute(snapshot.image_base + SET_FIELD_RVA);
        for (name, callback) in functions {
            let c_name = CString::new(*name).map_err(|error| error.to_string())?;
            push(snapshot.lua_state, *callback, c_name.as_ptr(), 0, 0);
            set(snapshot.lua_state, LUA_GLOBALSINDEX, c_name.as_ptr());
        }
        Ok::<(), String>(())
    })?;
    support::install(snapshot.image_base, snapshot.lua_state)?;
    let mut callbacks = support::Callbacks::new()
        .ok_or("filesystem callback thunk is unavailable")?;
    callbacks.publish(snapshot.lua_state, "copyfile", copyfile_api)
        .ok_or("copyfile callback could not be installed")?;
                                                                               
    compile_jobs().lock().unwrap_or_else(|poison| poison.into_inner()).entries.clear();
    *LOADER_SESSION.lock().unwrap_or_else(|poison| poison.into_inner()) =
        Some((snapshot, context));
    Ok(())
}

            
           
                 

           
                                      
                                                                                             
                                                                                     
                                                                  
         
     

           
                                                               
                                     
                                                                                     
                                                                      
         
                                                                                                
                                                                                     
         
                                                                            
     

                            

                  
                          
                                                                                                                
                                                                                                                 
                                               
                      
         
     

                           
                            
                                                              
                                                                       
                                                                
                                                                                                         
                                                  
         
     

           
                                                              
                                     
                                                           
                                                  
                                                   
                                                     
                                                    
                                                                                      
                                                
                                                   
                                               
                                                     
                                                                 
                                                                          
                                                  
                                                  
                                                                       
     

           
                                                             
                                                                           
                                                                
                                    
                                                           
                                            
                                                             
                                                 
                                               
                                                                        
                                                     
                                                        
                                    
                                   
                                                                       
                                 
                                                                                                   

                                            
                                                                                              
                                                                                
                                       
                                  
                                           

                                            
                                                                                
                                                                               
     

           
                                                                    
                                     
                                                 
                                            
                                                                               
                                                                          
                                                          
                                                                                                     
                                                          
                                                              
                                                                                                
                                                                                   
                                                                                   
     

           
                                      
                                                                                                                                        
     
 

/// Filesystem forwards and their async aliases.
///
/// Startup stage `filesystem_api`; the shared prelude state is in scope.
pub(crate) const PRELUDE_API_SOURCE: &str = r#"publish("readfile", function(path)
    return synx.native("readfile", path)
end)

publish("writefile", function(path, contents)
    return synx.native("writefile", path, contents)
end)

publish("appendfile", function(path, contents)
    return synx.native("appendfile", path, contents)
end)

publish("appendfileasync", function(path, contents)
    task.wait()
    return appendfile(path, contents)
end)

publish("isfile", function(path)
    return synx.native("isfile", path)
end)

publish("isfolder", function(path)
    return synx.native("isfolder", path)
end)

publish("makefolder", function(path)
    return synx.native("makefolder", path)
end)

publish("delfile", function(path)
    return synx.native("delfile", path)
end)

publish("delfolder", function(path)
    return synx.native("delfolder", path)
end)

publish("listfiles", function(path)
    return synx.native("listfiles", path)
end)

publish("getfilesize", function(path)
    return synx.native("getfilesize", path)
end)

publish("renamefile", function(old_path, new_path)
    return synx.native("renamefile", old_path, new_path)
end)

publish("movefile", function(old_path, new_path)
    return synx.native("movefile", old_path, new_path)
end)

publish("loadfile", function(path)
    local contents = readfile(path)
    local compiled, error_ = loadstring(contents, "=" .. tostring(path))
    if compiled == nil then
        error(error_, 2)
    end
    return compiled
end)

publish("loadfileasync", function(path)
    task.wait()
    return loadfile(path)
end)

publish("readfileasync", function(path)
    task.wait()
    return readfile(path)
end)

publish("writefileasync", function(path, contents)
    task.wait()
    return writefile(path, contents)
end)

publish("dofile", function(path)
    return loadfile(path)()
end)

publish("getcustomasset", function(path)
    assert(type(path) == "string", "getcustomasset expects a workspace path")
    local content = synx.native("getcustomasset", path)
    assert(type(content) == "string", "getcustomasset could not stage the workspace file")
    return content
end)

getsynasset = getcustomasset"#;

#[cfg(test)]
mod tests {
    use super::{checked_length, chunk_id, format_compile_error, read_file_bounded,
        select_chunk_name, MAX_SCRIPT_BYTES};

    #[test]
    fn payload_length_accepts_the_cap_and_refuses_one_more() {
        assert_eq!(MAX_SCRIPT_BYTES, 256 * 1024 * 1024);
        assert_eq!(checked_length(0, MAX_SCRIPT_BYTES), Some(0));
        assert_eq!(
            checked_length(MAX_SCRIPT_BYTES as u32, MAX_SCRIPT_BYTES),
            Some(MAX_SCRIPT_BYTES)
        );
        assert_eq!(checked_length(MAX_SCRIPT_BYTES as u32 + 1, MAX_SCRIPT_BYTES), None);
        // A corrupted length field is refused, not wrapped or truncated.
        assert_eq!(checked_length(u32::MAX, MAX_SCRIPT_BYTES), None);
    }

    #[test]
    fn bounded_file_reads_refuse_one_byte_over_the_limit() {
        use std::sync::atomic::{AtomicU32, Ordering};
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let path = std::env::temp_dir().join(format!(
            "synx-fs-bound-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::SeqCst)
        ));
        std::fs::write(&path, b"12345").unwrap();
        assert_eq!(read_file_bounded(&path, 5, "readfile").unwrap(), b"12345");
        assert_eq!(
            read_file_bounded(&path, 4, "readfile").unwrap_err(),
            "file is too large"
        );
        assert_eq!(read_file_bounded(&path, MAX_SCRIPT_BYTES, "readfile").unwrap().len(), 5);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn chunk_id_matches_luau_short_src() {
        assert_eq!(chunk_id("=short"), "short");
        assert_eq!(chunk_id("@short"), "short");
        assert_eq!(chunk_id("hello world"), "[string \"hello world\"]");
        // Luau appends the ellipsis whenever anything follows the first line.
        assert_eq!(chunk_id("first line\nsecond"), "[string \"first line...\"]");
        assert_eq!(chunk_id(""), "[string \"\"]");
        // '=' keeps the beginning, '@' keeps the end, a plain name stops at 241.
        let long = "x".repeat(600);
        let equals = chunk_id(&format!("={long}"));
        assert_eq!(equals.len(), 255);
        assert!(equals.starts_with("xxx"));
        let at = chunk_id(&format!("@{long}"));
        assert_eq!(at.len(), 255);
        assert!(at.starts_with("...") && at.ends_with("xxx"));
        let plain = chunk_id(&long);
        assert_eq!(plain.len(), 255);
        assert!(plain.starts_with("[string \"") && plain.ends_with("...\"]"));
    }

    #[test]
    fn chunk_names_follow_stock_loadstring() {
        assert_eq!(select_chunk_name(Some("CustomChunk"), Some(b"return 1")), "CustomChunk");
        assert_eq!(select_chunk_name(None, Some(b"return 1")), "return 1");
        assert_eq!(select_chunk_name(None, Some(b"first\0rest")), "first");
        assert_eq!(select_chunk_name(None, Some(b"")), "");
        assert_eq!(select_chunk_name(None, Some(&[0xff, 0xfe])), "loadstring");
        assert_eq!(select_chunk_name(None, None), "loadstring");
    }

    #[test]
    fn compile_errors_carry_the_stock_short_src() {
        assert_eq!(format_compile_error("nope", ":1: boom".into()), "[string \"nope\"]:1: boom");
        assert_eq!(format_compile_error("=Custom", ":1: boom".into()), "Custom:1: boom");
        assert_eq!(format_compile_error("@dir/file.lua", ":1: boom".into()), "dir/file.lua:1: boom");
        assert_eq!(format_compile_error("=Custom", "Custom:1: boom".into()), "Custom:1: boom");
    }
}

/// Former `-- @wrapper fs.LISTFILES_WRAPPER` block, now owned by this module.
pub(crate) const LISTFILES_SOURCE: &str = r#"local listfiles_raw = __synx_listfiles_raw
local function checked(raw, ...)
    local value, reason = raw(...)
    if value == nil then error(reason or "filesystem operation failed", 3) end
    return value
end
local read_raw, write_raw, append_raw = __synx_readfile_raw, __synx_writefile_raw, __synx_appendfile_raw
local file_raw, folder_raw = __synx_isfile_raw, __synx_isfolder_raw
local mkdir_raw, unlink_raw, rmdir_raw = __synx_makefolder_raw, __synx_delfile_raw, __synx_delfolder_raw
local size_raw, rename_raw, move_raw = __synx_getfilesize_raw, __synx_renamefile_raw, __synx_movefile_raw
assert(type(size_raw) == "function" and type(rename_raw) == "function"
    and type(move_raw) == "function", "filesystem metadata registration failed")
function readfile(path) return checked(read_raw, path) end
function writefile(path, data) checked(write_raw, path, data) end
function appendfile(path, data) checked(append_raw, path, data) end
function isfile(path) return checked(file_raw, path) end
function isfolder(path) return checked(folder_raw, path) end
function makefolder(path) checked(mkdir_raw, path) end
function delfile(path) checked(unlink_raw, path) end
function delfolder(path) checked(rmdir_raw, path) end
function getfilesize(path) return checked(size_raw, path) end
function renamefile(old_path, new_path)
    if type(old_path) == "string" and type(new_path) == "string" and
        not string.find(new_path, "[/\\]") then
        local folder = string.match(old_path, "^(.*)[/\\][^/\\]+$")
        if folder then new_path = folder .. "/" .. new_path end
    end
    checked(rename_raw, old_path, new_path)
end
function movefile(old_path, new_path) checked(move_raw, old_path, new_path) end
function listfiles(path, recursive)
    local result = {}
    local function collect(folder)
        local entries = {}
        for entry in string.gmatch(checked(listfiles_raw, folder), "[^%z]+") do
            entries[#entries + 1] = entry
        end
        for _, entry in ipairs(entries) do
            result[#result + 1] = entry
            if recursive == true then
                local ok, is_folder = pcall(isfolder, entry)
                if ok and is_folder then
                    local ok2, nested = pcall(listfiles, entry, true)
                    if ok2 and type(nested) == "table" then
                        for _, child in ipairs(nested) do result[#result + 1] = child end
                    end
                end
            end
        end
    end
    collect(path)
    return result
end
function writecustomasset(path, data)
    writefile(path, data)
    return getcustomasset(path)
end
openfiledialog = openfiledialog or function(options) return nil end
savefiledialog = savefiledialog or function(content, options) return nil end
function dofile(path)
    local compiled, reason = loadfile(path)
    if not compiled then error(reason, 2) end
    return compiled()
end"#;

/// Former `-- @wrapper fs.LOADSTRING_WRAPPER` block, now owned by this module.
pub(crate) const LOADSTRING_SOURCE: &str = r#"-- Keep in step with the executor's MAX_SCRIPT_BYTES.
local MAX_SCRIPT_BYTES = 256 * 1024 * 1024
local loadstring_raw = __synx_loadstring_raw
local loadfile_raw = __synx_loadfile_raw
local readfile_raw = __synx_readfile_raw
local compile_start = __synx_compile_start_raw
local compile_poll = __synx_compile_poll_raw
local owner_info = debug and debug.info
assert(type(loadstring_raw) == "function" and type(loadfile_raw) == "function"
    and type(compile_start) == "function" and type(compile_poll) == "function",
    "loadstring compiler registration failed")

local function can_yield_for_compile()
    if type(task) ~= "table" or type(task.wait) ~= "function"
        or not coroutine.isyieldable() then return false end
    local environment = getgenv()
    local owns_thread = rawget(environment, "checkcaller")
    if type(owns_thread) == "function" then
        local ok, owned = pcall(owns_thread)
        if ok and owned then return true end
    end
                                                                              
                                                                              
    local owns_closure = rawget(environment, "isexecutorclosure")
    if type(owner_info) ~= "function" or type(owns_closure) ~= "function" then
        return false
    end
    local caller = owner_info(4, "f")
    if type(caller) ~= "function" then return false end
    local checked, owned = pcall(owns_closure, caller)
    return checked and owned == true
end

                                                                         
                                                                                 
function loadstring(source, chunk_name)
    if type(source) ~= "string" or #source < 16384 or not can_yield_for_compile() then
        return loadstring_raw(source, chunk_name)
    end
    local job, reason = compile_start(source, chunk_name)
    while job == false do
        task.wait()
        job, reason = compile_start(source, chunk_name)
    end
    if job == nil then return nil, reason end
                                                                             
                                                                         
                                                                        
    local pending_closure
    while true do
        local done, compiled, compile_error = compile_poll(job, pending_closure)
        if compiled ~= nil then
            assert(type(compiled) == "function", "loadstring returned an invalid closure")
            assert(pending_closure == nil or pending_closure == compiled,
                "loadstring pending closure changed")
            pending_closure = compiled
        end
        if done then
            if compile_error ~= nil then return nil, compile_error end
            if pending_closure ~= nil then return pending_closure end
            return nil, "loadstring returned no closure"
        end
        task.wait()
    end
end

function loadfile(path)
    if not can_yield_for_compile() then return loadfile_raw(path) end
    local source, reason = readfile_raw(path)
    if source == nil then
        if type(reason) == "string" and string.sub(reason, 1, 9) == "readfile:" then
            reason = "loadfile:" .. string.sub(reason, 10)
        end
        return nil, reason
    end
    if #source > MAX_SCRIPT_BYTES then return nil, "file is too large" end
    return loadstring(source, "loadfile")
end"#;