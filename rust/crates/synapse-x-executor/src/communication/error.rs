use std::collections::VecDeque;
use std::sync::{Mutex, OnceLock};

use crate::logging::trace;

// The UI polls every 750 ms; a spammy script can emit far more than 64 errors in
// that window. The ring is still bounded, but 256 keeps a full poll interval of
// worst-case spam before the oldest record is overwritten.
pub(crate) const MAX_ERROR_HISTORY: usize = 256;
pub(crate) const MAX_ERROR_SOURCE: usize = 256;
pub(crate) const MAX_ERROR_MESSAGE: usize = 8 * 1024;
pub(crate) const MAX_ERROR_TRACEBACK: usize = 8 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ScriptErrorKind {
    Syntax = 0,
    Runtime = 1,
    Timeout = 2,
    Environment = 3,
    Internal = 4,
}

impl ScriptErrorKind {
    pub(crate) fn code(self) -> u8 {
        self as u8
    }

    pub(crate) fn from_name(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "syntax" | "syntaxerror" | "compile" => Some(Self::Syntax),
            "runtime" | "lua" => Some(Self::Runtime),
            "timeout" => Some(Self::Timeout),
            "environment" | "load" => Some(Self::Environment),
            "internal" | "fault" | "panic" => Some(Self::Internal),
            _ => None,
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Syntax => "syntax",
            Self::Runtime => "runtime",
            Self::Timeout => "timeout",
            Self::Environment => "environment",
            Self::Internal => "internal",
        }
    }

    pub(crate) fn title(self) -> &'static str {
        match self {
            Self::Syntax => "Syntax Error",
            Self::Runtime => "Runtime Error",
            Self::Timeout => "Execution Timed Out",
            Self::Environment => "Executor Environment Error",
            Self::Internal => "Internal Executor Error",
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct ScriptErrorRecord {
    pub(crate) id: u64,
    pub(crate) kind: ScriptErrorKind,
    pub(crate) source: String,
    pub(crate) message: String,
    pub(crate) traceback: String,
}

struct ErrorLog {
    next_id: u64,
    records: VecDeque<ScriptErrorRecord>,
}

impl ErrorLog {
    fn new() -> Self {
        Self { next_id: 1, records: VecDeque::with_capacity(MAX_ERROR_HISTORY) }
    }
}

fn log() -> &'static Mutex<ErrorLog> {
    static LOG: OnceLock<Mutex<ErrorLog>> = OnceLock::new();
    LOG.get_or_init(|| Mutex::new(ErrorLog::new()))
}

fn truncate_bounded(text: &str, limit: usize) -> String {
    let trimmed = text.trim();
    if trimmed.len() <= limit {
        return trimmed.to_string();
    }
    let suffix = "\n... [truncated]";
    let budget = limit.saturating_sub(suffix.len());
    let mut end = budget.min(trimmed.len());
    while end > 0 && !trimmed.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}{}", &trimmed[..end], suffix)
}

fn normalize_source(source: &str) -> String {
    let trimmed = source.trim();
    if trimmed.is_empty() {
        "Synapse X User Script".to_string()
    } else {
        truncate_bounded(trimmed, MAX_ERROR_SOURCE)
    }
}

fn normalize_message(message: &str) -> String {
    if message.trim().is_empty() {
        "unknown error (no message)".to_string()
    } else {
        truncate_bounded(message, MAX_ERROR_MESSAGE)
    }
}

fn normalize_traceback(traceback: &str) -> String {
    if traceback.trim().is_empty() {
        return String::new();
    }
    truncate_bounded(traceback, MAX_ERROR_TRACEBACK)
}

pub(crate) fn format_report(
    kind: ScriptErrorKind,
    source: &str,
    message: &str,
    traceback: &str,
) -> String {
    let source = normalize_source(source);
    let message = normalize_message(message);
    let traceback = normalize_traceback(traceback);
    let mut report = format!(
        "[Synapse X] {}\nKind: {}\nSource: {}\nMessage: {}\n",
        kind.title(),
        kind.label(),
        source,
        message,
    );
    if !traceback.is_empty() && traceback != message {
        report.push_str("Traceback:\n");
        report.push_str(&traceback);
        report.push('\n');
    }
    report
}

fn strip_legacy_prefix(diagnostic: &str) -> &str {
    if let Some(rest) = diagnostic.strip_prefix("chunk raised (pcall status ") {
        if let Some((_, tail)) = rest.split_once("): ") {
            return tail.trim();
        }
    }
    if let Some(rest) = diagnostic.strip_prefix("chunk raised (resume status ") {
        if let Some((_, tail)) = rest.split_once("): ") {
            return tail.trim();
        }
    }
    diagnostic
}

pub(crate) fn format_compile_error(source: &str, error: &str) -> String {
    let message = error.trim();
    let message = message.strip_prefix("compilation failed:").unwrap_or(message).trim();
    format_report(ScriptErrorKind::Syntax, source, message, "")
}

pub(crate) fn format_guest_failure(source: &str, faulted: bool, diagnostic: &str) -> String {
    let diagnostic = diagnostic.trim();
    let message = strip_legacy_prefix(diagnostic);
    let kind = if faulted || message.is_empty() {
        ScriptErrorKind::Internal
    } else if message.starts_with("guest VM not attached")
        || message.starts_with("guest VM")
        || message.starts_with("guest rejected the chunk")
        || message.starts_with("luau_load")
        || message.starts_with("guest state invalid")
        || message.starts_with("guest thread is not idle")
        || message.starts_with("invalid guest")
        || message.starts_with("dispatch did not complete")
        || message.starts_with("dispatch returned")
        || message.starts_with("could not release the guest")
        || message.starts_with("another chunk is still running")
        || message.starts_with("environment ")
        || message.starts_with("executor environment ")
    {
        ScriptErrorKind::Environment
    } else {
        ScriptErrorKind::Runtime
    };
    format_report(kind, source, message, "")
}

pub(crate) fn format_internal_error(context: &str, detail: &str) -> String {
    let message = if detail.trim().is_empty() {
        format!("{context}: unknown internal failure")
    } else {
        format!("{context}: {}", detail.trim())
    };
    format_report(ScriptErrorKind::Internal, "Synapse X Executor", &message, "")
}

pub(crate) fn clear() {
    let mut log = log().lock().unwrap_or_else(|p| p.into_inner());
    log.records.clear();
}

pub(crate) fn record(
    kind: ScriptErrorKind,
    source: &str,
    message: &str,
    traceback: &str,
) -> ScriptErrorRecord {
    let source = normalize_source(source);
    let message = normalize_message(message);
    let traceback = normalize_traceback(traceback);
    let mut log = log().lock().unwrap_or_else(|p| p.into_inner());
    let id = log.next_id;
    log.next_id = log.next_id.saturating_add(1);
    let record = ScriptErrorRecord { id, kind, source, message, traceback };
    while log.records.len() >= MAX_ERROR_HISTORY {
        log.records.pop_front();
    }
    log.records.push_back(record.clone());
    drop(log);
    trace::error(&format!(
        "script error #{} [{}]: {}",
        record.id,
        record.kind.label(),
        record.message.replace('\n', " | ")
    ));
    record
}

pub(crate) fn errors_since(after_id: u64) -> Vec<ScriptErrorRecord> {
    let log = log().lock().unwrap_or_else(|p| p.into_inner());
    log.records.iter().filter(|record| record.id > after_id).cloned().collect()
}

// One wire batch: the oldest records the caller has not seen yet. The pipe
// writes exactly this, and the UI asks again with the last id it received.
pub(crate) fn batch_since(after_id: u64, limit: usize) -> Vec<ScriptErrorRecord> {
    errors_since(after_id).into_iter().take(limit).collect()
}

#[cfg(test)]
pub(crate) static TEST_LOCK: Mutex<()> = Mutex::new(());

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn report_formatting_and_redaction_are_bounded() {
        let report = format_report(
            ScriptErrorKind::Runtime,
            "Synapse X User Script",
            "attempt to index nil",
            "Synapse X User Script:3\nstack",
        );
        assert!(report.contains("[Synapse X] Runtime Error"));
        assert!(report.contains("Kind: runtime"));
        assert!(report.contains("Source: Synapse X User Script"));
        assert!(report.contains("Message: attempt to index nil"));
        assert!(report.contains("Traceback:\nSynapse X User Script:3\nstack"));

        let huge = "x".repeat(MAX_ERROR_MESSAGE * 2);
        let truncated = normalize_message(&huge);
        assert!(truncated.len() <= MAX_ERROR_MESSAGE + 32);
        assert!(truncated.ends_with("[truncated]"));
    }

    #[test]
    fn compile_and_guest_failures_are_classified() {
        let compile = format_compile_error("Synapse X User Script", "compilation failed: :1: Expected ')'");
        assert!(compile.contains("Kind: syntax"));
        assert!(compile.contains("Message: :1: Expected ')'"));
        assert!(!compile.contains("compilation failed:"));

        let runtime = format_guest_failure(
            "Synapse X User Script",
            false,
            "chunk raised (pcall status 1): Synapse X User Script:2: boom",
        );
        assert!(runtime.contains("Kind: runtime"));
        assert!(runtime.contains("Message: Synapse X User Script:2: boom"));
        assert!(!runtime.contains("chunk raised"));

        let environment = format_guest_failure("Synapse X User Script", false, "guest VM not attached");
        assert!(environment.contains("Kind: environment"));

        let internal = format_internal_error("script execution", "panic payload");
        assert!(internal.contains("Kind: internal"));
        assert!(internal.contains("script execution: panic payload"));
    }

    #[test]
    fn error_ring_is_bounded_and_keeps_monotonic_ids() {
        let _guard = TEST_LOCK.lock().unwrap_or_else(|p| p.into_inner());
        clear();
        let start_id = {
            let first = record(ScriptErrorKind::Runtime, "script", "one", "");
            assert!(first.id > 0);
            first.id
        };
        for index in 0..(MAX_ERROR_HISTORY + 5) {
            record(ScriptErrorKind::Runtime, "script", &format!("error {index}"), "");
        }
        let all = errors_since(0);
        assert_eq!(all.len(), MAX_ERROR_HISTORY);
        assert!(all.windows(2).all(|pair| pair[0].id < pair[1].id));
        let newest = all.last().expect("newest error").id;
        assert!(errors_since(newest - 1).len() == 1);
        assert!(errors_since(newest).is_empty());
        clear();
        let next = record(ScriptErrorKind::Runtime, "script", "after clear", "");
        assert!(next.id > newest);
        let _ = start_id;
    }

    #[test]
    fn batch_since_returns_oldest_unseen_records_in_order() {
        let _guard = TEST_LOCK.lock().unwrap_or_else(|p| p.into_inner());
        clear();
        let base = errors_since(0).last().map(|record| record.id).unwrap_or(0);
        let mut ids = Vec::new();
        for index in 0..40 {
            ids.push(record(ScriptErrorKind::Runtime, "batch", &format!("batch {index}"), "").id);
        }
        let batch = batch_since(base, 32);
        assert_eq!(batch.len(), 32);
        assert_eq!(batch.first().map(|record| record.id), ids.first().copied());
        assert_eq!(batch.last().map(|record| record.id), Some(ids[31]));
        assert!(batch.windows(2).all(|pair| pair[0].id < pair[1].id));
        let rest = batch_since(batch.last().unwrap().id, 32);
        assert_eq!(rest.len(), 8);
        assert_eq!(rest.last().map(|record| record.id), ids.last().copied());
    }
}
