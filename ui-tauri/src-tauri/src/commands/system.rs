use serde_json::Value;
use tauri::AppHandle;

use crate::models::UpdateInfo;

pub const CURRENT_VERSION: &str = "v0.3.4";
const RELEASES_API: &str =
    "https://api.github.com/repos/dissering/Synapse-X86_64/releases/latest";

fn normalize_tag(value: &str) -> String {
    value.trim().trim_start_matches(['v', 'V']).to_string()
}

fn version_parts(value: &str) -> Option<Vec<u64>> {
    let normalized = normalize_tag(value);
    let core = normalized.split(['-', '+']).next()?;
    let mut parts = Vec::new();
    for part in core.split('.') {
        parts.push(part.parse::<u64>().ok()?);
    }
    Some(parts)
}

fn is_newer(current: &str, latest: &str) -> bool {
    match (version_parts(current), version_parts(latest)) {
        (Some(current), Some(latest)) => latest > current,
        _ => normalize_tag(current).to_lowercase() != normalize_tag(latest).to_lowercase(),
    }
}

#[tauri::command]
pub async fn check_update() -> UpdateInfo {
    let mut info = UpdateInfo {
        available: false,
        current_version: CURRENT_VERSION.to_string(),
        latest_version: String::new(),
        release_url: String::new(),
    };
    let client = match reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(15))
        .user_agent("SynapseX-Updater/1.0")
        .build()
    {
        Ok(client) => client,
        Err(_) => return info,
    };
    let Ok(response) = client.get(RELEASES_API).send().await else {
        return info;
    };
    if !response.status().is_success() {
        return info;
    }
    let Ok(root) = response.json::<Value>().await else {
        return info;
    };
    let latest = root.get("tag_name").and_then(Value::as_str).unwrap_or("");
    info.latest_version = latest.to_string();
    info.release_url = root.get("html_url").and_then(Value::as_str).unwrap_or("").to_string();
    info.available = !latest.trim().is_empty() && is_newer(CURRENT_VERSION, latest);
    info
}

#[tauri::command]
pub fn app_version() -> &'static str {
    CURRENT_VERSION
}

#[tauri::command]
pub fn exit_app(app: AppHandle) {
    app.exit(0);
}
