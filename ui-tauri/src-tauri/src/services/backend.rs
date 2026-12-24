#![cfg(windows)]

use std::time::{Duration, Instant};

use crate::models::{
    BackendConsoleMessage, BackendExecutionResult, BackendResult, ScriptErrorInfo, ScriptErrorKind,
};
use crate::services::clients;
use crate::services::pipe::{self, Pipe, PipeOpenError, PREFERRED_TAG};
use crate::services::scripts;
use crate::state::{AppState, PreparedRuntime};

const MAX_SCRIPT_BYTES: usize = scripts::MAX_SCRIPT_BYTES;

/// Empty payloads are a protocol error; the cap itself is accepted.
fn payload_allowed(len: usize) -> bool {
    len != 0 && len <= MAX_SCRIPT_BYTES
}
const SESSION_RECOVERY_BUDGET: Duration = Duration::from_secs(90);
const PENDING_GAME_MASK_MESSAGE: &str =
    "bootstrap 0: no two live game Protos share the normal capability mask";
const PENDING_SCRIPT_JOB_MESSAGE: &str = "matching script job not found";

fn now_rfc3339() -> String {
    chrono::Utc::now().to_rfc3339()
}

fn is_session_transition_message(message: &str) -> bool {
    if message.trim().is_empty() {
        return false;
    }
    const MARKERS: [&str; 16] = [
        "changing servers",
        "still loading",
        "guest VM not attached",
        "guest session",
        "DataModel",
        "ScriptContext",
        "session changed",
        "matching script job",
        "VM scheduler",
        "environment prelude failed",
        "environment stage",
        "executor environment changed",
        "guest image",
        "no x86_64 ELF",
        "VisualEngine",
        "not attached",
    ];
    let lower = message.to_lowercase();
    MARKERS.iter().any(|marker| lower.contains(&marker.to_lowercase()))
}

fn is_not_attached(message: &str) -> bool {
    message == pipe::NOT_ATTACHED_MESSAGE
}

/// A failure is only worth retrying while the client is alive and the cause is
/// transient. A missing executor pipe will not appear by waiting: attaching or
/// restarting the game is the fix.
fn is_permanent_engine_failure(message: &str) -> bool {
    let lower = message.to_ascii_lowercase();
    lower.contains("guest state faulted") || lower.contains("restart the game session")
}

fn should_retry(message: &str) -> bool {
    if is_not_attached(message) || is_permanent_engine_failure(message) {
        return false;
    }
    is_session_transition_message(message)
        || message.to_ascii_lowercase().contains("busy")
        || message.contains("pipe error")
}

/// Windows reports a missing client pipe as ERROR_FILE_NOT_FOUND. Tokio can
/// surface that either as a classified open failure or as a raw io error from
/// a read/write racing the executor's close; both mean "not attached".
fn is_missing_pipe(error: &std::io::Error) -> bool {
    error.raw_os_error() == Some(2) || error.kind() == std::io::ErrorKind::NotFound
}

fn initialization_failure(error: &PipeOpenError) -> String {
    match error {
        PipeOpenError::NotAttached => pipe::NOT_ATTACHED_MESSAGE.to_string(),
        PipeOpenError::Io(error) if is_missing_pipe(error) => {
            pipe::NOT_ATTACHED_MESSAGE.to_string()
        }
        PipeOpenError::Busy => "Executor initialization failed: the executor pipe is busy".to_string(),
        PipeOpenError::Io(error) => format!("Executor initialization failed: {error}"),
    }
}

fn execution_failure(error: &PipeOpenError) -> String {
    match error {
        PipeOpenError::NotAttached => pipe::NOT_ATTACHED_MESSAGE.to_string(),
        PipeOpenError::Io(error) if is_missing_pipe(error) => {
            pipe::NOT_ATTACHED_MESSAGE.to_string()
        }
        PipeOpenError::Busy => "Executor pipe error: the executor pipe is busy".to_string(),
        PipeOpenError::Io(error) => format!("Executor pipe error: {error}"),
    }
}

fn io_initialization_failure(error: &std::io::Error) -> String {
    if is_missing_pipe(error) {
        pipe::NOT_ATTACHED_MESSAGE.to_string()
    } else {
        format!("Executor initialization failed: {error}")
    }
}

pub async fn resolve_tag(state: &AppState, pid: u32) -> String {
    if let Some(prepared) = state.prepared_runtime(pid) {
        return prepared.tag;
    }
    if let Some(tag) = state.attached_tag(pid) {
        return tag;
    }
    let endpoints = tokio::task::spawn_blocking(pipe::list_pipe_endpoints)
        .await
        .ok()
        .and_then(Result::ok)
        .unwrap_or_default();
    let tags = pipe::pipe_tags_for_pid(&endpoints, pid, PREFERRED_TAG);
    tags.into_iter().next().unwrap_or_else(|| PREFERRED_TAG.to_string())
}

pub async fn probe(pid: u32, tag: &str, millis: u64) -> bool {
    let Ok(mut pipe) = Pipe::open(pid, tag, millis).await else {
        return false;
    };
    matches!(pipe.command_byte(b'P', millis).await, Ok(b'1'))
}

pub async fn is_attached(state: &AppState, pid: u32) -> bool {
    let mut tried = std::collections::HashSet::new();
    if let Some(tag) = state.attached_tag(pid) {
        tried.insert(tag.clone());
        if probe(pid, &tag, 750).await {
            return true;
        }
    }
    let endpoints = tokio::task::spawn_blocking(pipe::list_pipe_endpoints)
        .await
        .ok()
        .and_then(Result::ok);
    let endpoints = match endpoints {
        Some(endpoints) => endpoints,
        None => {
            if !tried.insert(PREFERRED_TAG.to_string()) {
                return false;
            }
            if !probe(pid, PREFERRED_TAG, 750).await {
                return false;
            }
            state.set_attached_tag(pid, PREFERRED_TAG);
            return true;
        }
    };
    for tag in pipe::pipe_tags_for_pid(&endpoints, pid, PREFERRED_TAG) {
        if !tried.insert(tag.clone()) {
            continue;
        }
        if probe(pid, &tag, 150).await {
            state.set_attached_tag(pid, &tag);
            return true;
        }
    }
    false
}

async fn query_session(pid: u32, tag: &str, millis: u64) -> Result<u64, PipeOpenError> {
    let mut pipe = Pipe::open(pid, tag, millis).await?;
    let identity = pipe.blob_command(b'I', millis).await?;
    let fields: Vec<&str> = identity.split('\t').collect();
    if fields.len() == 3 {
        Ok(fields[2].parse::<u64>().unwrap_or(0))
    } else {
        Ok(0)
    }
}

async fn query_version(pid: u32, tag: &str, millis: u64) -> Result<u8, PipeOpenError> {
    let mut pipe = Pipe::open(pid, tag, millis).await?;
    Ok(pipe.command_byte(b'V', millis).await?)
}

pub async fn prepare(state: &AppState, pid: u32) -> BackendResult {
    let lock = state.preparation_lock(pid);
    let _guard = lock.lock().await;
    let mut tag = resolve_tag(state, pid).await;
    let start = clients::identity_for_pid(pid).map(|identity| identity.start_filetime);

    // Both sides derive the pipe tag from the executor DLL file name. When the
    // resolved tag disagrees with the installed DLL, the installed DLL's pipe
    // wins if it is live; a live pipe under any other tag means the game still
    // has an older DLL loaded. Mirrors the ExpectedPayloadTag check in
    // ExecutorBackendService.PrepareAsync.
    if let Some(dll) = crate::services::inject::executor_dll() {
        let installed = crate::services::inject::tag_for_dll(&dll);
        if !tag.eq_ignore_ascii_case(&installed) {
            let endpoints = tokio::task::spawn_blocking(pipe::list_pipe_endpoints)
                .await
                .ok()
                .and_then(Result::ok)
                .unwrap_or_default();
            if pipe::endpoint_exists(&endpoints, pid, &installed) {
                tag = installed;
            } else if endpoints.iter().any(|endpoint| pipe::endpoint_tag(endpoint, pid).is_some()) {
                state.clear_prepared(pid);
                return BackendResult {
                    pid,
                    success: false,
                    message: "Fully close and reopen the game to load the updated executor. Reopening Synapse X alone cannot replace the DLL already loaded by the game.".to_string(),
                };
            }
        }
    }

    let known = state.prepared_runtime(pid);
    if let Some(prepared) = &known {
        if Some(prepared.start_filetime) != start {
            state.clear_prepared(pid);
        }
    }
    let known = state.prepared_runtime(pid);
    let mut known_payload = false;
    if let Some(prepared) = &known {
        if prepared.tag == tag && Some(prepared.start_filetime) == start {
            known_payload = true;
        }
    }

    if !known_payload {
        match query_version(pid, &tag, 1500).await {
            Ok(b'3') => {}
            Ok(_) => {
                state.clear_prepared(pid);
                return BackendResult {
                    pid,
                    success: false,
                    message: "Restart the game to load the updated executor DLL.".to_string(),
                };
            }
            Err(error) => {
                state.clear_prepared(pid);
                return BackendResult {
                    pid,
                    success: false,
                    message: initialization_failure(&error),
                };
            }
        }
    }

    let session = match query_session(pid, &tag, 1500).await {
        Ok(session) => session,
        Err(error) => {
            state.clear_prepared(pid);
            return BackendResult {
                pid,
                success: false,
                message: initialization_failure(&error),
            };
        }
    };
    let mut session = session;
    if session != 0 {
        if let Some(prepared) = state.prepared_runtime(pid) {
            if prepared.session == session && prepared.tag == tag && Some(prepared.start_filetime) == start {
                return BackendResult { pid, success: true, message: "Executor ready.".to_string() };
            }
        }
    }
    state.clear_prepared(pid);

    let began = Instant::now();
    let mut tried_script_job = false;
    loop {
        let mut pipe = match Pipe::open(pid, &tag, 1500).await {
            Ok(pipe) => pipe,
            Err(error) => {
                return BackendResult {
                    pid,
                    success: false,
                    message: initialization_failure(&error),
                };
            }
        };
        if let Err(error) = pipe.write_all(b"W", 1500).await {
            return BackendResult {
                pid,
                success: false,
                message: io_initialization_failure(&error),
            };
        }
        let mut status = [0u8; 1];
        if let Err(error) = pipe.read_exactly(&mut status, 1500).await {
            return BackendResult {
                pid,
                success: false,
                message: io_initialization_failure(&error),
            };
        }
        if status[0] != b'0' && status[0] != b'1' {
            return BackendResult {
                pid,
                success: false,
                message: "Executor initialization failed: the executor returned an invalid initialization status."
                    .to_string(),
            };
        }
        let message = match pipe.read_blob(1500).await {
            Ok(message) => message,
            Err(error) => {
                return BackendResult {
                    pid,
                    success: false,
                    message: io_initialization_failure(&error),
                };
            }
        };
        drop(pipe);
        if status[0] == b'1' {
            let current = query_session(pid, &tag, 1500).await.unwrap_or(0);
            if current == 0 || (session != 0 && current != session) {
                return BackendResult {
                    pid,
                    success: false,
                    message: "The game session changed during initialization. Try again when the new session is ready."
                        .to_string(),
                };
            }
            session = current;
            state.set_prepared(
                pid,
                PreparedRuntime {
                    start_filetime: start.unwrap_or(0),
                    tag: tag.clone(),
                    session,
                },
            );
            return BackendResult {
                pid,
                success: true,
                message: if message.trim().is_empty() {
                    "Executor initialization failed.".to_string()
                } else {
                    message
                },
            };
        }
        if !tried_script_job
            && message == PENDING_SCRIPT_JOB_MESSAGE
            && began.elapsed() < Duration::from_secs(15)
        {
            tried_script_job = true;
            let probe = queue_source(state, pid, &tag, b"return true").await;
            if probe.success {
                state.set_prepared(
                    pid,
                    PreparedRuntime {
                        start_filetime: start.unwrap_or(0),
                        tag: tag.clone(),
                        session,
                    },
                );
                return BackendResult { pid, success: true, message: "Executor ready.".to_string() };
            }
        }
        let pending = message == PENDING_GAME_MASK_MESSAGE || message == PENDING_SCRIPT_JOB_MESSAGE;
        if !pending || began.elapsed() >= Duration::from_secs(15) {
            return BackendResult {
                pid,
                success: false,
                message: if message.trim().is_empty() {
                    "Executor initialization failed.".to_string()
                } else {
                    message
                },
            };
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
        if clients::identity_for_pid(pid).map(|identity| identity.start_filetime) != start
            || (session != 0 && query_session(pid, &tag, 1500).await.unwrap_or(0) != session)
        {
            return BackendResult {
                pid,
                success: false,
                message: "The game session changed during initialization. Try again when the new session is ready."
                    .to_string(),
            };
        }
    }
}

async fn queue_source(state: &AppState, pid: u32, tag: &str, payload: &[u8]) -> BackendExecutionResult {
    let lock = state.execution_lock(pid);
    let _guard = lock.lock().await;
    let mut pipe = match Pipe::open(pid, tag, 1500).await {
        Ok(pipe) => pipe,
        Err(error) => {
            return BackendExecutionResult {
                pid,
                success: false,
                message: execution_failure(&error),
                output: String::new(),
            };
        }
    };
    let mut header = [0u8; 5];
    header[0] = b'A';
    header[1..].copy_from_slice(&(payload.len() as u32).to_le_bytes());
    if let Err(error) = pipe.write_all(&header, 1500).await {
        return BackendExecutionResult {
            pid,
            success: false,
            message: format!("Executor pipe error: {error}"),
            output: String::new(),
        };
    }
    if let Err(error) = pipe.write_all(payload, 1500).await {
        return BackendExecutionResult {
            pid,
            success: false,
            message: format!("Executor pipe error: {error}"),
            output: String::new(),
        };
    }
    let mut status = [0u8; 1];
    if let Err(error) = pipe.read_exactly(&mut status, 1500).await {
        return BackendExecutionResult {
            pid,
            success: false,
            message: format!("Executor pipe error: {error}"),
            output: String::new(),
        };
    }
    if status[0] != b'0' && status[0] != b'1' {
        return BackendExecutionResult {
            pid,
            success: false,
            message: "Executor pipe error: the executor returned an invalid status byte.".to_string(),
            output: String::new(),
        };
    }
    let output = pipe.read_blob(1500).await.unwrap_or_default();
    BackendExecutionResult {
        pid,
        success: status[0] == b'1',
        message: if status[0] == b'1' { "Executed." } else { "Execution failed." }.to_string(),
        output,
    }
}

pub async fn execute(state: &AppState, pid: u32, source: &str) -> BackendExecutionResult {
    let payload = source.as_bytes();
    if !payload_allowed(payload.len()) {
        return BackendExecutionResult {
            pid,
            success: false,
            message: format!(
                "Script must be between 1 byte and {} MiB.",
                MAX_SCRIPT_BYTES / (1024 * 1024)
            ),
            output: String::new(),
        };
    }
    let recovery = Instant::now();
    loop {
        let preparation = prepare(state, pid).await;
        if !preparation.success {
            if should_retry(&preparation.message)
                && recovery.elapsed() < SESSION_RECOVERY_BUDGET
                && clients::identity_for_pid(pid).is_some()
            {
                tokio::time::sleep(Duration::from_millis(250)).await;
                continue;
            }
            return BackendExecutionResult {
                pid,
                success: false,
                message: preparation.message,
                output: String::new(),
            };
        }
        let tag = resolve_tag(state, pid).await;
        let result = queue_source(state, pid, &tag, payload).await;
        if !result.success
            && should_retry(&result.message)
            && recovery.elapsed() < SESSION_RECOVERY_BUDGET
            && clients::identity_for_pid(pid).is_some()
        {
            tokio::time::sleep(Duration::from_millis(250)).await;
            continue;
        }
        if !result.success
            && is_session_transition_message(&result.output)
            && recovery.elapsed() < SESSION_RECOVERY_BUDGET
            && clients::identity_for_pid(pid).is_some()
        {
            tokio::time::sleep(Duration::from_millis(250)).await;
            continue;
        }
        return result;
    }
}

pub async fn poll_console(state: &AppState, pid: u32, after_id: u64) -> Vec<BackendConsoleMessage> {
    if clients::identity_for_pid(pid).is_none() {
        return Vec::new();
    }
    let tag = resolve_tag(state, pid).await;
    let lock = state.execution_lock(pid);
    let Ok(_guard) = tokio::time::timeout(Duration::from_millis(150), lock.lock()).await else {
        return Vec::new();
    };
    let Ok(mut pipe) = Pipe::open(pid, &tag, 150).await else {
        return Vec::new();
    };
    let mut request = [0u8; 9];
    request[0] = b'O';
    request[1..].copy_from_slice(&after_id.to_le_bytes());
    if pipe.write_all(&request, 750).await.is_err() {
        return Vec::new();
    }
    let mut count_bytes = [0u8; 4];
    if pipe.read_exactly(&mut count_bytes, 750).await.is_err() {
        return Vec::new();
    }
    let count = u32::from_le_bytes(count_bytes);
    if count > 64 {
        return Vec::new();
    }
    let mut results = Vec::with_capacity(count as usize);
    for _ in 0..count {
        let mut header = [0u8; 9];
        if pipe.read_exactly(&mut header, 750).await.is_err() {
            return Vec::new();
        }
        let id = u64::from_le_bytes(header[0..8].try_into().unwrap());
        let level = header[8];
        let Ok(text) = pipe.read_blob(750).await else {
            return Vec::new();
        };
        results.push(BackendConsoleMessage { pid, id, level, text });
    }
    results
}

pub async fn poll_errors(state: &AppState, pid: u32, after_id: u64) -> Vec<ScriptErrorInfo> {
    if clients::identity_for_pid(pid).is_none() {
        return Vec::new();
    }
    let tag = resolve_tag(state, pid).await;
    let lock = state.execution_lock(pid);
    let Ok(_guard) = tokio::time::timeout(Duration::from_millis(150), lock.lock()).await else {
        return Vec::new();
    };
    let Ok(mut pipe) = Pipe::open(pid, &tag, 150).await else {
        return Vec::new();
    };
    let mut request = [0u8; 9];
    request[0] = b'R';
    request[1..].copy_from_slice(&after_id.to_le_bytes());
    if pipe.write_all(&request, 750).await.is_err() {
        return Vec::new();
    }
    let mut count_bytes = [0u8; 4];
    if pipe.read_exactly(&mut count_bytes, 750).await.is_err() {
        return Vec::new();
    }
    let count = u32::from_le_bytes(count_bytes);
    if count > 64 {
        return Vec::new();
    }
    let mut results = Vec::with_capacity(count as usize);
    for _ in 0..count {
        let mut header = [0u8; 9];
        if pipe.read_exactly(&mut header, 750).await.is_err() {
            return Vec::new();
        }
        let id = u64::from_le_bytes(header[0..8].try_into().unwrap());
        let kind = match header[8] {
            0 => ScriptErrorKind::Syntax,
            1 => ScriptErrorKind::Runtime,
            2 => ScriptErrorKind::Timeout,
            3 => ScriptErrorKind::Environment,
            _ => ScriptErrorKind::Internal,
        };
        let Ok(source) = pipe.read_blob(750).await else {
            return Vec::new();
        };
        let Ok(message) = pipe.read_blob(750).await else {
            return Vec::new();
        };
        let Ok(traceback) = pipe.read_blob(750).await else {
            return Vec::new();
        };
        results.push(ScriptErrorInfo {
            pid,
            id,
            kind,
            source: if source.trim().is_empty() { "Synapse X User Script".to_string() } else { source },
            message,
            traceback,
            timestamp_utc: now_rfc3339(),
        });
    }
    results
}

pub async fn query_source(state: &AppState, pid: u32, source: &str) -> String {
    if clients::identity_for_pid(pid).is_none() {
        return String::new();
    }
    let tag = resolve_tag(state, pid).await;
    let lock = state.execution_lock(pid);
    let Ok(_guard) = tokio::time::timeout(Duration::from_millis(500), lock.lock()).await else {
        return String::new();
    };
    let Ok(mut pipe) = Pipe::open(pid, &tag, 500).await else {
        return String::new();
    };
    let payload = source.as_bytes();
    let mut request = vec![0u8; 5 + payload.len()];
    request[0] = b'X';
    request[1..5].copy_from_slice(&(payload.len() as u32).to_le_bytes());
    request[5..].copy_from_slice(payload);
    if pipe.write_all(&request, 5000).await.is_err() {
        return String::new();
    }
    let mut status = [0u8; 1];
    if pipe.read_exactly(&mut status, 5000).await.is_err() {
        return String::new();
    }
    let reply = pipe.read_blob(5000).await.unwrap_or_default();
    if status[0] == b'1' { reply } else { String::new() }
}

pub async fn diagnostic(state: &AppState, pid: u32) -> Result<String, String> {
    let tag = resolve_tag(state, pid).await;
    let mut pipe = Pipe::open(pid, &tag, 1500)
        .await
        .map_err(|error| format!("Executor diagnostic request failed: {error}"))?;
    pipe.blob_command(b'D', 1500)
        .await
        .map_err(|error| format!("Executor diagnostic request failed: {error}"))
}

pub async fn set_console_enabled(state: &AppState, pid: u32, enabled: bool) -> bool {
    if clients::identity_for_pid(pid).is_none() {
        return false;
    }
    let tag = resolve_tag(state, pid).await;
    let lock = state.execution_lock(pid);
    let Ok(_guard) = tokio::time::timeout(Duration::from_millis(150), lock.lock()).await else {
        return false;
    };
    let Ok(mut pipe) = Pipe::open(pid, &tag, 150).await else {
        return false;
    };
    if pipe
        .write_all(&[b'C', if enabled { 1 } else { 0 }], 750)
        .await
        .is_err()
    {
        return false;
    }
    let mut ack = [0u8; 1];
    if pipe.read_exactly(&mut ack, 750).await.is_err() {
        return false;
    }
    ack[0] == b'1'
}

pub async fn attach(state: &AppState, pid: u32) -> BackendResult {
    let runtimes = tokio::task::spawn_blocking(clients::discover_runtimes)
        .await
        .unwrap_or_default();
    let Some(_runtime) = runtimes.into_iter().find(|runtime| runtime.pid == pid) else {
        return BackendResult {
            pid,
            success: false,
            message: "The selected Synapse X game runtime is no longer running.".to_string(),
        };
    };
    if is_attached(state, pid).await {
        let preparation = prepare(state, pid).await;
        if !preparation.success {
            return preparation;
        }
        state.ensure_client(pid);
        return BackendResult { pid, success: true, message: "Executor already attached.".to_string() };
    }

    let Some(dll) = crate::services::inject::executor_dll() else {
        return BackendResult {
            pid,
            success: false,
            message: "The executor DLL is not installed. Put synapse_x_executor.dll next to Synapse X.exe."
                .to_string(),
        };
    };
    let tag = crate::services::inject::tag_for_dll(&dll);
    if let Err(error) = crate::services::inject::inject_library(pid, &dll) {
        return BackendResult { pid, success: false, message: format!("Injection failed: {error}") };
    }
    let mut attached = false;
    for _ in 0..20 {
        if probe(pid, &tag, 750).await {
            attached = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    if !attached {
        return BackendResult {
            pid,
            success: false,
            message: "The embedded executor was mapped, but its control pipe did not respond.".to_string(),
        };
    }
    state.set_attached_tag(pid, &tag);
    let preparation = prepare(state, pid).await;
    if !preparation.success {
        return preparation;
    }
    state.ensure_client(pid);
    BackendResult { pid, success: true, message: "Executor attached.".to_string() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn script_payload_boundary_is_exact() {
        assert_eq!(MAX_SCRIPT_BYTES, 256 * 1024 * 1024);
        assert!(!payload_allowed(0));
        assert!(payload_allowed(1));
        assert!(payload_allowed(MAX_SCRIPT_BYTES));
        assert!(!payload_allowed(MAX_SCRIPT_BYTES + 1));
    }

    #[test]
    fn not_attached_failures_are_not_retried() {
        assert!(!should_retry(pipe::NOT_ATTACHED_MESSAGE));
        assert!(!should_retry("Executor initialization failed: something permanent"));
        assert!(should_retry("Executor pipe error: the executor pipe is busy"));
        assert!(should_retry(
            "The game is changing servers or still loading. Try again when the new session is ready."
        ));
    }

    #[test]
    fn open_failures_keep_their_classification_in_messages() {
        assert_eq!(
            initialization_failure(&PipeOpenError::NotAttached),
            pipe::NOT_ATTACHED_MESSAGE
        );
        assert_eq!(
            execution_failure(&PipeOpenError::NotAttached),
            pipe::NOT_ATTACHED_MESSAGE
        );
        assert!(initialization_failure(&PipeOpenError::Busy).contains("busy"));
        assert!(execution_failure(&PipeOpenError::Busy).contains("busy"));
        let other = PipeOpenError::Io(std::io::Error::from_raw_os_error(5));
        assert!(initialization_failure(&other).contains("Executor initialization failed"));
        assert!(execution_failure(&other).contains("Executor pipe error"));
        let missing = PipeOpenError::Io(std::io::Error::from_raw_os_error(2));
        assert_eq!(initialization_failure(&missing), pipe::NOT_ATTACHED_MESSAGE);
        assert_eq!(execution_failure(&missing), pipe::NOT_ATTACHED_MESSAGE);
    }
}
