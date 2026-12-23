                                          

use std::arch::asm;
use std::collections::HashMap;
use std::ffi::{c_char, c_void, CString};
use std::ptr::{null, null_mut};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use guest::layout::{LS_BASE, LS_TOP, TAG_BOOLEAN, TAG_FUNCTION, TAG_NIL, TAG_NUMBER, TAG_STRING,
    TAG_TABLE, TSTRING_DATA, TSTRING_LEN, TVALUE_STRIDE};
use guest::memory::{read_ptr, read_u32, read_window, write_ptr, write_raw};

use crate::logging::trace;
use crate::native::support;

use super::last_winhttp_error;

const PUSH_CCLOSURE_RVA: usize = 0x236_554f;
const SET_FIELD_RVA: usize = 0x236_4694;
const PUSH_LSTRING_RVA: usize = 0x236_4f3d;
const LUA_GLOBALSINDEX: i32 = -10002;
const MAX_BODY: usize = 8 * 1024 * 1024;
const MAX_HEADERS: usize = 64 * 1024;
const MAX_PENDING_REQUESTS: usize = 16;
const MAX_REQUEST_ID: u64 = 1 << 52;
const COMPLETED_REAP_GRACE: Duration = Duration::from_secs(60);
const MAX_URL_BYTES: usize = 8192;
const MAX_METHOD_BYTES: usize = 256;
const SECURE: u32 = 0x0080_0000;
const ACCESS_NO_PROXY: u32 = 1;
const ACCESS_AUTOMATIC_PROXY: u32 = 4;
const HTTP_QUERY_STATUS_CODE: u32 = 19;
const HTTP_QUERY_RAW_HEADERS_CRLF: u32 = 22;
const HTTP_QUERY_FLAG_NUMBER: u32 = 0x2000_0000;
const HTTP_QUERY_STATUS_TEXT: u32 = 20;
const HTTP_QUERY_CONTENT_LENGTH: u32 = 5;
const OPTION_DECOMPRESSION: u32 = 118;
const MODULE_PIN_FLAGS: u32 = 0x0000_0004 | 0x0000_0001;
// WinHTTP timeout arguments are resolve, connect, send, receive in ms.
// Receive covers the whole response read, so keep it generous; cancellation
// still works because the Lua poll path can retire the job at any time.
const TIMEOUT_RESOLVE_MS: i32 = 5_000;
const TIMEOUT_CONNECT_MS: i32 = 15_000;
const TIMEOUT_SEND_MS: i32 = 30_000;
const TIMEOUT_RECEIVE_MS: i32 = 60_000;


                                                                       
                                                                            
                                                                              

#[link(name = "winhttp")]
unsafe extern "system" {
    fn WinHttpOpen(agent: *const u16, access: u32, proxy: *const u16, bypass: *const u16, flags: u32) -> usize;
    fn WinHttpConnect(session: usize, host: *const u16, port: u16, reserved: u32) -> usize;
    fn WinHttpOpenRequest(connect: usize, method: *const u16, path: *const u16, version: *const u16, referrer: *const u16, accept: *const *const u16, flags: u32) -> usize;
    fn WinHttpSetTimeouts(handle: usize, resolve: i32, connect: i32, send: i32, receive: i32) -> i32;
    fn WinHttpSetOption(handle: usize, option: u32, buffer: *const c_void, length: u32) -> i32;
    fn WinHttpSendRequest(handle: usize, headers: *const u16, headers_len: u32, body: *const c_void, body_len: u32, total_len: u32, context: usize) -> i32;
    fn WinHttpReceiveResponse(handle: usize, reserved: *mut c_void) -> i32;
    fn WinHttpQueryHeaders(handle: usize, level: u32, name: *const u16, buffer: *mut c_void, len: *mut u32, index: *mut u32) -> i32;
    fn WinHttpReadData(handle: usize, buffer: *mut c_void, len: u32, read: *mut u32) -> i32;
    fn WinHttpCloseHandle(handle: usize) -> i32;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetModuleHandleExW(flags: u32, address: *const u16, module: *mut usize) -> i32;
}

static MODULE_PIN: OnceLock<Result<(), String>> = OnceLock::new();
fn pin_executor_module() -> Result<(), String> {
    MODULE_PIN.get_or_init(|| {
        let mut module = 0usize;
                                                                                
                                                                           
        let ok = unsafe { GetModuleHandleExW(MODULE_PIN_FLAGS,
            pin_executor_module as *const () as *const u16, &mut module) };
        if ok != 0 && module != 0 { return Ok(()); }
        // A memory-mapped executor is not registered with the Windows loader, so
        // GetModuleHandleExW cannot pin it; our mapping is never unloaded.
        if !crate::module().is_null() { return Ok(()); }
        Err(format!("could not pin HTTP worker module: {}", std::io::Error::last_os_error()))
    }).clone()
}

fn wide(text: &str) -> Vec<u16> { text.encode_utf16().chain(std::iter::once(0)).collect() }
struct Handle(usize);
impl Handle {
    fn new(value: usize) -> Result<Self, String> {
        if value == 0 { Err(last_winhttp_error()) } else { Ok(Self(value)) }
    }
}
impl Drop for Handle { fn drop(&mut self) { unsafe { WinHttpCloseHandle(self.0); } } }
fn check(success: i32) -> Result<(), String> {
    if success != 0 { Ok(()) } else { Err(last_winhttp_error()) }
}

struct UrlParts { secure: bool, host: String, port: u16, path: String }
fn session_access_type(host: &str) -> u32 {
    if host == "127.0.0.1" || host == "::1" || host.eq_ignore_ascii_case("localhost") {
        ACCESS_NO_PROXY
    } else {
        ACCESS_AUTOMATIC_PROXY
    }
}
fn parse_url(url: &str) -> Result<UrlParts, String> {
    if url.len() > 8192 || url.bytes().any(|b| b <= 0x20 || b == 0x7f) || url.contains('\\') {
        return Err("invalid HTTP URL".into());
    }
    let url = url.split('#').next().unwrap_or(url);
    let (scheme, rest) = url.split_once("://").ok_or("HTTP URL requires a scheme")?;
    let secure = match scheme.to_ascii_lowercase().as_str() {
        "https" => true, "http" => false, _ => return Err("only HTTP and HTTPS URLs are allowed".into()),
    };
    let end = rest.find(['/', '?']).unwrap_or(rest.len());
    let authority = &rest[..end];
    if authority.is_empty() || authority.contains('@') || authority.contains('\\') {
        return Err("invalid HTTP host".into());
    }
    let (host, port) = if authority.starts_with('[') {
        let close = authority.find(']').ok_or("invalid IPv6 host")?;
        let host = &authority[1..close];
        host.parse::<std::net::Ipv6Addr>().map_err(|_| "invalid IPv6 host")?;
        let suffix = &authority[close + 1..];
        let port = if suffix.is_empty() { None } else { Some(suffix.strip_prefix(':').ok_or("invalid port")?) };
        (host, port)
    } else {
        match authority.rsplit_once(':') {
            Some((host, port)) => (host, Some(port)), None => (authority, None),
        }
    };
    if host.is_empty() || host.contains(':') && !authority.starts_with('[') || host.contains(['/', '[', ']']) {
        return Err("invalid HTTP host".into());
    }
    let port = match port {
        Some(value) => value.parse::<u16>().ok().filter(|&p| p != 0).ok_or("invalid HTTP port")?,
        None if secure => 443,
        None => 80,
    };
    let suffix = &rest[end..];
    let path = if suffix.is_empty() { "/".to_string() }
        else if suffix.starts_with('?') { format!("/{suffix}") }
        else { suffix.to_string() };
    Ok(UrlParts { secure, host: host.to_string(), port, path })
}

struct Response { status: u32, status_message: String, body: Vec<u8>, headers: String }
struct Request { url: String, method: String, body: Vec<u8>, headers: String }
struct HttpJob {
    result: Arc<Mutex<Option<FinishedResponse>>>,
    worker: JoinHandle<()>,
}
struct FinishedResponse {
    completed_at: Instant,
    response: Result<Response, String>,
}
struct HttpRegistry {
    next_id: u64,
    generation: u64,
    jobs: HashMap<u64, HttpJob>,
    retired: Vec<JoinHandle<()>>,
    stopped: bool,
}
enum PollResult { Invalid, Pending, Completed(Result<Response, String>) }

impl HttpRegistry {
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

    fn retire(&mut self, job: HttpJob) {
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

    fn start(&mut self, request: Request) -> Result<u64, String> {
        if self.stopped { return Err("HTTP worker is stopping".into()); }
        self.reap_retired();
        self.reap_expired_completed(Instant::now(), None);
        if self.jobs.len() + self.retired.len() >= MAX_PENDING_REQUESTS {
            return Err("too many pending HTTP requests".into());
        }
        if self.next_id > MAX_REQUEST_ID {
            return Err("HTTP request handle limit reached".into());
        }
        validate_request(&request)?;
        pin_executor_module()?;
        let result = Arc::new(Mutex::new(None));
        let worker_result = Arc::clone(&result);
        let worker = std::thread::Builder::new().name("synapse-http".into())
            .spawn(move || {
                let response = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    send_request(&request.url, &request.method, &request.body, &request.headers)
                })).unwrap_or_else(|_| Err("HTTP worker failed".into()));
                *worker_result.lock().unwrap_or_else(|poison| poison.into_inner()) =
                    Some(FinishedResponse { completed_at: Instant::now(), response });
            }).map_err(|error| format!("HTTP worker could not start: {error}"))?;
        let id = self.next_id;
        self.next_id += 1;
        self.jobs.insert(id, HttpJob { result, worker });
        Ok(id)
    }

    fn poll(&mut self, id: u64) -> PollResult {
        self.reap_retired();
        self.reap_expired_completed(Instant::now(), Some(id));
        let Some(job) = self.jobs.get(&id) else { return PollResult::Invalid; };
        let response = job.result.lock().unwrap_or_else(|poison| poison.into_inner()).take();
        let Some(response) = response else { return PollResult::Pending; };
        let job = self.jobs.remove(&id).expect("checked HTTP job");
        self.retire(job);
        PollResult::Completed(response.response)
    }

    fn cancel(&mut self, id: u64) {
        if let Some(job) = self.jobs.remove(&id) { self.retire(job); }
        self.reap_retired();
    }

}

static HTTP_JOBS: OnceLock<Mutex<HttpRegistry>> = OnceLock::new();
fn jobs() -> &'static Mutex<HttpRegistry> {
    HTTP_JOBS.get_or_init(|| Mutex::new(HttpRegistry::new()))
}

fn validate_request(request: &Request) -> Result<(), String> {
    parse_url(&request.url)?;
    if request.body.len() > MAX_BODY || request.headers.len() > MAX_HEADERS || !is_token(&request.method) {
        return Err("invalid HTTP method, body, or headers".into());
    }
    if !valid_headers(&request.headers) { return Err("invalid HTTP headers".into()); }
    Ok(())
}
fn is_token(value: &str) -> bool {
    !value.is_empty() && value.bytes().all(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b))
}
fn valid_headers(headers: &str) -> bool {
    headers.is_empty() || headers.split("\r\n").all(|line| {
        let Some((name, value)) = line.split_once(':') else { return false; };
        is_token(name) && value.bytes().all(|b| b >= 0x20 && b != 0x7f || b == b'\t')
    })
}
fn query_header(request: usize, level: u32) -> Result<String, String> {
    let mut length = 0u32;
    unsafe { WinHttpQueryHeaders(request, level, null(), null_mut(), &mut length, null_mut()); }
    if length == 0 { return Ok(String::new()); }
    if length as usize > MAX_HEADERS * 2 { return Err("HTTP response headers are too large".into()); }
    let mut buffer = vec![0u16; length as usize / 2 + 1];
    check(unsafe { WinHttpQueryHeaders(request, level, null(), buffer.as_mut_ptr().cast(), &mut length, null_mut()) })?;
    Ok(String::from_utf16_lossy(&buffer[..length as usize / 2]).trim_end_matches('\0').to_owned())
}
fn declared_content_length(request: usize) -> Option<u64> {
    query_header(request, HTTP_QUERY_CONTENT_LENGTH).ok()?
        .trim().parse::<u64>().ok()
}

/// A body shorter than its declared Content-Length is a refused order: the
/// loader that receives it trusts its own length fields and decodes past the
/// end of the truncated blob.
fn check_body_length(declared: Option<u64>, received: usize) -> Result<(), String> {
    match declared {
        Some(declared) if declared != received as u64 => Err(format!(
            "HTTP response body is short: received {received} of {declared} declared bytes")),
        _ => Ok(()),
    }
}

fn send_request(url: &str, method: &str, body: &[u8], headers: &str) -> Result<Response, String> {
    let url = parse_url(url)?;
    if body.len() > MAX_BODY || headers.len() > MAX_HEADERS || !is_token(method) {
        return Err("invalid HTTP method, body, or headers".into());
    }
    if !valid_headers(headers) {
        return Err("invalid HTTP headers".into());
    }
    // Luarmor's second stage only serves the real loader to the Roblox client
    // agent; any other User-Agent gets a chunk that kicks the player as an
    // unsupported executor. Match the agent Roblox's own HttpGet sends.
    let session = Handle::new(unsafe { WinHttpOpen(wide("Roblox/WinInet").as_ptr(),
        session_access_type(&url.host), null(), null(), 0) })?;
    check(unsafe { WinHttpSetTimeouts(session.0, TIMEOUT_RESOLVE_MS,
        TIMEOUT_CONNECT_MS, TIMEOUT_SEND_MS, TIMEOUT_RECEIVE_MS) })?;
    let connection = Handle::new(unsafe { WinHttpConnect(session.0, wide(&url.host).as_ptr(), url.port, 0) })?;
    let request = Handle::new(unsafe { WinHttpOpenRequest(connection.0, wide(method).as_ptr(), wide(&url.path).as_ptr(), null(), null(), null(), if url.secure { SECURE } else { 0 }) })?;
    let decompression = 3u32;                       
    check(unsafe { WinHttpSetOption(request.0, OPTION_DECOMPRESSION, (&decompression as *const u32).cast(), 4) })?;
    let header_wide = wide(headers);
    check(unsafe { WinHttpSendRequest(request.0,
        if headers.is_empty() { null() } else { header_wide.as_ptr() },
        if headers.is_empty() { 0 } else { (header_wide.len() - 1) as u32 },
        if body.is_empty() { null() } else { body.as_ptr() as *const c_void },
        body.len() as u32, body.len() as u32, 0) })?;
    check(unsafe { WinHttpReceiveResponse(request.0, null_mut()) })?;
    let mut status = 0u32;
    let mut status_len = 4u32;
    check(unsafe { WinHttpQueryHeaders(request.0, HTTP_QUERY_STATUS_CODE | HTTP_QUERY_FLAG_NUMBER,
        null(), &mut status as *mut u32 as *mut c_void, &mut status_len, null_mut()) })?;
    let raw_headers = query_header(request.0, HTTP_QUERY_RAW_HEADERS_CRLF)?;
    let status_message = query_header(request.0, HTTP_QUERY_STATUS_TEXT)?;
    let mut output = Vec::new();
    loop {
        let mut chunk = [0u8; 16 * 1024];
        let mut read = 0u32;
        check(unsafe { WinHttpReadData(request.0, chunk.as_mut_ptr() as *mut c_void, chunk.len() as u32, &mut read) })?;
        if read == 0 { break; }
        if output.len() + read as usize > MAX_BODY { return Err("HTTP response is too large".into()); }
        output.extend_from_slice(&chunk[..read as usize]);
    }
    // WinHTTP decompresses the body when Content-Encoding is present, so the
    // declared length only describes the bytes it hands us for identity
    // responses; chunked responses declare no length at all. HEAD/204/304
    // legitimately declare a length without a body.
    let lowered = raw_headers.to_ascii_lowercase();
    let framed = lowered.contains("\r\ncontent-encoding:") || lowered.contains("\r\ntransfer-encoding:");
    if !framed && !method.eq_ignore_ascii_case("HEAD") && status != 204 && status != 304 {
        let declared = declared_content_length(request.0);
        if let Err(reason) = check_body_length(declared, output.len()) {
            trace::warn(&format!("HTTP body length mismatch: declared={:?} received={}", declared, output.len()));
            return Err(reason);
        }
    }
    Ok(Response { status, status_message, body: output, headers: raw_headers })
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

fn string_arg(lua_state: usize, index: usize, limit: usize) -> Option<Vec<u8>> {
    let base = read_ptr(lua_state + LS_BASE)?;
    let top = read_ptr(lua_state + LS_TOP)?;
    let slot = base.checked_add((index - 1).checked_mul(TVALUE_STRIDE)?)?;
    if top < slot + TVALUE_STRIDE || read_u32(slot + 12)? != TAG_STRING { return None; }
    let string = read_ptr(slot)?;
    let size = read_u32(string + TSTRING_LEN)? as usize;
    if size > limit { return None; }
    let bytes = read_window(string + TSTRING_DATA, size);
    (bytes.len() == size).then_some(bytes)
}
fn request_id_arg(lua_state: usize) -> Option<u64> {
    let base = read_ptr(lua_state + LS_BASE)?;
    let top = read_ptr(lua_state + LS_TOP)?;
    if top < base.checked_add(TVALUE_STRIDE)? || read_u32(base.checked_add(12)?)? != TAG_NUMBER {
        return None;
    }
    let bits = read_window(base, 8);
    if bits.len() != 8 { return None; }
    let number = f64::from_le_bytes(bits.try_into().ok()?);
    (number.is_finite() && number >= 1.0 && number <= MAX_REQUEST_ID as f64
        && number.fract() == 0.0).then_some(number as u64)
}
static IMAGE_BASE: OnceLock<usize> = OnceLock::new();
fn push_string(lua_state: usize, data: &[u8]) -> i32 {
    let Some(base) = IMAGE_BASE.get().copied() else { return 0; };
    let push: unsafe extern "sysv64" fn(usize, *const u8, usize) = unsafe { std::mem::transmute(base + PUSH_LSTRING_RVA) };
    guest::exec::with_guest_fs(|| unsafe { push(lua_state, data.as_ptr(), data.len()); });
    1
}
fn push_number(lua_state: usize, number: f64) -> bool {
    let Some(top) = read_ptr(lua_state + LS_TOP) else { return false; };
    let mut value = [0u8; TVALUE_STRIDE];
    value[..8].copy_from_slice(&number.to_bits().to_le_bytes());
    value[12..].copy_from_slice(&3u32.to_le_bytes());
    write_raw(top, &value) && write_ptr(lua_state + LS_TOP, top + TVALUE_STRIDE)
}
fn push_bool(lua_state: usize, boolean: bool) -> bool {
    let Some(top) = read_ptr(lua_state + LS_TOP) else { return false; };
    let mut value = [0u8; TVALUE_STRIDE];
    value[..8].copy_from_slice(&(boolean as u64).to_le_bytes());
    value[12..].copy_from_slice(&1u32.to_le_bytes());
    write_raw(top, &value) && write_ptr(lua_state + LS_TOP, top + TVALUE_STRIDE)
}
fn push_nil(lua_state: usize) -> bool {
    let Some(top) = read_ptr(lua_state + LS_TOP) else { return false; };
    write_raw(top, &[0u8; TVALUE_STRIDE]) && write_ptr(lua_state + LS_TOP, top + TVALUE_STRIDE)
}
fn request_args(lua_state: usize) -> Result<Request, String> {
    let url = string_arg(lua_state, 1, MAX_URL_BYTES).ok_or("missing URL")?;
    let method = string_arg(lua_state, 2, MAX_METHOD_BYTES).ok_or("missing method")?;
    let body = string_arg(lua_state, 3, MAX_BODY).ok_or("missing body")?;
    let headers = string_arg(lua_state, 4, MAX_HEADERS).ok_or("missing headers")?;
    Ok(Request {
        url: String::from_utf8(url).map_err(|_| "URL is not UTF-8")?,
        method: String::from_utf8(method).map_err(|_| "method is not UTF-8")?,
        body,
        headers: String::from_utf8(headers).map_err(|_| "headers are not UTF-8")?,
    })
}

fn push_error(lua_state: usize, reason: &str) -> i32 {
    if !push_nil(lua_state) { return 0; }
    if push_string(lua_state, reason.as_bytes()) == 1 { 2 } else { 1 }
}

unsafe extern "sysv64" fn start_callback(lua_state: usize) -> i32 {
    let fs = FsRestore::new();
    let result: Result<u64, String> = (|| {
        let request = request_args(lua_state)?;
        let generation = guest::exec::session_generation();
        if generation == 0 { return Err("HTTP session is unavailable".into()); }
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
    let result = match request_id_arg(lua_state) {
        Some(id) => jobs().lock().unwrap_or_else(|poison| poison.into_inner()).poll(id),
        None => PollResult::Invalid,
    };
    fs.restore();
    match result {
        PollResult::Pending => i32::from(push_bool(lua_state, false)),
        PollResult::Invalid => {
            if !push_bool(lua_state, true) { return 0; }
            1 + push_error(lua_state, "invalid HTTP handle")
        }
        PollResult::Completed(Err(error)) => {
            if !push_bool(lua_state, true) { return 0; }
            1 + push_error(lua_state, &error)
        }
        PollResult::Completed(Ok(response)) => {
            if !push_bool(lua_state, true) { return 0; }
            if !push_number(lua_state, response.status as f64) { return 1; }
            if push_string(lua_state, &response.body) != 1 { return 2; }
            if push_string(lua_state, response.headers.as_bytes()) != 1 { return 3; }
            if !push_bool(lua_state, (200..300).contains(&response.status)) { return 4; }
            if push_string(lua_state, response.status_message.as_bytes()) != 1 { return 5; }
            6
        }
    }
}

unsafe extern "sysv64" fn cancel_callback(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    if let Some(id) = request_id_arg(lua_state) {
        jobs().lock().unwrap_or_else(|poison| poison.into_inner()).cancel(id);
    }
    0
}

fn raise(lua_state: usize, message: &str) -> usize {
    let _ = support::push_text(lua_state, message);
    0
}

fn field_cell(table: usize, name: &str) -> Option<support::Cell> {
    support::lookup_string_field(table, name)
        .map(|(value, tag)| support::cell_from(value, tag))
}

fn set_field_cell(lua_state: usize, table: usize, name: &str, value: &support::Cell) -> bool {
    support::set_field_value(lua_state, table, name, value)
}

fn set_field_text(lua_state: usize, table: usize, name: &str, text: &str) -> bool {
    let Some(top) = read_ptr(lua_state + LS_TOP) else { return false; };
    let Some(value) = support::push_text(lua_state, text) else { return false; };
    let ok = support::set_field_value(lua_state, table, name, &value);
    let _ = write_ptr(lua_state + LS_TOP, top);
    ok
}

fn tostring_value(lua_state: usize, cell: &support::Cell) -> Result<String, usize> {
    if let Some(text) = support::string_value(cell) { return Ok(text); }
    let Some(tostring) = support::global_function(lua_state, "tostring") else {
        return Ok("nil".into());
    };
    let count = support::call_lua(lua_state, tostring, &[*cell])?;
    Ok(if count >= 1 {
        support::result_cell(lua_state, 0).and_then(|cell| support::string_value(&cell))
            .unwrap_or_else(|| "nil".into())
    } else { "nil".into() })
}

fn table_or_create(lua_state: usize, name: &str) -> Option<usize> {
    if let Some(cell) = support::global_value(lua_state, name) {
        if support::cell_tag(&cell) == TAG_TABLE {
            return Some(support::cell_address(&cell));
        }
    }
    let table = support::create_table(lua_state, 0, 8)?;
    let cell = support::table_cell(table);
    let top = read_ptr(lua_state + LS_TOP)?;
    let _ = write_ptr(lua_state + LS_TOP, top - TVALUE_STRIDE);
    if !support::publish_value(lua_state, name, &cell) { return None; }
    Some(table)
}

fn request_response(lua_state: usize, operation: &str,
    options: usize) -> Result<usize, usize> {
    let Some(request) = support::global_function(lua_state, "request") else { return Ok(0); };
    let count = support::call_lua(lua_state, request, &[support::table_cell(options)])?;
    if count < 1 { return Ok(0); }
    let Some(response) = support::result_cell(lua_state, 0).filter(|cell| support::cell_tag(cell) == TAG_TABLE)
        else { return Ok(0); };
    let response = support::cell_address(&response);
    if !support::truthy(field_cell(response, "Success")) {
        let status = field_cell(response, "StatusCode").unwrap_or_else(support::nil_cell);
        let text = tostring_value(lua_state, &status)?;
        return Err(raise(lua_state, &format!("{operation} failed: HTTP {text}")));
    }
    match field_cell(response, "Body") {
        Some(body) => Ok(if support::push_cell(lua_state, &body) { 1 } else { 0 }),
        None => Ok(support::push_nil(lua_state) as usize),
    }
}

fn http_get(lua_state: usize) -> Result<usize, usize> {
    let first = support::argument_cell(lua_state, 1);
    let second = support::argument_cell(lua_state, 2);
    let third = support::argument_cell(lua_state, 3);
    let (url, no_cache) = if first.as_ref().is_some_and(|cell| support::cell_tag(cell) == TAG_STRING) {
        (first, second)
    } else { (second, third) };
    let Some(url) = url.filter(|cell| support::cell_tag(cell) == TAG_STRING) else {
        return Err(raise(lua_state, "HttpGet expects a URL string"));
    };
    if let Some(no_cache) = no_cache.as_ref() {
        let tag = support::cell_tag(no_cache);
        if tag != TAG_BOOLEAN && tag != TAG_NIL {
            return Err(raise(lua_state, "HttpGet NoCache flag must be a boolean"));
        }
    }
    // The pcall overwrites the argument slots, so keep the URL alive first.
    let Some(url_keep) = support::Keep::store(lua_state, &url) else { return Ok(0); };
    let no_cache_keep = no_cache.as_ref().and_then(|cell| support::Keep::store(lua_state, cell));
    let Some(game) = support::global_value(lua_state, "game") else { return Ok(0); };
    let Some(pcall) = support::global_function(lua_state, "pcall") else { return Ok(0); };
    let Some(method) = support::index_object(lua_state, &game, "HttpGet")? else { return Ok(0); };
    if support::cell_tag(&method) != TAG_FUNCTION { return Ok(0); }
    let url = url_keep.get().unwrap_or(url);
    let no_cache = no_cache_keep.as_ref().and_then(|keep| keep.get())
        .unwrap_or_else(support::nil_cell);
    let count = support::call_lua(lua_state, pcall,
        &[method, game, url, no_cache])?;
    let ok = count >= 1 && support::truthy(support::result_cell(lua_state, 0));
    if ok {
        return match support::result_cell(lua_state, 1) {
            Some(cell) => Ok(if support::push_cell(lua_state, &cell) { 1 } else { 0 }),
            None => Ok(support::push_nil(lua_state) as usize),
        };
    }
    let Some(options) = support::create_table(lua_state, 0, 2) else { return Ok(0); };
    set_field_cell(lua_state, options, "Url", &url);
    set_field_text(lua_state, options, "Method", "GET");
    request_response(lua_state, "HttpGet", options)
}

fn is_http_url(text: &str) -> bool {
    text.starts_with("http://") || text.starts_with("https://")
}

fn content_type_name(index: f64) -> &'static str {
    match index as i64 {
        0 => "application/json",
        1 => "application/xml",
        2 => "application/x-www-form-urlencoded",
        3 => "text/plain",
        4 => "text/xml",
        _ => "application/json",
    }
}

fn http_post(lua_state: usize) -> Result<usize, usize> {
    let first = support::argument_cell(lua_state, 1);
    let second = support::argument_cell(lua_state, 2);
    let third = support::argument_cell(lua_state, 3);
    let fourth = support::argument_cell(lua_state, 4);
    let (url, body, content_type) =
        if first.as_ref().is_some_and(|cell| support::cell_tag(cell) == TAG_STRING) {
            (first, second, third)
        } else { (second, third, fourth) };
    let Some(url) = url.filter(|cell| support::cell_tag(cell) == TAG_STRING) else {
        return Err(raise(lua_state, "HttpPost expects a URL string"));
    };
    let Some(url_text) = support::string_value(&url) else {
        return Err(raise(lua_state, "HttpPost expects a URL string"));
    };
    if !is_http_url(&url_text) {
        return Err(raise(lua_state, "invalid protocol (expected 'http' or 'https')"));
    }
    let content_type = match content_type {
        Some(cell) if support::cell_tag(&cell) == TAG_NUMBER => {
            let index = f64::from_bits(u64::from_le_bytes(cell[..8].try_into().unwrap())).floor();
            content_type_name(index).to_string()
        }
        Some(cell) if support::cell_tag(&cell) == TAG_STRING =>
            support::string_value(&cell).unwrap_or_else(|| "application/json".into()),
        _ => "application/json".into(),
    };
    let payload = body.filter(|cell| support::cell_tag(cell) == TAG_STRING)
        .unwrap_or_else(support::nil_cell);
    let Some(options) = support::create_table(lua_state, 0, 4) else { return Ok(0); };
    set_field_cell(lua_state, options, "Url", &url);
    set_field_text(lua_state, options, "Method", "POST");
    let payload = if support::cell_tag(&payload) == TAG_STRING {
        payload
    } else {
        support::push_text(lua_state, "").unwrap_or_else(support::nil_cell)
    };
    set_field_cell(lua_state, options, "Body", &payload);
    let Some(headers) = support::create_table(lua_state, 0, 1) else { return Ok(0); };
    set_field_text(lua_state, headers, "Content-Type", &content_type);
    set_field_cell(lua_state, options, "Headers", &support::table_cell(headers));
    request_response(lua_state, "HttpPost", options)
}

unsafe extern "sysv64" fn http_get_native(lua_state: usize) -> i32 {
    support::finish(http_get(lua_state))
}
unsafe extern "sysv64" fn http_post_native(lua_state: usize) -> i32 {
    support::finish(http_post(lua_state))
}

unsafe extern "sysv64" fn install_http_aliases_native(lua_state: usize) -> i32 {
    let Some(httpget) = support::global_function(lua_state, "HttpGet") else { return 0; };
    let Some(httppost) = support::global_function(lua_state, "HttpPost") else { return 0; };
    for name in ["httpget", "HttpGetAsync", "httpgetasync", "syn_httpget", "gethttp", "httpGet"] {
        if !support::publish_function(lua_state, name, httpget) { return 0; }
    }
    for name in ["httppost", "HttpPostAsync", "httppostasync", "syn_httppost", "posthttp", "httpPost"] {
        if !support::publish_function(lua_state, name, httppost) { return 0; }
    }
    let Some(request) = support::global_function(lua_state, "request") else { return 0; };
    let Some(http) = table_or_create(lua_state, "http") else { return 0; };
    for name in ["request", "Request", "http_request"] {
        if !support::set_field_value(lua_state, http, name, &support::function_cell(request)) {
            return 0;
        }
    }
    for name in ["http_request", "httprequest", "syn_request", "krnl_request", "webrequest"] {
        if !support::publish_function(lua_state, name, request) { return 0; }
    }
    0
}

pub fn register() -> Result<(), String> {
    let snapshot = guest::exec::ready_snapshot()?;
    pin_executor_module()?;
    IMAGE_BASE.get_or_init(|| snapshot.image_base);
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
            ("__synx_http_start", start_callback as unsafe extern "sysv64" fn(usize) -> i32),
            ("__synx_http_poll", poll_callback as unsafe extern "sysv64" fn(usize) -> i32),
            ("__synx_http_cancel", cancel_callback as unsafe extern "sysv64" fn(usize) -> i32),
        ] {
            let name = CString::new(name).unwrap();
            push(snapshot.lua_state, callback, name.as_ptr(), 0, 0);
            set(snapshot.lua_state, LUA_GLOBALSINDEX, name.as_ptr());
        }
    });
    support::install(snapshot.image_base, snapshot.lua_state)?;
    let mut callbacks = support::Callbacks::new()
        .ok_or("http callback thunk is unavailable")?;
    for (name, callback) in [
        ("HttpGet", http_get_native as unsafe extern "sysv64" fn(usize) -> i32),
        ("HttpPost", http_post_native),
        ("__synx_install_http_aliases_raw", install_http_aliases_native),
    ] {
        callbacks.publish(snapshot.lua_state, name, callback)
            .ok_or_else(|| format!("http helper {name} could not be installed"))?;
    }
    Ok(())
}

pub fn stop() {
    jobs().lock().unwrap_or_else(|poison| poison.into_inner()).begin_shutdown();
}

/// request and its http_request alias.
///
/// Startup stage `http_api`; the shared prelude state is in scope.
pub(crate) const PRELUDE_API_SOURCE: &str = r#"publish("request", function(options)
    return synx.native("request", options)
end)

publish("http_request", function(options)
    return request(options)
end)"#;

#[cfg(test)]
mod tests {
    use super::{check_body_length, content_type_name, is_http_url};

    #[test]
    fn legacy_http_protocol_and_content_types_match_the_lua_tables() {
        assert!(is_http_url("http://example.com"));
        assert!(is_http_url("https://example.com"));
        assert!(!is_http_url("ftp://example.com"));
        assert!(!is_http_url("example.com"));
        assert_eq!(content_type_name(0.0), "application/json");
        assert_eq!(content_type_name(1.0), "application/xml");
        assert_eq!(content_type_name(2.0), "application/x-www-form-urlencoded");
        assert_eq!(content_type_name(3.0), "text/plain");
        assert_eq!(content_type_name(4.0), "text/xml");
        assert_eq!(content_type_name(5.0), "application/json");
        assert_eq!(content_type_name(-1.0), "application/json");
    }

    #[test]
    fn body_length_check_refuses_short_bodies() {
        assert_eq!(check_body_length(None, 10), Ok(()));
        assert_eq!(check_body_length(Some(10), 10), Ok(()));
        let error = check_body_length(Some(11), 10).unwrap_err();
        assert!(error.contains("10") && error.contains("11"), "{error}");
    }
}

            
           
                 
                               
                              
                            
                       
                                                            
                                          
                                                             
                                             
                                                                 
                                                                                                            
                                                            
                                                                                        
                                                                      
                                                                                          
                                                         
                                          
     

                                                       
                                                             
                
                                        
                                      
                                 
                                                                                                                
                                                                                       
                               
                                                              
                                                                                 
                                                                                               
              
                              
                                              
                                         
         
     

           
                                                 
                                                                                                  
                                                           
                                                                                                                                                 
                                                               
     

           
                                                      
                                                                                                       
                                                                                                                                 
                                                                    
     

           
                                
                                                                           
                                            
                                  
                                                
                                                                                   
                                                                                   
                                                                                                                            
                                                              
         
                                                                                                    
                                                                                      
                                                                      
                                                                      
                                                                
                                                                               
     

           
                                                                     
                            
                               

                                                                 
                                                         
                                                               
                                                             
                                                 
                                                             
                                                                           
                                          
                                                       
                                          
                                                                     
                                                                                                              
           
                                               
                                                                                       
                                                                                       
                                                                  
                                                                  
                                     
                                                               
              
                                     
                                                                                                                 
                                                        
                                                     
                                                     
                          
                 
                                                                              
             
         
                                                                  
                               
                                                                         
     

           
                                                      
                            
                                                       
                                                 
                                                                    
           
                                               
                                                                                        
                                     
                                  
                                        
                                                                                     
                                                              
                                              
                                     
                                                                         
     

           
                                                                 
                            
                                                                 
                                                 
                                                   
                                            
                                                
                                       
                                                   
                                                                        
                                                         
              
           
                                 
                               
                    
                                                                                  
                                                          
     

           
                                                                          
                                               
                                                                                 
                          
                                              
                                                                   
                                      
                                                            
                     
                                                  
               
         
                                
                                                                                   
                                                                
         
                                                                                     
                                                                         
     

           
                                       
                                                                 
                                                         
                                                 
                                                             
                                                                           
                                          
                                                           
                                                                                                   
                                                                                                                                  
           
                                                                                                        
                               
                                         
                                                       
                                         
                                                          
     

           
                                                      
                                                                                                                                    
                                                            
         
                                                                                             
                                      
                                    
     

           
                                                        
                                                                 
                                                         
                                                 
                                                             
                                                                           
                                         
                                                   
                                   
                                                      
                                      
                                              
             
                                                              
                                                                  
                                                          
                                  
                                                  
                                               
                                                                                                                                                                                                   
           
                                                                                                                                        
                               
                                         
                                                      
                                                    
                                                                                                   
     

           
                                        
                                                                 
                                                         
                                                 
                                                             
                                                                           
                                        
                                               
                                                                                                                                     
                                                                                                                                                      
                                                   
           
                                                                                                       
                               
                                                      
     
 

/// Former `-- @wrapper http.WRAPPER` block, now owned by this module.
pub(crate) const WRAPPER_SOURCE: &str = r#"local start_request = __synx_http_start
local poll_request = __synx_http_poll
local cancel_request = __synx_http_cancel
local hardware_id, data_model = gethwid, game
local function token(value)
    return type(value) == "string" and #value > 0 and not string.find(value, "[^!#$%%&'*+%.%^_`|~%w%-]")
end
function request(options)
    if type(options) == "string" then options = { Url = options } end
    assert(type(options) == "table", "request expects an options table")
    assert(type(options.Url) == "string", "request.Url must be a string")
    assert(options.Headers == nil or type(options.Headers) == "table", "request.Headers must be a table")
    assert(options.Cookies == nil or type(options.Cookies) == "table", "request.Cookies must be a table")
    assert(options.Body == nil or type(options.Body) == "string", "request.Body must be a string")
    local method = options.Method or "GET"
    assert(token(method), "request.Method must be an HTTP token")
    local headers = {}
    local header_names = {}
    local cookie_header
    for key, value in pairs(options.Headers or {}) do
        assert(token(key) and type(value) == "string" and not string.find(value, "[\r\n%z]"), "invalid request header")
        header_names[string.lower(key)] = true
        if string.lower(key) == "cookie" then cookie_header = value
        else headers[#headers + 1] = key .. ": " .. value end
    end
    if not header_names["syn-fingerprint"] and
        not header_names["synapsex-fingerprint"] and type(hardware_id) == "function" then
        local ok, fingerprint = pcall(hardware_id)
        if ok and type(fingerprint) == "string" and #fingerprint > 0 and
            not string.find(fingerprint, "[\r\n%z]") then
            headers[#headers + 1] = "Syn-Fingerprint: " .. fingerprint
        end
    end
    if not header_names["synapsex-user-identifier"] and data_model ~= nil then
        local ok, identifier = pcall(function()
            local player = data_model:GetService("Players").LocalPlayer
            return player and player.UserId
        end)
        if ok and type(identifier) == "number" and identifier > 0 and
            identifier < math.huge and identifier % 1 == 0 then
            headers[#headers + 1] = "SynapseX-User-Identifier: " .. string.format("%.0f", identifier)
        end
    end
    if data_model ~= nil and
        (not header_names["roblox-game-id"] or not header_names["roblox-session-id"]) then
        local ok, job_id = pcall(function() return data_model.JobId end)
        if ok and type(job_id) == "string" and #job_id > 0 and
            not string.find(job_id, "[\r\n%z]") then
            if not header_names["roblox-game-id"] then
                headers[#headers + 1] = "Roblox-Game-Id: " .. job_id
            end
            if not header_names["roblox-session-id"] then
                local session = { GameId = job_id }
                local place_ok, place_id = pcall(function() return data_model.PlaceId end)
                if place_ok and type(place_id) == "number" and place_id > 0 and
                    place_id < math.huge and place_id % 1 == 0 then
                    session.PlaceId = string.format("%.0f", place_id)
                end
                local encoded_ok, encoded = pcall(function()
                    return data_model:GetService("HttpService"):JSONEncode(session)
                end)
                if encoded_ok and type(encoded) == "string" and #encoded > 0 and
                    not string.find(encoded, "[\r\n%z]") then
                    headers[#headers + 1] = "Roblox-Session-Id: " .. encoded
                end
            end
        end
    end
    local cookies = {}
    if cookie_header then cookies[#cookies + 1] = cookie_header end
    for key, value in pairs(options.Cookies or {}) do
        assert(token(key) and type(value) == "string" and not string.find(value, "[\r\n%z;]"), "invalid request cookie")
        cookies[#cookies + 1] = key .. "=" .. value
    end
    if #cookies > 0 then headers[#headers + 1] = "Cookie: " .. table.concat(cookies, "; ") end
    assert(coroutine.isyieldable(), "request requires a yieldable thread; call it from task.spawn or task.defer")
    local handle, reason = start_request(
        options.Url, string.upper(method), options.Body or "", table.concat(headers, "\r\n"))
    assert(handle, reason)
    local code, body, rawheaders, success, status_message
    local completed, wait_error = pcall(function()
        local pending_polls = 0
        while true do
            local ready
            ready, code, body, rawheaders, success, status_message = poll_request(handle)
            if ready then break end
            pending_polls = pending_polls + 1
            local delay = 0.01 * 2 ^ math.min(pending_polls - 1, 4)
            if delay > 0.1 then delay = 0.1 end
            task.wait(delay)
        end
    end)
    if not completed then
        pcall(cancel_request, handle)
        error(wait_error, 0)
    end
    assert(code, body)
    local parsed, response_cookies, names = {}, {}, {}
    for key, value in string.gmatch(rawheaders, "([^\r\n:]+):[ \t]*([^\r\n]*)") do
        local lower = string.lower(key)
        local name = names[lower] or key
        names[lower] = name
        parsed[name] = parsed[name] and parsed[name] .. ", " .. value or value
        if lower == "set-cookie" then
            local cookie_name, cookie_value = string.match(value, "^([^=; ]+)=([^;]*)")
            if cookie_name then response_cookies[cookie_name] = cookie_value end
        end
    end
    return { StatusCode = code, StatusMessage = status_message, Body = body, Headers = parsed,
        Cookies = response_cookies, Success = success }
end
http = http or {}
http.request = request"#;