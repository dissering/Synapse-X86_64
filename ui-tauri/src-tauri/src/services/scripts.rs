use crate::services::paths;

const INVALID_FILE_NAME_CHARS: &[char] = &['<', '>', ':', '"', '/', '\\', '|', '?', '*'];

pub fn is_supported_name(name: &str) -> bool {
    if name.trim().is_empty() || name != std::path::Path::new(name).file_name().and_then(|n| n.to_str()).unwrap_or("") {
        return false;
    }
    if name.chars().any(|c| INVALID_FILE_NAME_CHARS.contains(&c) || c.is_control()) {
        return false;
    }
    let lower = name.to_lowercase();
    lower.ends_with(".lua") || lower.ends_with(".luau") || lower.ends_with(".txt")
}

fn resolve(name: &str) -> Option<std::path::PathBuf> {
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

pub fn read(name: &str) -> Result<String, String> {
    let path = resolve(name).ok_or_else(|| format!("Invalid script name: {name}"))?;
    if !path.is_file() {
        return Err(format!("Script not found: {name}"));
    }
    if is_reparse_point(&path) {
        return Err("Script is a link and will not be followed.".to_string());
    }
    std::fs::read_to_string(&path).map_err(|error| format!("Could not open the script: {error}"))
}

pub fn read_any_path(path: &str) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|error| format!("Could not open the file: {error}"))
}

pub fn write_any_path(path: &str, content: &str) -> Result<(), String> {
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

fn is_reparse_point(path: &std::path::Path) -> bool {
    std::fs::symlink_metadata(path)
        .map(|metadata| metadata.file_type().is_symlink())
        .unwrap_or(false)
}
