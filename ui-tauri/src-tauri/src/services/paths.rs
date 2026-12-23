use std::env;
use std::path::{Path, PathBuf};

/// Mirrors UserDataPaths.cs: everything lives under %LOCALAPPDATA%\Synapse X.
pub fn local_app_data() -> PathBuf {
    env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| env::temp_dir())
}

pub fn root() -> PathBuf {
    local_app_data().join("Synapse X")
}

pub fn autoexec() -> PathBuf {
    root().join("autoexec")
}

pub fn scripts() -> PathBuf {
    root().join("scripts")
}

pub fn theme() -> PathBuf {
    root().join("theme")
}

pub fn tabs() -> PathBuf {
    root().join("lib").join("tabs")
}

pub fn scripthub() -> PathBuf {
    root().join("lib").join("scripthub")
}

pub fn settings() -> PathBuf {
    root().join("lib").join("settings.txt")
}

pub fn webview2() -> PathBuf {
    root().join("lib").join("WebView2Files")
}

pub fn errors_log() -> PathBuf {
    root().join("errors.log")
}

pub fn workspace() -> PathBuf {
    root().join("workspace")
}

fn ensure_dir(path: &Path) {
    if let Err(error) = std::fs::create_dir_all(path) {
        // A folder that cannot be created must not stop the app from running;
        // the commands that need it report the failure when they are used.
        eprintln!("Synapse X: could not create {}: {error}", path.display());
    }
}

pub fn ensure_dirs() {
    for path in [
        root(),
        autoexec(),
        scripts(),
        theme(),
        tabs(),
        scripthub(),
        workspace(),
    ] {
        ensure_dir(&path);
    }
    if let Some(parent) = settings().parent() {
        ensure_dir(parent);
    }
    ensure_dir(&webview2());
}
