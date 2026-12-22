use crate::services::{paths, scripts};

#[tauri::command]
pub fn scripts_folder() -> String {
    paths::scripts().to_string_lossy().into_owned()
}

#[tauri::command]
pub fn scripts_list() -> Vec<String> {
    scripts::list()
}

#[tauri::command]
pub fn scripts_read(name: String) -> Result<String, String> {
    scripts::read(&name)
}

#[tauri::command]
pub fn scripts_create(name: String) -> Result<(), String> {
    scripts::create(&name)
}

#[tauri::command]
pub fn scripts_rename(old_name: String, new_name: String) -> Result<(), String> {
    scripts::rename(&old_name, &new_name)
}

#[tauri::command]
pub fn scripts_delete(name: String) -> Result<(), String> {
    scripts::delete(&name)
}

#[tauri::command]
pub fn file_read(path: String) -> Result<String, String> {
    scripts::read_any_path(&path)
}

#[tauri::command]
pub fn file_write(path: String, content: String) -> Result<(), String> {
    scripts::write_any_path(&path, &content)
}

#[tauri::command]
pub fn open_folder(kind: String) -> Result<(), String> {
    let folder = match kind.as_str() {
        "autoexec" => paths::autoexec(),
        "workspace" => paths::workspace(),
        "scripts" => paths::scripts(),
        "tabs" => paths::tabs(),
        "scripthub" => paths::scripthub(),
        "theme" => paths::theme(),
        other => return Err(format!("Unknown folder: {other}")),
    };
    std::fs::create_dir_all(&folder).map_err(|error| error.to_string())?;
    std::process::Command::new("explorer.exe")
        .arg(&folder)
        .spawn()
        .map(|_| ())
        .map_err(|error| format!("Could not open the folder: {error}"))
}
