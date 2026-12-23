use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

pub(crate) const SESSION_RESET_TEXT: &str = "__synx_session_reset__";
// Same 750 ms poll as errors; 512 records keeps a poll interval of normal
// print/warn traffic before the ring starts overwriting.
pub(crate) const MAX_OUTPUT_HISTORY: usize = 512;
pub(crate) const MAX_OUTPUT_TEXT: usize = 8 * 1024;
pub(crate) const MAX_OUTPUT_BATCH: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OutputLevel {
    Info = 0,
    Warning = 1,
    Error = 2,
}

impl OutputLevel {
    pub(crate) fn code(self) -> u8 {
        self as u8
    }
}

#[derive(Clone, Debug)]
pub(crate) struct OutputRecord {
    pub(crate) id: u64,
    pub(crate) level: OutputLevel,
    pub(crate) text: String,
}

// Mirrors the UI's console toggle. When off, executor output is not recorded
// or displayed; script errors are forwarded to the Roblox console instead.
static ENABLED: AtomicBool = AtomicBool::new(true);

pub(crate) fn set_enabled(enabled: bool) {
    ENABLED.store(enabled, Ordering::Release);
}

pub(crate) fn enabled() -> bool {
    ENABLED.load(Ordering::Acquire)
}

struct OutputLog {
    next_id: u64,
    records: VecDeque<OutputRecord>,
}

impl OutputLog {
    fn new() -> Self {
        Self { next_id: 1, records: VecDeque::with_capacity(MAX_OUTPUT_HISTORY) }
    }
}

fn log() -> &'static Mutex<OutputLog> {
    static LOG: OnceLock<Mutex<OutputLog>> = OnceLock::new();
    LOG.get_or_init(|| Mutex::new(OutputLog::new()))
}

fn truncate_bounded(text: &str, limit: usize) -> String {
    let trimmed = text.trim_end_matches(['\r', '\n']);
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

pub(crate) fn record(level: OutputLevel, text: &str) -> OutputRecord {
    let text = truncate_bounded(text, MAX_OUTPUT_TEXT);
    let mut log = log().lock().unwrap_or_else(|poison| poison.into_inner());
    let id = log.next_id;
    log.next_id = log.next_id.saturating_add(1);
    let record = OutputRecord { id, level, text };
    if log.records.len() >= MAX_OUTPUT_HISTORY {
        log.records.pop_front();
    }
    log.records.push_back(record.clone());
    record
}

pub(crate) fn output_since(after_id: u64, limit: usize) -> Vec<OutputRecord> {
    let log = log().lock().unwrap_or_else(|poison| poison.into_inner());
    log.records.iter().filter(|record| record.id > after_id).take(limit).cloned().collect()
}

#[cfg(test)]
fn clear() {
    let mut log = log().lock().unwrap_or_else(|poison| poison.into_inner());
    log.records.clear();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn output_ring_is_bounded_and_monotonic() {
        clear();
        let first = record(OutputLevel::Info, "hello\n");
        assert_eq!(first.text, "hello");
        assert!(first.id > 0);
        for index in 0..(MAX_OUTPUT_HISTORY + 5) {
            record(OutputLevel::Warning, &format!("warning {index}"));
        }
        let all = output_since(0, MAX_OUTPUT_HISTORY);
        assert_eq!(all.len(), MAX_OUTPUT_HISTORY);
        assert!(all.windows(2).all(|pair| pair[0].id < pair[1].id));
        let newest = all.last().expect("newest output").id;
        assert_eq!(output_since(newest - 1, MAX_OUTPUT_HISTORY).len(), 1);
        assert!(output_since(newest, MAX_OUTPUT_HISTORY).is_empty());
        clear();
    }
}
