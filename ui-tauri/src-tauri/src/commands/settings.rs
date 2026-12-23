use std::path::Path;

use tauri::ipc::Response;
use tauri::{AppHandle, State};

use crate::models::Settings;
use crate::services::{paths, settings, theme, windows};
use crate::state::AppState;

/// The license key is write-only from the webview: it never crosses back out.
fn redacted(settings: &Settings) -> Settings {
    let mut view = settings.clone();
    view.current_key.clear();
    view
}

#[tauri::command]
pub fn settings_get(state: State<'_, AppState>) -> Settings {
    redacted(&state.settings_snapshot())
}

#[tauri::command]
pub async fn settings_update(
    app: AppHandle,
    state: State<'_, AppState>,
    mut settings: Settings,
) -> Result<Settings, String> {
    let previous = {
        let mut current = state.settings.lock().unwrap_or_else(|e| e.into_inner());
        let previous = current.clone();
        // settings_get blanks the key, so an empty value means "unchanged",
        // never "clear it"; otherwise any settings update from the UI would
        // wipe a stored key.
        if settings.current_key.is_empty() {
            settings.current_key = current.current_key.clone();
        }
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
    let view = redacted(&settings);
    use tauri::Emitter;
    let _ = app.emit("settings-changed", &view);
    Ok(view)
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
    settings::reset();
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

/// Validates and copies a chosen image or video into the managed media folder.
/// Returns the stored path, which is what settings keeps.
#[tauri::command]
pub fn theme_media_import(path: String) -> Result<String, String> {
    settings::import_media(Path::new(&path)).map_err(|error| error.to_string())
}

/// Raw bytes of a stored background, so the webview never needs a filesystem
/// scope or the asset protocol to display it.
#[tauri::command]
pub fn theme_media_load(path: String) -> Result<Response, String> {
    settings::read_media(&path)
        .map(Response::new)
        .map_err(|error| error.to_string())
}
