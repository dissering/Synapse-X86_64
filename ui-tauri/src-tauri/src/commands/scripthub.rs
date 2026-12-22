use crate::services::scripthub;

#[tauri::command]
pub async fn scriptblox_browse(page: i32) -> Result<crate::models::ScriptbloxPage, String> {
    scripthub::browse(page).await
}

#[tauri::command]
pub async fn scriptblox_search(query: String, page: i32) -> Result<crate::models::ScriptbloxPage, String> {
    scripthub::search(&query, page).await
}

#[tauri::command]
pub async fn scriptblox_get(id: String) -> Result<crate::models::ScriptbloxScript, String> {
    scripthub::get_script(&id).await
}

#[tauri::command]
pub async fn scriptblox_raw(id: String) -> Result<String, String> {
    scripthub::get_raw(&id).await
}

#[tauri::command]
pub async fn fetch_image(url: String) -> Result<String, String> {
    scripthub::fetch_image_data_url(&url).await
}

#[tauri::command]
pub async fn fetch_player_headshot(user_id: i64) -> Result<String, String> {
    scripthub::fetch_player_headshot(user_id).await
}
