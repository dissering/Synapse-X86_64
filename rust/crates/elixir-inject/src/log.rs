                                                                              

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

static SINK: Mutex<Option<File>> = Mutex::new(None);
static START: OnceLock<u128> = OnceLock::new();

pub fn default_path() -> PathBuf {
    let base = std::env::var("LOCALAPPDATA").unwrap_or_else(|_| ".".to_string());
    let stamp = now_millis();
    PathBuf::from(base)
        .join("synapse_x_executor")
        .join(format!("injection-{stamp}.log"))
}

pub fn now_millis() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|value| value.as_millis())
        .unwrap_or(0)
}

pub fn init(path: PathBuf) -> PathBuf {
    let _ = START.get_or_init(now_millis);
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    match OpenOptions::new().create(true).append(true).open(&path) {
        Ok(handle) => {
            if let Ok(mut slot) = SINK.lock() {
                *slot = Some(handle);
            }
        }
        Err(error) => {
            println!("[warn ] could not open log file {}: {error}", path.display());
        }
    }
    path
}

fn emit(level: &str, message: &str) {
    let start = *START.get_or_init(now_millis);
    let elapsed = now_millis().saturating_sub(start);
    println!("[{elapsed:>7}ms] {level:<5} {message}");
    if let Ok(mut slot) = SINK.lock() {
        if let Some(handle) = slot.as_mut() {
            let _ = writeln!(handle, "[{elapsed:>7}ms] {level:<5} {message}");
            let _ = handle.flush();
        }
    }
}

pub fn step(message: &str) {
    emit("step", message);
}

pub fn info(message: &str) {
    emit("info", message);
}

pub fn ok(message: &str) {
    emit("ok", message);
}

pub fn warn(message: &str) {
    emit("warn", message);
}

pub fn error(message: &str) {
    emit("error", message);
}
