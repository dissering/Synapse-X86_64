use tauri::{AppHandle, State};

use crate::models::{BackendExecutionResult, BackendResult, RuntimeProcess, ScriptErrorInfo};
use crate::services::{backend, clients, console as console_service, inject, monitor};
use crate::state::AppState;

#[tauri::command]
pub async fn backend_discover_runtimes() -> Vec<RuntimeProcess> {
    tokio::task::spawn_blocking(clients::discover_runtimes)
        .await
        .unwrap_or_default()
}

#[tauri::command]
pub async fn backend_is_attached(state: State<'_, AppState>, pid: u32) -> Result<bool, String> {
    Ok(backend::is_attached(&state, pid).await)
}

#[tauri::command]
pub async fn backend_attach(
    app: AppHandle,
    state: State<'_, AppState>,
    pid: u32,
) -> Result<BackendResult, String> {
    let result = backend::attach(&state, pid).await;
    if result.success {
        monitor::on_attached(&app, &state, pid).await;
    }
    Ok(result)
}

#[tauri::command]
pub async fn backend_execute(
    state: State<'_, AppState>,
    pid: u32,
    source: String,
) -> Result<BackendExecutionResult, String> {
    Ok(backend::execute(&state, pid, &source).await)
}

fn is_queue_acknowledgement(output: &str) -> bool {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return true;
    }
    let trimmed = trimmed
        .strip_prefix('"')
        .and_then(|t| t.strip_suffix('"'))
        .unwrap_or(trimmed)
        .trim();
    trimmed.eq_ignore_ascii_case("queued")
}

#[tauri::command]
pub async fn backend_execute_selected(
    app: AppHandle,
    state: State<'_, AppState>,
    source: String,
) -> Result<Vec<BackendExecutionResult>, String> {
    if source.trim().is_empty() {
        return Ok(Vec::new());
    }
    let selected = state.selected_pids();
    if selected.is_empty() {
        return Err("Select an attached game client first.".to_string());
    }
    {
        let mut queued = state.last_queued.lock().unwrap_or_else(|e| e.into_inner());
        if queued.0 == source
            && queued
                .1
                .map(|at| at.elapsed() < std::time::Duration::from_millis(600))
                .unwrap_or(false)
        {
            return Ok(Vec::new());
        }
        *queued = (source.clone(), Some(std::time::Instant::now()));
    }
    let mut results = Vec::new();
    for pid in selected {
        let result = backend::execute(&state, pid, &source).await;
        if result.success {
            if !result.output.trim().is_empty() && !is_queue_acknowledgement(&result.output) {
                console_service::emit_output(&app, pid, &result.output, &state);
            }
        } else {
            let report =
                console_service::error_from_execution_failure(pid, &result.output, &result.message);
            console_service::write_error_log(std::slice::from_ref(&report));
            console_service::emit_report(&app, &report, &state);
        }
        results.push(result);
    }
    Ok(results)
}

#[tauri::command]
pub async fn backend_poll_console(
    state: State<'_, AppState>,
    pid: u32,
    after_id: u64,
) -> Result<Vec<crate::models::BackendConsoleMessage>, String> {
    Ok(backend::poll_console(&state, pid, after_id).await)
}

#[tauri::command]
pub async fn backend_poll_errors(
    state: State<'_, AppState>,
    pid: u32,
    after_id: u64,
) -> Result<Vec<ScriptErrorInfo>, String> {
    Ok(backend::poll_errors(&state, pid, after_id).await)
}

#[tauri::command]
pub async fn backend_query_source(
    state: State<'_, AppState>,
    pid: u32,
    source: String,
) -> Result<String, String> {
    Ok(backend::query_source(&state, pid, &source).await)
}

#[tauri::command]
pub async fn backend_diagnostic(state: State<'_, AppState>, pid: u32) -> Result<String, String> {
    backend::diagnostic(&state, pid).await
}

#[tauri::command]
pub async fn backend_set_console_enabled(
    state: State<'_, AppState>,
    pid: u32,
    enabled: bool,
) -> Result<bool, String> {
    Ok(backend::set_console_enabled(&state, pid, enabled).await)
}

#[tauri::command]
pub async fn backend_push_console_enabled(
    state: State<'_, AppState>,
    enabled: bool,
) -> Result<(), String> {
    for pid in state.selected_pids() {
        let _ = backend::set_console_enabled(&state, pid, enabled).await;
    }
    Ok(())
}

#[tauri::command]
pub async fn backend_refresh_clients(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let runtimes = tokio::task::spawn_blocking(clients::discover_runtimes)
        .await
        .unwrap_or_default();
    for runtime in runtimes {
        if state.clients_snapshot().iter().any(|entry| entry.pid == runtime.pid) {
            continue;
        }
        if backend::is_attached(&state, runtime.pid).await {
            let any_selected = state.clients_snapshot().iter().any(|entry| entry.selected);
            state.set_client(runtime.pid, !any_selected);
        }
    }
    use tauri::Emitter;
    let _ = app.emit("clients-changed", state.clients_snapshot());
    Ok(())
}

#[tauri::command]
pub fn backend_clients_get(state: State<'_, AppState>) -> Vec<crate::models::ClientEntry> {
    state.clients_snapshot()
}

#[tauri::command]
pub fn backend_client_set(app: AppHandle, state: State<'_, AppState>, pid: u32, selected: bool) {
    state.set_client(pid, selected);
    use tauri::Emitter;
    let _ = app.emit("clients-changed", state.clients_snapshot());
}

#[tauri::command]
pub fn backend_client_remove(app: AppHandle, state: State<'_, AppState>, pid: u32) {
    state.remove_client(pid);
    use tauri::Emitter;
    let _ = app.emit("clients-changed", state.clients_snapshot());
}

#[tauri::command]
pub async fn backend_capture_client(pid: u32) -> Option<String> {
    tokio::task::spawn_blocking(move || crate::services::capture::capture_client(pid))
        .await
        .unwrap_or(None)
}

#[tauri::command]
pub fn backend_kill_client(app: AppHandle, state: State<'_, AppState>, pid: u32) -> Result<(), String> {
    let runtimes = clients::discover_runtimes();
    let Some(runtime) = runtimes.iter().find(|runtime| runtime.pid == pid) else {
        state.remove_client(pid);
        use tauri::Emitter;
        let _ = app.emit("clients-changed", state.clients_snapshot());
        return Ok(());
    };
    let identity = clients::identity_for_pid(runtime.pid);
    clients::kill_process(pid, identity)?;
    state.remove_client(pid);
    use tauri::Emitter;
    let _ = app.emit("clients-changed", state.clients_snapshot());
    Ok(())
}

#[tauri::command]
pub fn executor_payload_available() -> bool {
    inject::executor_dll().is_some()
}
