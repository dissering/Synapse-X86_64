                                                                                 
                                                                              
                   
   
                                                                                      

use std::fs::{File, OpenOptions};
use std::fmt::Write as _;
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

static LOG: Mutex<Option<File>> = Mutex::new(None);
static START: OnceLock<u128> = OnceLock::new();

pub fn path() -> PathBuf {
    if let Ok(value) = std::env::var("ELIXIR_EXEC_LOG") {
        if !value.trim().is_empty() {
            return PathBuf::from(value);
        }
    }
    let base = std::env::var("LOCALAPPDATA").unwrap_or_else(|_| ".".to_string());
    PathBuf::from(base).join("synapse_x_executor").join("log.txt")
}

fn now_millis() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|value| value.as_millis())
        .unwrap_or(0)
}

pub fn panic_payload_text(payload: &(dyn std::any::Any + Send)) -> String {
    if let Some(text) = payload.downcast_ref::<&str>() {
        (*text).to_string()
    } else if let Some(text) = payload.downcast_ref::<String>() {
        text.clone()
    } else {
        "non-string panic payload".to_string()
    }
}

pub fn install_panic_hook() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        std::panic::set_hook(Box::new(|info| {
            let location = info
                .location()
                .map(|location| format!("{}:{}:{}", location.file(), location.line(), location.column()))
                .unwrap_or_else(|| "unknown".to_string());
            let payload = panic_payload_text(info.payload());
            let start = *START.get_or_init(now_millis);
            let elapsed = now_millis().saturating_sub(start);
            let line = format!("[+{elapsed:>7}ms] panic {payload} at {location}\n");
            let file = path();
            if let Some(parent) = file.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            if let Ok(mut handle) = OpenOptions::new().create(true).append(true).open(&file) {
                let _ = handle.write_all(line.as_bytes());
                let _ = handle.flush();
            }
        }));
    });
}

pub fn init(context: &str) {
    install_panic_hook();
    let start = *START.get_or_init(now_millis);
    let file = path();
    if let Some(parent) = file.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    match OpenOptions::new().create(true).append(true).open(&file) {
        Ok(handle) => {
            if let Ok(mut slot) = LOG.lock() {
                *slot = Some(handle);
            }
            write("info", &format!("=== {context} start (epoch ms {start}) ==="));
            write("info", &format!("log file {}", file.display()));
        }
        Err(error) => {
                                                                                   
            let _ = error;
        }
    }
}

pub fn write(level: &str, message: &str) {
    let start = *START.get_or_init(now_millis);
    let elapsed = now_millis().saturating_sub(start);
    if let Ok(mut slot) = LOG.lock() {
        if let Some(handle) = slot.as_mut() {
            // Format first, then write once: writeln! straight to the File issues
            // one WriteFile per format fragment, which dominates this call.
            let mut line = String::with_capacity(level.len() + message.len() + 24);
            let _ = writeln!(line, "[+{elapsed:>7}ms] {level:<5} {message}");
            let _ = handle.write_all(line.as_bytes());
        }
    }
}

pub fn info(message: &str) {
    write("info", message);
}

pub fn warn(message: &str) {
    write("warn", message);
}

pub fn error(message: &str) {
    write("error", message);
}

pub fn notes(context: &str, notes: &[String]) {
    if notes.is_empty() {
        return;
    }

    let start = *START.get_or_init(now_millis);
    let mut output = String::new();
    for note in notes {
        let elapsed = now_millis().saturating_sub(start);
        let _ = writeln!(output, "[+{elapsed:>7}ms] note  {context}: {note}");
    }
    if let Ok(mut slot) = LOG.lock() {
        if let Some(handle) = slot.as_mut() {
            let _ = handle.write_all(output.as_bytes());
            let _ = handle.flush();
        }
    }
}
