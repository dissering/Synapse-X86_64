#![cfg(windows)]

use std::collections::HashMap;
use std::fmt;
use std::io;
use std::path::Path;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::windows::named_pipe::{ClientOptions, NamedPipeClient};
use tokio::sync::{Mutex as AsyncMutex, OwnedMutexGuard};
use tokio::time::timeout;
use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_PIPE_BUSY};
use windows::Win32::System::Pipes::WaitNamedPipeW;

use crate::services::scripts;

/// One script payload per reply: the executor can return a full-size script
/// result, so the reader must accept exactly the shared cap and no more.
pub const MAX_REPLY_BYTES: usize = scripts::MAX_SCRIPT_BYTES;
pub const PREFERRED_TAG: &str = "cpp";

/// Shown whenever the pipe name does not exist: the executor is not injected
/// into this client, the tag belongs to a DLL the game no longer has loaded,
/// or the game restarted.
pub const NOT_ATTACHED_MESSAGE: &str =
    "Synapse X is not attached to this client (executor not injected)";

/// Upper bound on one open waiting for a busy pipe instance.
pub const BUSY_WAIT_BUDGET: Duration = Duration::from_millis(1_500);
/// One WaitNamedPipe slice; the OS returns early when an instance frees up.
pub const BUSY_WAIT_SLICE: Duration = Duration::from_millis(250);
/// The executor closes and recreates its single instance between requests, so
/// a vanished name can be a transient gap rather than a missing executor.
pub const NOT_FOUND_RETRIES: u32 = 3;
pub const NOT_FOUND_DELAY: Duration = Duration::from_millis(10);

pub struct Pipe {
    inner: NamedPipeClient,
    /// Held for the whole request: the executor serves one connection at a
    /// time, so every backend user of this PID's pipe runs one at a time.
    /// Dropping the Pipe releases the gate on every path, including errors.
    _gate: OwnedMutexGuard<()>,
}

/// The wire length is a u32: the cap itself is accepted, one byte over is not.
fn reply_length(size: u32) -> Option<usize> {
    let size = size as usize;
    (size <= MAX_REPLY_BYTES).then_some(size)
}

/// A strict UTF-8 decoder, matching new UTF8Encoding(false, true) in C#.
fn decode_utf8(bytes: &[u8]) -> io::Result<String> {
    String::from_utf8(bytes.to_vec())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "the executor reply is not valid UTF-8"))
}

pub fn has_payload_hash(tag: &str) -> bool {
    tag.len() == 20
        && tag.starts_with("cpp_")
        && tag[4..].chars().all(|c| c.is_ascii_hexdigit())
}

const ENDPOINT_PREFIX: &str = "elixir_lua_";

/// The tag in `\\.\pipe\elixir_lua_{tag}_{pid}`, if this endpoint belongs to pid.
pub fn endpoint_tag(endpoint: &str, pid: u32) -> Option<String> {
    let name = Path::new(endpoint).file_name()?.to_string_lossy();
    let suffix = format!("_{pid}");
    let tag = name.strip_prefix(ENDPOINT_PREFIX)?.strip_suffix(&suffix)?.to_string();
    if tag.is_empty() { None } else { Some(tag) }
}

pub fn endpoint_exists(endpoints: &[String], pid: u32, tag: &str) -> bool {
    endpoints.iter().any(|endpoint| {
        endpoint_tag(endpoint, pid)
            .map(|candidate| candidate.eq_ignore_ascii_case(tag))
            .unwrap_or(false)
    })
}

/// Mirrors ExecutorBackendService.PipeTagsForPid.
pub fn pipe_tags_for_pid(endpoints: &[String], pid: u32, preferred: &str) -> Vec<String> {
    let mut tags: Vec<String> = endpoints
        .iter()
        .filter_map(|endpoint| endpoint_tag(endpoint, pid))
        .filter(|tag| tag == preferred || tag == "cpp" || has_payload_hash(tag))
        .collect();
    tags.sort();
    tags.dedup();
    tags.sort_by_key(|tag| u8::from(tag != preferred));
    tags.truncate(16);
    tags
}

pub fn list_pipe_endpoints() -> io::Result<Vec<String>> {
    let mut endpoints = Vec::new();
    for entry in std::fs::read_dir(r"\\.\pipe\")? {
        let entry = entry?;
        endpoints.push(entry.path().to_string_lossy().into_owned());
    }
    Ok(endpoints)
}

/// The three outcomes a pipe open can have: the name is gone, every instance
/// is busy, or something else went wrong.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenFailure {
    NotAttached,
    Busy,
    Other,
}

pub fn classify_open_error(error: &io::Error) -> OpenFailure {
    match error.raw_os_error() {
        Some(code) if code == ERROR_FILE_NOT_FOUND.0 as i32 => OpenFailure::NotAttached,
        Some(code) if code == ERROR_PIPE_BUSY.0 as i32 => OpenFailure::Busy,
        _ if error.kind() == io::ErrorKind::NotFound => OpenFailure::NotAttached,
        _ => OpenFailure::Other,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RetryDecision {
    Wait(Duration),
    GiveUp,
}

/// Bounded retry policy: busy opens wait on WaitNamedPipe until the budget is
/// spent, a vanished name gets a few quick retries for the server's
/// close/recreate gap, and anything else fails immediately.
pub fn retry_decision(
    failure: OpenFailure,
    attempt: u32,
    waited: Duration,
    busy_budget: Duration,
) -> RetryDecision {
    match failure {
        OpenFailure::Busy if waited < busy_budget => {
            RetryDecision::Wait(BUSY_WAIT_SLICE.min(busy_budget - waited))
        }
        OpenFailure::NotAttached if attempt < NOT_FOUND_RETRIES => {
            RetryDecision::Wait(NOT_FOUND_DELAY)
        }
        _ => RetryDecision::GiveUp,
    }
}

#[derive(Debug)]
pub enum PipeOpenError {
    NotAttached,
    Busy,
    Io(io::Error),
}

impl fmt::Display for PipeOpenError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotAttached => formatter.write_str(NOT_ATTACHED_MESSAGE),
            Self::Busy => formatter.write_str("the executor pipe is busy"),
            Self::Io(error) => write!(formatter, "{error}"),
        }
    }
}

impl std::error::Error for PipeOpenError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            _ => None,
        }
    }
}

impl From<io::Error> for PipeOpenError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

/// One async mutex per PID, process-wide: every pipe user in the backend
/// (console and error pollers, execute, attach, settings push, probes) shares
/// it, so only one of them can hold the executor's single connection.
fn pipe_locks() -> &'static Mutex<HashMap<u32, Arc<AsyncMutex<()>>>> {
    static LOCKS: OnceLock<Mutex<HashMap<u32, Arc<AsyncMutex<()>>>>> = OnceLock::new();
    LOCKS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn pipe_lock(pid: u32) -> Arc<AsyncMutex<()>> {
    pipe_locks()
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .entry(pid)
        .or_insert_with(|| Arc::new(AsyncMutex::new(())))
        .clone()
}

async fn acquire_pipe_lock(pid: u32, millis: u64) -> Result<OwnedMutexGuard<()>, PipeOpenError> {
    let lock = pipe_lock(pid);
    timeout(Duration::from_millis(millis.max(1)), lock.lock_owned())
        .await
        .map_err(|_| PipeOpenError::Busy)
}

async fn wait_named_pipe(name: &str, wait: Duration) {
    let name: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
    let millis = wait.as_millis().min(u32::MAX as u128) as u32;
    let _ = tokio::task::spawn_blocking(move || unsafe {
        let _ = WaitNamedPipeW(windows::core::PCWSTR(name.as_ptr()), millis);
    })
    .await;
}

impl Pipe {
    pub async fn open(pid: u32, tag: &str, millis: u64) -> Result<Self, PipeOpenError> {
        let gate = acquire_pipe_lock(pid, millis).await?;
        let name = format!(r"\\.\pipe\elixir_lua_{tag}_{pid}");
        let busy_budget = Duration::from_millis(millis.max(1)).min(BUSY_WAIT_BUDGET);
        let started = Instant::now();
        let mut attempt = 0u32;
        loop {
            match ClientOptions::new().open(name.as_str()) {
                Ok(inner) => return Ok(Self { inner, _gate: gate }),
                Err(error) => {
                    let failure = classify_open_error(&error);
                    match retry_decision(failure, attempt, started.elapsed(), busy_budget) {
                        RetryDecision::Wait(delay) => {
                            attempt += 1;
                            if failure == OpenFailure::Busy {
                                wait_named_pipe(&name, delay).await;
                            } else {
                                tokio::time::sleep(delay).await;
                            }
                        }
                        RetryDecision::GiveUp => {
                            return Err(match failure {
                                OpenFailure::NotAttached => PipeOpenError::NotAttached,
                                OpenFailure::Busy => PipeOpenError::Busy,
                                OpenFailure::Other => PipeOpenError::Io(error),
                            });
                        }
                    }
                }
            }
        }
    }

    pub async fn write_all(&mut self, data: &[u8], millis: u64) -> io::Result<()> {
        timeout(Duration::from_millis(millis.max(1)), async {
            self.inner.write_all(data).await?;
            self.inner.flush().await
        })
        .await
        .map_err(|_| io::Error::new(io::ErrorKind::TimedOut, "pipe write timed out"))?
    }

    pub async fn read_exactly(&mut self, buf: &mut [u8], millis: u64) -> io::Result<()> {
        timeout(Duration::from_millis(millis.max(1)), async {
            let mut read = 0usize;
            while read < buf.len() {
                let count = self.inner.read(&mut buf[read..]).await?;
                if count == 0 {
                    return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "the executor pipe closed early"));
                }
                read += count;
            }
            Ok(())
        })
        .await
        .map_err(|_| io::Error::new(io::ErrorKind::TimedOut, "pipe read timed out"))?
    }

    pub async fn read_blob(&mut self, millis: u64) -> io::Result<String> {
        let mut size = [0u8; 4];
        self.read_exactly(&mut size, millis).await?;
        let size = reply_length(u32::from_le_bytes(size)).ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!("the executor reply exceeds {} MiB", MAX_REPLY_BYTES / (1024 * 1024)),
            )
        })?;
        let mut bytes = vec![0u8; size];
        self.read_exactly(&mut bytes, millis).await?;
        decode_utf8(&bytes)
    }

    /// One request and its reply share the caller's deadline. `millis` is the
    /// per-operation budget, matching the CancellationTokenSource in C#.
    pub async fn command_byte(&mut self, command: u8, millis: u64) -> io::Result<u8> {
        self.write_all(&[command], millis).await?;
        let mut reply = [0u8; 1];
        self.read_exactly(&mut reply, millis).await?;
        Ok(reply[0])
    }

    pub async fn blob_command(&mut self, command: u8, millis: u64) -> io::Result<String> {
        self.write_all(&[command], millis).await?;
        self.read_blob(millis).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::windows::named_pipe::{NamedPipeServer, ServerOptions};

    fn unique_pid() -> u32 {
        static NEXT: AtomicU32 = AtomicU32::new(1);
        0x8000_0000 | NEXT.fetch_add(1, Ordering::SeqCst)
    }

    #[test]
    fn reply_length_accepts_the_cap_and_refuses_one_more() {
        assert_eq!(MAX_REPLY_BYTES, 256 * 1024 * 1024);
        assert_eq!(reply_length(0), Some(0));
        assert_eq!(reply_length(1), Some(1));
        assert_eq!(reply_length(MAX_REPLY_BYTES as u32), Some(MAX_REPLY_BYTES));
        assert_eq!(reply_length(MAX_REPLY_BYTES as u32 + 1), None);
        assert_eq!(reply_length(u32::MAX), None);
    }

    #[tokio::test]
    async fn oversized_reply_length_is_refused_before_allocation() {
        let pid = unique_pid();
        let name = format!(r"\\.\pipe\elixir_lua_unit_{pid}");
        let mut server = ServerOptions::new()
            .first_pipe_instance(true)
            .create(&name)
            .expect("server instance");
        let writer = tokio::spawn(async move {
            server.connect().await.expect("client connects");
            server
                .write_all(&(MAX_REPLY_BYTES as u32 + 1).to_le_bytes())
                .await
                .expect("declared length");
            server.flush().await.expect("flush");
            tokio::time::sleep(Duration::from_millis(100)).await;
        });
        let mut pipe = Pipe::open(pid, "unit", 5_000).await.expect("pipe opens");
        let error = pipe.read_blob(1_000).await.expect_err("oversize reply");
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
        writer.await.expect("server task");
    }

    #[test]
    fn open_errors_are_classified() {
        assert_eq!(
            classify_open_error(&io::Error::from_raw_os_error(ERROR_FILE_NOT_FOUND.0 as i32)),
            OpenFailure::NotAttached
        );
        assert_eq!(
            classify_open_error(&io::Error::from_raw_os_error(ERROR_PIPE_BUSY.0 as i32)),
            OpenFailure::Busy
        );
        assert_eq!(
            classify_open_error(&io::Error::from_raw_os_error(5)),
            OpenFailure::Other
        );
        assert_eq!(
            classify_open_error(&io::Error::new(io::ErrorKind::TimedOut, "timed out")),
            OpenFailure::Other
        );
        assert_eq!(
            classify_open_error(&io::Error::new(io::ErrorKind::NotFound, "missing")),
            OpenFailure::NotAttached
        );
    }

    #[test]
    fn busy_retries_stay_inside_the_budget() {
        let budget = Duration::from_millis(1_000);
        assert_eq!(
            retry_decision(OpenFailure::Busy, 0, Duration::ZERO, budget),
            RetryDecision::Wait(BUSY_WAIT_SLICE)
        );
        assert_eq!(
            retry_decision(OpenFailure::Busy, 3, Duration::from_millis(900), budget),
            RetryDecision::Wait(Duration::from_millis(100))
        );
        assert_eq!(
            retry_decision(OpenFailure::Busy, 4, budget, budget),
            RetryDecision::GiveUp
        );
        assert_eq!(
            retry_decision(OpenFailure::Busy, 4, Duration::from_millis(2_000), budget),
            RetryDecision::GiveUp
        );
    }

    #[test]
    fn not_found_retries_are_quick_and_finite() {
        assert_eq!(
            retry_decision(OpenFailure::NotAttached, 0, Duration::ZERO, BUSY_WAIT_BUDGET),
            RetryDecision::Wait(NOT_FOUND_DELAY)
        );
        assert_eq!(
            retry_decision(OpenFailure::NotAttached, NOT_FOUND_RETRIES - 1, Duration::ZERO, BUSY_WAIT_BUDGET),
            RetryDecision::Wait(NOT_FOUND_DELAY)
        );
        assert_eq!(
            retry_decision(OpenFailure::NotAttached, NOT_FOUND_RETRIES, Duration::ZERO, BUSY_WAIT_BUDGET),
            RetryDecision::GiveUp
        );
    }

    #[test]
    fn other_failures_are_not_retried() {
        assert_eq!(
            retry_decision(OpenFailure::Other, 0, Duration::ZERO, BUSY_WAIT_BUDGET),
            RetryDecision::GiveUp
        );
    }

    #[test]
    fn endpoint_tags_are_parsed_by_pid() {
        let endpoints = vec![
            r"\\.\pipe\elixir_lua_cpp_4242".to_string(),
            r"\\.\pipe\elixir_lua_cpp_0123456789abcdef_4242".to_string(),
            r"\\.\pipe\elixir_lua_cpp_99".to_string(),
        ];
        assert_eq!(endpoint_tag(&endpoints[0], 4242).as_deref(), Some("cpp"));
        assert_eq!(
            endpoint_tag(&endpoints[1], 4242).as_deref(),
            Some("cpp_0123456789abcdef")
        );
        assert_eq!(endpoint_tag(&endpoints[2], 4242), None);
        assert!(endpoint_exists(&endpoints, 4242, "cpp"));
        assert!(!endpoint_exists(&endpoints, 99, "cpp_0123456789abcdef"));
    }

    async fn serve_one(mut server: NamedPipeServer) {
        server.connect().await.expect("client connects");
        let mut byte = [0u8; 1];
        server.read_exact(&mut byte).await.expect("request byte");
        server.write_all(&byte).await.expect("reply byte");
        server.flush().await.expect("flush");
        // Keep the connection alive so an unguarded second user would overlap.
        tokio::time::sleep(Duration::from_millis(100)).await;
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn concurrent_users_of_one_pid_are_serialized() {
        let pid = unique_pid();
        let name = format!(r"\\.\pipe\elixir_lua_unit_{pid}");
        let first = ServerOptions::new()
            .first_pipe_instance(true)
            .create(&name)
            .expect("first server instance");
        let second = ServerOptions::new().create(&name).expect("second server instance");
        let server = tokio::spawn(async move {
            tokio::join!(serve_one(first), serve_one(second));
        });

        let active = Arc::new(AtomicUsize::new(0));
        let peak = Arc::new(AtomicUsize::new(0));
        let barrier = Arc::new(tokio::sync::Barrier::new(2));
        let mut tasks = Vec::new();
        for _ in 0..2 {
            let active = active.clone();
            let peak = peak.clone();
            let barrier = barrier.clone();
            tasks.push(tokio::spawn(async move {
                barrier.wait().await;
                let mut pipe = Pipe::open(pid, "unit", 5_000).await.expect("pipe opens");
                let now = active.fetch_add(1, Ordering::SeqCst) + 1;
                peak.fetch_max(now, Ordering::SeqCst);
                tokio::time::sleep(Duration::from_millis(50)).await;
                active.fetch_sub(1, Ordering::SeqCst);
                pipe.write_all(&[9], 1_000).await.expect("write");
                let mut reply = [0u8; 1];
                pipe.read_exactly(&mut reply, 1_000).await.expect("read");
                assert_eq!(reply[0], 9);
            }));
        }
        for task in tasks {
            task.await.expect("client task");
        }
        server.await.expect("server task");
        assert_eq!(
            peak.load(Ordering::SeqCst),
            1,
            "two pipe users for one PID held the executor at the same time"
        );
    }

    #[tokio::test]
    async fn missing_pipe_reports_not_attached() {
        let pid = unique_pid();
        match Pipe::open(pid, "missing", 500).await {
            Err(PipeOpenError::NotAttached) => {}
            Err(other) => panic!("unexpected error: {other}"),
            Ok(_) => panic!("a missing pipe must not open"),
        }
    }
}
