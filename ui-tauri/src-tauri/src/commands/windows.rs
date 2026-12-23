use tauri::{AppHandle, State};

use crate::models::Settings;
use crate::services::windows;

/// Window commands that need application state rather than the JS window API.
/// Async so WebView2 creation runs off the UI thread; a synchronous command
/// deadlocks the webview builder and leaves a blank white window.
#[tauri::command]
pub async fn window_open(
    app: AppHandle,
    state: State<'_, crate::state::AppState>,
    kind: String,
) -> Result<(), String> {
    let kind = match kind.as_str() {
        "console" => windows::WindowKind::Console,
        "options" => windows::WindowKind::Options,
        "scripthub" => windows::WindowKind::ScriptHub,
        "clientmanager" => windows::WindowKind::ClientManager,
        other => return Err(format!("Unknown window: {other}")),
    };
    windows::open(&app, kind, &state.settings_snapshot())
}

#[tauri::command]
pub fn window_apply_top_most(app: AppHandle, state: State<'_, crate::state::AppState>) {
    let settings: Settings = state.settings_snapshot();
    windows::apply_top_most(&app, &settings);
}
