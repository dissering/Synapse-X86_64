use std::io::Write;

use tauri::{AppHandle, Emitter};

use crate::models::{ConsoleEntry, ScriptErrorInfo, ScriptErrorKind};
use crate::services::paths;
use crate::state::AppState;

pub fn emit_entry(app: &AppHandle, entry: &ConsoleEntry) {
    let _ = app.emit("console-entry", entry);
}

pub fn emit_output(app: &AppHandle, pid: u32, text: &str, state: &AppState) {
    if state.settings_snapshot().console_enabled {
        emit_entry(app, &output_entry(pid, text));
    }
}

pub fn emit_report(app: &AppHandle, report: &ScriptErrorInfo, state: &AppState) {
    if state.settings_snapshot().console_enabled {
        emit_entry(app, &report_entry(report));
    }
}

pub fn output_entry(pid: u32, text: &str) -> ConsoleEntry {
    ConsoleEntry {
        kind: "output".to_string(),
        pid: Some(pid),
        source: "Executor Output".to_string(),
        text: text.to_string(),
        timestamp_utc: chrono::Utc::now().to_rfc3339(),
        error_report: None,
    }
}

pub fn stream_entry(pid: u32, level: u8, text: &str) -> ConsoleEntry {
    let kind = match level {
        1 => "warning",
        2 => "error",
        _ => "output",
    };
    ConsoleEntry {
        kind: kind.to_string(),
        pid: Some(pid),
        source: "Executor Output".to_string(),
        text: text.to_string(),
        timestamp_utc: chrono::Utc::now().to_rfc3339(),
        error_report: None,
    }
}

pub fn notice_entry(text: &str) -> ConsoleEntry {
    ConsoleEntry {
        kind: "warning".to_string(),
        pid: None,
        source: "Console".to_string(),
        text: text.to_string(),
        timestamp_utc: chrono::Utc::now().to_rfc3339(),
        error_report: None,
    }
}

pub fn report_entry(report: &ScriptErrorInfo) -> ConsoleEntry {
    ConsoleEntry {
        kind: "error".to_string(),
        pid: Some(report.pid),
        source: report.source.clone(),
        text: report.message.clone(),
        timestamp_utc: report.timestamp_utc.clone(),
        error_report: Some(report.clone()),
    }
}

pub fn format_report(report: &ScriptErrorInfo) -> String {
    let timestamp = chrono::DateTime::parse_from_rfc3339(&report.timestamp_utc)
        .map(|date| date.with_timezone(&chrono::Utc).format("%Y-%m-%d %H:%M:%S").to_string())
        .unwrap_or_default();
    let mut text = format!(
        "[{timestamp} UTC] PID {} - {}",
        report.pid,
        report.kind.label()
    );
    if !report.source.trim().is_empty() {
        text.push_str(&format!(" ({})", report.source.trim()));
    }
    text.push('\n');
    text.push_str("  ");
    text.push_str(&report.message);
    text.push('\n');
    if !report.traceback.trim().is_empty() && report.traceback.trim() != report.message.trim() {
        for line in report.traceback.replace("\r\n", "\n").split('\n') {
            text.push_str("    ");
            text.push_str(line);
            text.push('\n');
        }
    }
    text
}

/// Builds the same structured report the executor emits in its failure blob.
pub fn error_from_execution_failure(pid: u32, output: &str, fallback: &str) -> ScriptErrorInfo {
    let text = output.replace("\r\n", "\n");
    let text = text.trim();
    if text.starts_with("[Synapse X]") {
        if let Some(parsed) = parse_report(pid, text) {
            return parsed;
        }
    }
    ScriptErrorInfo {
        pid,
        id: 0,
        kind: if text.is_empty() { ScriptErrorKind::Internal } else { ScriptErrorKind::Runtime },
        source: "Synapse X User Script".to_string(),
        message: if text.is_empty() { fallback.to_string() } else { text.to_string() },
        traceback: String::new(),
        timestamp_utc: chrono::Utc::now().to_rfc3339(),
    }
}

fn parse_kind(label: &str) -> ScriptErrorKind {
    match label.trim().to_lowercase().as_str() {
        "syntax" => ScriptErrorKind::Syntax,
        "runtime" => ScriptErrorKind::Runtime,
        "timeout" => ScriptErrorKind::Timeout,
        "environment" => ScriptErrorKind::Environment,
        _ => ScriptErrorKind::Internal,
    }
}

fn parse_report(pid: u32, text: &str) -> Option<ScriptErrorInfo> {
    let mut info = ScriptErrorInfo {
        pid,
        id: 0,
        kind: ScriptErrorKind::Internal,
        source: "Synapse X User Script".to_string(),
        message: String::new(),
        traceback: String::new(),
        timestamp_utc: chrono::Utc::now().to_rfc3339(),
    };
    let mut saw_header = false;
    let mut message: Vec<&str> = Vec::new();
    let mut traceback: Vec<&str> = Vec::new();
    let mut in_message = false;
    let mut in_traceback = false;
    for (index, line) in text.split('\n').enumerate() {
        if index == 0 && line.starts_with("[Synapse X]") {
            saw_header = true;
            continue;
        }
        if let Some(rest) = line.strip_prefix("Kind:") {
            info.kind = parse_kind(rest);
            continue;
        }
        if let Some(rest) = line.strip_prefix("Source:") {
            info.source = rest.trim().to_string();
            continue;
        }
        if let Some(rest) = line.strip_prefix("Message:") {
            in_message = true;
            in_traceback = false;
            message.push(rest.trim_start());
            continue;
        }
        if line == "Traceback:" {
            in_message = false;
            in_traceback = true;
            continue;
        }
        if in_message {
            message.push(line);
        } else if in_traceback {
            traceback.push(line);
        }
    }
    if !saw_header {
        return None;
    }
    info.message = message.join("\n").trim().to_string();
    if info.message.is_empty() {
        info.message = "Script failed without an error message.".to_string();
    }
    info.traceback = traceback.join("\n").trim().to_string();
    Some(info)
}

const MAX_LOG_BYTES: u64 = 2 * 1024 * 1024;

pub fn write_error_log(reports: &[ScriptErrorInfo]) {
    if reports.is_empty() {
        return;
    }
    let path = paths::errors_log();
    if let Ok(metadata) = std::fs::metadata(&path) {
        if metadata.len() > MAX_LOG_BYTES {
            let old = path.with_extension("log.old");
            let _ = std::fs::remove_file(&old);
            let _ = std::fs::rename(&path, &old);
        }
    }
    let mut text = String::new();
    for report in reports {
        text.push_str(&format_report(report));
        text.push_str("\r\n");
    }
    if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
        let _ = file.write_all(text.as_bytes());
    }
}
