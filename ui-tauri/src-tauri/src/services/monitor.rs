use std::collections::HashMap;
use std::time::{Duration, Instant};

use tauri::{AppHandle, Emitter, Manager};

use crate::models::{ClientEntry, ConsoleEntry};
use crate::services::{backend, clients, console, paths, scripts, windows};
use crate::state::AppState;

fn emit_clients(app: &AppHandle, clients: &[ClientEntry]) {
    let _ = app.emit("clients-changed", clients);
}

fn emit_console(app: &AppHandle, entry: &ConsoleEntry) {
    let _ = app.emit("console-entry", entry);
}

fn emit_console_clear(app: &AppHandle) {
    let _ = app.emit("console-clear", ());
}

pub fn spawn(app: AppHandle) {
    let client_app = app.clone();
    tauri::async_runtime::spawn(async move { client_loop(client_app).await });
    tauri::async_runtime::spawn(async move { output_loop(app).await });
}

async fn client_loop(app: AppHandle) {
    let mut tick: u64 = 0;
    let mut observed_starts: HashMap<u32, String> = HashMap::new();
    let mut last_probe: HashMap<u32, Instant> = HashMap::new();
    let mut last_attach_attempt: HashMap<u32, Instant> = HashMap::new();
    loop {
        tokio::time::sleep(Duration::from_millis(1000)).await;
        tick += 1;
        let state = app.state::<AppState>();
        let runtimes = match tokio::task::spawn_blocking(clients::discover_runtimes).await {
            Ok(runtimes) => runtimes,
            Err(_) => continue,
        };
        let live: HashMap<u32, String> = runtimes
            .iter()
            .map(|runtime| (runtime.pid, runtime.start_time_utc.clone()))
            .collect();
        let mut changed = false;
        let mut removed_selected = false;

        let existing: Vec<u32> = state.clients_snapshot().iter().map(|entry| entry.pid).collect();
        for pid in existing {
            let restarted = match (live.get(&pid), observed_starts.get(&pid)) {
                (Some(current), Some(previous)) => current != previous,
                _ => false,
            };
            if !live.contains_key(&pid) || restarted {
                let was_selected = state
                    .clients_snapshot()
                    .iter()
                    .find(|entry| entry.pid == pid)
                    .map(|entry| entry.selected)
                    .unwrap_or(false);
                if state.remove_client(pid) {
                    changed = true;
                }
                if was_selected {
                    removed_selected = true;
                    emit_console_clear(&app);
                }
                let mut ids = state.last_ids.lock().unwrap_or_else(|e| e.into_inner());
                ids.console_output.remove(&pid);
                ids.script_errors.remove(&pid);
            }
        }
        observed_starts.retain(|pid, _| live.contains_key(pid));
        for (pid, start) in &live {
            observed_starts.insert(*pid, start.clone());
        }

        if removed_selected && !state.clients_snapshot().iter().any(|entry| entry.selected) {
            if let Some(replacement) =
                state.clients_snapshot().iter().map(|entry| entry.pid).min()
            {
                state.set_client(replacement, true);
                changed = true;
            }
        }

        // Every 2 s the WinForms clientRefreshTimer probes already-attached runtimes.
        if tick % 2 == 0 {
            for runtime in &runtimes {
                if state.clients_snapshot().iter().any(|entry| entry.pid == runtime.pid) {
                    continue;
                }
                let now = Instant::now();
                if let Some(previous) = last_probe.get(&runtime.pid) {
                    if now.duration_since(*previous) < Duration::from_secs(10) {
                        continue;
                    }
                }
                last_probe.insert(runtime.pid, now);
                if backend::is_attached(&state, runtime.pid).await {
                    let any_selected = state.clients_snapshot().iter().any(|entry| entry.selected);
                    state.set_client(runtime.pid, !any_selected);
                    changed = true;
                    on_attached(&app, &state, runtime.pid).await;
                }
            }
        }

        // Auto inject runs once per second while the option is on.
        if state.settings_snapshot().auto_inject {
            for runtime in &runtimes {
                if state.clients_snapshot().iter().any(|entry| entry.pid == runtime.pid) {
                    continue;
                }
                let now = Instant::now();
                if let Some(previous) = last_attach_attempt.get(&runtime.pid) {
                    if now.duration_since(*previous) < Duration::from_secs(5) {
                        continue;
                    }
                }
                last_attach_attempt.insert(runtime.pid, now);
                let result = backend::attach(&state, runtime.pid).await;
                if result.success {
                    let any_selected = state.clients_snapshot().iter().any(|entry| entry.selected);
                    state.set_client(runtime.pid, !any_selected);
                    changed = true;
                    on_attached(&app, &state, runtime.pid).await;
                }
            }
        }

        if changed {
            emit_clients(&app, &state.clients_snapshot());
        }
    }
}

pub async fn on_attached(app: &AppHandle, state: &AppState, pid: u32) {
    state.ensure_client(pid);
    emit_console_clear(app);
    emit_clients(app, &state.clients_snapshot());
    let settings = state.settings_snapshot();
    if settings.console_enabled {
        windows::show_console(app, &settings);
    }
    let _ = backend::set_console_enabled(state, pid, settings.console_enabled).await;
    if let Some(prepared) = state.prepared_runtime(pid) {
        let key = (pid, prepared.session);
        let fresh = state
            .autoexec_done
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(key);
        if fresh {
            let app = app.clone();
            tauri::async_runtime::spawn(async move {
                run_autoexec(&app, pid).await;
            });
        }
    }
}

async fn run_autoexec(app: &AppHandle, pid: u32) {
    const MAX_FILES: usize = 128;
    // One full script per session is the aggregate bound; the per-file check
    // below uses the same shared cap as every other script path.
    const MAX_BYTES: u64 = scripts::MAX_SCRIPT_BYTES as u64;
    let state = app.state::<AppState>();
    // Auto Exec is tied to the session that triggered it; a server change or
    // reload must not run the files into a different game session.
    let Some(session) = state.prepared_runtime(pid).map(|prepared| prepared.session) else {
        return;
    };
    let folder = paths::autoexec();
    let Ok(entries) = std::fs::read_dir(&folder) else {
        return;
    };
    let mut files: Vec<std::path::PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .map(|extension| {
                    extension.eq_ignore_ascii_case("lua") || extension.eq_ignore_ascii_case("luau")
                })
                .unwrap_or(false)
        })
        .filter(|path| {
            std::fs::symlink_metadata(path)
                .map(|metadata| !metadata.file_type().is_symlink())
                .unwrap_or(false)
        })
        .collect();
    files.sort_by(|a, b| {
        let an = a.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
        let bn = b.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
        an.cmp(&bn).then_with(|| a.cmp(b))
    });
    let mut total: u64 = 0;
    for path in files.into_iter().take(MAX_FILES) {
        if state.prepared_runtime(pid).map(|prepared| prepared.session) != Some(session) {
            return;
        }
        let Ok(metadata) = std::fs::metadata(&path) else {
            continue;
        };
        if metadata.len() == 0 || !scripts::within_cap(metadata.len()) {
            continue;
        }
        if total + metadata.len() > MAX_BYTES {
            break;
        }
        let Ok(source) = std::fs::read_to_string(&path) else {
            continue;
        };
        total += metadata.len();
        let result = backend::execute(&state, pid, &source).await;
        if !result.success {
            let report = console::error_from_execution_failure(pid, &result.output, &result.message);
            console::write_error_log(std::slice::from_ref(&report));
            if state.settings_snapshot().console_enabled {
                emit_console(app, &console::report_entry(&report));
            }
        }
    }
}

/// Drain limit per tick, matching MaxDrainRounds in SynapseX.Backend.cs.
const MAX_DRAIN_ROUNDS: usize = 16;

/// id 0 means nothing has been read yet; a jump from there is history, not loss.
fn dropped_between(previous: u64, next: u64) -> u64 {
    if previous == 0 || next <= previous {
        0
    } else {
        next - previous - 1
    }
}

fn emit_dropped(app: &AppHandle, state: &AppState, previous: u64, next: u64) {
    let dropped = dropped_between(previous, next);
    if dropped == 0 {
        return;
    }
    let text = if dropped == 1 {
        "1 entry dropped".to_string()
    } else {
        format!("{dropped} entries dropped")
    };
    if state.settings_snapshot().console_enabled {
        emit_console(app, &console::notice_entry(&text));
    }
}

async fn drain_console(app: &AppHandle, state: &AppState, pid: u32, console_enabled: bool) {
    let mut after = {
        let ids = state.last_ids.lock().unwrap_or_else(|e| e.into_inner());
        ids.console_output.get(&pid).copied().unwrap_or(0)
    };
    for _ in 0..MAX_DRAIN_ROUNDS {
        let batch = backend::poll_console(state, pid, after).await;
        if batch.is_empty() {
            break;
        }
        emit_dropped(app, state, after, batch[0].id);
        let mut newest = after;
        for message in batch {
            if message.id > newest {
                newest = message.id;
            }
            if message.text == "__synx_session_reset__" {
                emit_console_clear(app);
                // The native error ring is cleared on the same reset, so its
                // cursor must start over too or the id jump looks like loss.
                state
                    .last_ids
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .script_errors
                    .remove(&pid);
                continue;
            }
            if console_enabled {
                emit_console(app, &console::stream_entry(pid, message.level, &message.text));
            }
        }
        if newest == after {
            break;
        }
        after = newest;
    }
    state
        .last_ids
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .console_output
        .insert(pid, after);
}

async fn drain_errors(app: &AppHandle, state: &AppState, pid: u32) {
    let mut after = {
        let ids = state.last_ids.lock().unwrap_or_else(|e| e.into_inner());
        ids.script_errors.get(&pid).copied().unwrap_or(0)
    };
    let mut reports = Vec::new();
    for _ in 0..MAX_DRAIN_ROUNDS {
        let batch = backend::poll_errors(state, pid, after).await;
        if batch.is_empty() {
            break;
        }
        emit_dropped(app, state, after, batch[0].id);
        let mut newest = after;
        for report in batch {
            if report.id > newest {
                newest = report.id;
            }
            reports.push(report);
        }
        if newest == after {
            break;
        }
        after = newest;
    }
    state
        .last_ids
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .script_errors
        .insert(pid, after);
    if reports.is_empty() {
        return;
    }
    console::write_error_log(&reports);
    if state.settings_snapshot().console_enabled {
        for report in &reports {
            emit_console(app, &console::report_entry(report));
        }
    }
}

async fn output_loop(app: AppHandle) {
    loop {
        tokio::time::sleep(Duration::from_millis(750)).await;
        let state = app.state::<AppState>();
        let console_enabled = state.settings_snapshot().console_enabled;
        // Console output follows the selected clients, as PollConsoleOutputAsync does.
        for pid in state.selected_pids() {
            drain_console(&app, &state, pid, console_enabled).await;
        }
        // Errors are persisted and shown for every attached client, not only
        // the selected one: a background Auto Exec failure must not vanish.
        let attached: Vec<u32> = state.clients_snapshot().iter().map(|entry| entry.pid).collect();
        for pid in attached {
            drain_errors(&app, &state, pid).await;
        }
    }
}
