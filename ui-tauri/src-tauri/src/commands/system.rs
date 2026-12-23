use tauri::AppHandle;

use crate::models::UpdateInfo;
use crate::services::update;

#[tauri::command]
pub async fn check_update() -> UpdateInfo {
    update::check().await
}

/// Downloads the latest release, verifies its SHA-256 and queues the
/// self-replacement helper. The UI closes afterwards so the helper can swap
/// the executable.
#[tauri::command]
pub async fn download_update(app: AppHandle) -> Result<(), String> {
    update::download_and_apply(&app).await
}

#[tauri::command]
pub fn cancel_update() {
    update::cancel();
}

#[tauri::command]
pub fn app_version() -> String {
    update::display_version()
}

#[tauri::command]
pub fn exit_app(app: AppHandle) {
    app.exit(0);
}
