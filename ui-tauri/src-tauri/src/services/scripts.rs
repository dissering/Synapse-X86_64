use std::io::Read;
use std::path::{Path, PathBuf};

use crate::services::paths;

const INVALID_FILE_NAME_CHARS: &[char] = &['<', '>', ':', '"', '/', '\\', '|', '?', '*'];

/// One cap for every script or file payload the UI handles: editor reads and
/// writes, the MCP file tools, autoexec and the executor pipe. The executor
/// carries lengths as u32, so the value must stay well inside that range.
pub const MAX_SCRIPT_BYTES: usize = 256 * 1024 * 1024;

const _: () = {
    assert!(MAX_SCRIPT_BYTES <= u32::MAX as usize);
    assert!(MAX_SCRIPT_BYTES <= u32::MAX as usize / 2);
};

/// The exact length check shared by every file path: the cap itself passes,
/// one byte over does not.
pub fn within_cap(len: u64) -> bool {
    len <= MAX_SCRIPT_BYTES as u64
}

pub fn is_supported_name(name: &str) -> bool {
    if name.trim().is_empty() || name != Path::new(name).file_name().and_then(|n| n.to_str()).unwrap_or("") {
        return false;
    }
    if name.chars().any(|c| INVALID_FILE_NAME_CHARS.contains(&c) || c.is_control()) {
        return false;
    }
    let lower = name.to_lowercase();
    lower.ends_with(".lua") || lower.ends_with(".luau") || lower.ends_with(".txt")
}

fn resolve(name: &str) -> Option<PathBuf> {
    if !is_supported_name(name) {
        return None;
    }
    let root = paths::scripts();
    let candidate = root.join(name);
    let parent = candidate.parent()?;
    let parent = std::fs::canonicalize(parent).ok()?;
    let root = std::fs::canonicalize(&root).ok()?;
    if !parent.starts_with(&root) {
        return None;
    }
    let candidate = parent.join(candidate.file_name()?);
    Some(candidate)
}

pub fn list() -> Vec<String> {
    let folder = paths::scripts();
    let _ = std::fs::create_dir_all(&folder);
    let mut names: Vec<String> = std::fs::read_dir(&folder)
        .map(|entries| {
            entries
                .flatten()
                .filter_map(|entry| entry.file_name().to_str().map(|name| name.to_string()))
                .filter(|name| is_supported_name(name))
                .collect()
        })
        .unwrap_or_default();
    names.sort_by(|a, b| a.to_lowercase().cmp(&b.to_lowercase()));
    names
}

/// Reads text with a hard cap: at most `cap` bytes are buffered, and a file
/// that is exactly the cap is accepted while one byte more is refused.
fn read_text_with_cap(path: &Path, cap: usize, label: &str) -> Result<String, String> {
    let file = std::fs::File::open(path)
        .map_err(|error| format!("Could not open the {label}: {error}"))?;
    let mut bytes = Vec::new();
    file.take(cap as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("Could not open the {label}: {error}"))?;
    if bytes.len() > cap {
        return Err(format!("The {label} is over the {cap} byte limit."));
    }
    String::from_utf8(bytes).map_err(|_| format!("The {label} is not valid UTF-8 text."))
}

pub fn read(name: &str) -> Result<String, String> {
    let path = resolve(name).ok_or_else(|| format!("Invalid script name: {name}"))?;
    if !path.is_file() {
        return Err(format!("Script not found: {name}"));
    }
    if is_reparse_point(&path) {
        return Err("Script is a link and will not be followed.".to_string());
    }
    read_text_with_cap(&path, MAX_SCRIPT_BYTES, "script")
}

pub fn read_any_path(path: &str) -> Result<String, String> {
    read_text_with_cap(Path::new(path), MAX_SCRIPT_BYTES, "file")
}

pub fn write_any_path(path: &str, content: &str) -> Result<(), String> {
    if !within_cap(content.len() as u64) {
        return Err(format!(
            "The file is over the {MAX_SCRIPT_BYTES} byte limit."
        ));
    }
    std::fs::write(path, content).map_err(|error| format!("Could not save the file: {error}"))
}

pub fn create(name: &str) -> Result<(), String> {
    let path = resolve(name).ok_or_else(|| "Use a file name ending in .lua, .luau, or .txt.".to_string())?;
    std::fs::create_dir_all(paths::scripts()).map_err(|e| e.to_string())?;
    std::fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&path)
        .map(|_| ())
        .map_err(|error| format!("Could not create the script: {error}"))
}

pub fn rename(old: &str, new: &str) -> Result<(), String> {
    let old_path = resolve(old).ok_or_else(|| format!("Invalid script name: {old}"))?;
    let new_path = resolve(new).ok_or_else(|| "Use a file name ending in .lua, .luau, or .txt.".to_string())?;
    if old_path.to_string_lossy().eq_ignore_ascii_case(&new_path.to_string_lossy()) {
        return Ok(());
    }
    std::fs::rename(&old_path, &new_path)
        .map_err(|error| format!("Could not rename the script: {error}"))
}

pub fn delete(name: &str) -> Result<(), String> {
    let path = resolve(name).ok_or_else(|| format!("Invalid script name: {name}"))?;
    trash::delete(&path).map_err(|error| format!("Could not delete the script: {error}"))
}

fn is_reparse_point(path: &Path) -> bool {
    std::fs::symlink_metadata(path)
        .map(|metadata| metadata.file_type().is_symlink())
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    fn temp_file(contents: &[u8]) -> PathBuf {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let path = std::env::temp_dir().join(format!(
            "synx-scripts-cap-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::SeqCst)
        ));
        std::fs::write(&path, contents).unwrap();
        path
    }

    #[test]
    fn script_cap_boundary_is_exact() {
        assert_eq!(MAX_SCRIPT_BYTES, 256 * 1024 * 1024);
        assert!(within_cap(0));
        assert!(within_cap(MAX_SCRIPT_BYTES as u64));
        assert!(!within_cap(MAX_SCRIPT_BYTES as u64 + 1));
        assert!(!within_cap(u64::MAX));
    }

    #[test]
    fn capped_read_accepts_the_limit_and_refuses_one_more() {
        let path = temp_file(b"12345");
        assert_eq!(read_text_with_cap(&path, 5, "file").unwrap(), "12345");
        assert_eq!(
            read_text_with_cap(&path, 4, "file").unwrap_err(),
            "The file is over the 4 byte limit."
        );
        let _ = std::fs::remove_file(path);
    }
}
