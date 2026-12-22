use tauri::{AppHandle, State};

use crate::models::Settings;
use crate::services::{paths, settings, theme, windows};
use crate::state::AppState;

#[tauri::command]
pub fn settings_get(state: State<'_, AppState>) -> Settings {
    state.settings_snapshot()
}

#[tauri::command]
pub fn settings_update(app: AppHandle, state: State<'_, AppState>, settings: Settings) -> Settings {
    let previous = {
        let mut current = state.settings.lock().unwrap_or_else(|e| e.into_inner());
        let previous = current.clone();
        *current = settings.clone();
        previous
    };
    windows::apply_top_most(&app, &settings);
    if previous.console_enabled != settings.console_enabled {
        if settings.console_enabled {
            windows::show_console(&app, &settings);
        } else {
            windows::close_console(&app);
        }
    }
    use tauri::Emitter;
    let _ = app.emit("settings-changed", &settings);
    settings
}

#[tauri::command]
pub fn settings_save(state: State<'_, AppState>) -> Result<(), String> {
    if state.no_save.load(std::sync::atomic::Ordering::SeqCst) {
        return Ok(());
    }
    settings::save(&state.settings_snapshot()).map_err(|error| error.to_string())
}

#[tauri::command]
pub fn settings_reset(app: AppHandle, state: State<'_, AppState>) {
    state
        .no_save
        .store(true, std::sync::atomic::Ordering::SeqCst);
    let _ = std::fs::remove_file(paths::settings());
    app.restart();
}

#[tauri::command]
pub fn theme_get() -> serde_json::Value {
    theme::load_or_create()
}

#[tauri::command]
pub fn theme_editor_html() -> Option<String> {
    theme::editor_html_path().and_then(|path| std::fs::read_to_string(path).ok())
}

#[tauri::command]
pub fn theme_dir() -> String {
    paths::theme().to_string_lossy().into_owned()
}
