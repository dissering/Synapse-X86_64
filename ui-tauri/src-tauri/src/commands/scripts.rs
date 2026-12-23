use crate::services::{paths, scripts};

/// The user data folders the UI can open or display.
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderPaths {
    pub autoexec: String,
    pub workspace: String,
    pub scripts: String,
}

#[tauri::command]
pub fn scripts_folder() -> String {
    paths::scripts().to_string_lossy().into_owned()
}

#[tauri::command]
pub fn get_paths() -> FolderPaths {
    FolderPaths {
        autoexec: paths::autoexec().to_string_lossy().into_owned(),
        workspace: paths::workspace().to_string_lossy().into_owned(),
        scripts: paths::scripts().to_string_lossy().into_owned(),
    }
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

fn open_folder_path(folder: &std::path::Path) -> Result<(), String> {
    std::fs::create_dir_all(folder)
        .map_err(|error| format!("Could not create {}: {error}", folder.display()))?;
    #[cfg(windows)]
    let opener = "explorer.exe";
    #[cfg(target_os = "macos")]
    let opener = "open";
    #[cfg(not(any(windows, target_os = "macos")))]
    let opener = "xdg-open";
    std::process::Command::new(opener)
        .arg(folder)
        .spawn()
        .map(|_| ())
        .map_err(|error| format!("Could not open {}: {error}", folder.display()))
}

#[tauri::command]
pub fn open_autoexec_folder() -> Result<(), String> {
    open_folder_path(&paths::autoexec())
}

#[tauri::command]
pub fn open_workspace_folder() -> Result<(), String> {
    open_folder_path(&paths::workspace())
}

#[tauri::command]
pub fn open_scripts_folder() -> Result<(), String> {
    open_folder_path(&paths::scripts())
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
    open_folder_path(&folder)
}
