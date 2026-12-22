use crate::models::TabData;
use crate::services::{paths, tabs};

#[tauri::command]
pub fn tabs_list() -> Vec<TabData> {
    tabs::list()
}

#[tauri::command]
pub fn tabs_save(tab: TabData) -> Result<(), String> {
    tabs::save(&tab)
}

#[tauri::command]
pub fn tabs_delete(name: String) {
    tabs::delete(&name)
}

#[tauri::command]
pub fn tabs_rename(old_name: String, new_name: String) -> Result<(), String> {
    tabs::rename(&old_name, &new_name)
}

#[tauri::command]
pub fn tabs_clear() {
    tabs::clear()
}

#[tauri::command]
pub fn tabs_folder() -> String {
    paths::tabs().to_string_lossy().into_owned()
}
