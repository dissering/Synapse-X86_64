use serde::{Deserialize, Serialize};

use crate::models::TabData;
use crate::services::paths;

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct DiskTab {
    #[serde(alias = "name")]
    name: String,
    #[serde(alias = "content", default)]
    content: String,
    #[serde(alias = "fileName")]
    file_name: String,
}

pub fn list() -> Vec<TabData> {
    let folder = paths::tabs();
    let _ = std::fs::create_dir_all(&folder);
    let Ok(entries) = std::fs::read_dir(&folder) else {
        return Vec::new();
    };
    let mut tabs = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().map(|extension| !extension.eq_ignore_ascii_case("json")).unwrap_or(true) {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        // One damaged saved tab must not leave the editor with no tab.
        let Ok(tab) = serde_json::from_str::<DiskTab>(&text) else {
            continue;
        };
        tabs.push(TabData {
            name: tab.name,
            content: tab.content,
            file_name: tab.file_name,
        });
    }
    tabs
}

pub fn save(tab: &TabData) -> Result<(), String> {
    if tab.content.trim().is_empty() {
        return Ok(());
    }
    let folder = paths::tabs();
    std::fs::create_dir_all(&folder).map_err(|error| error.to_string())?;
    let disk = DiskTab {
        name: tab.name.clone(),
        content: tab.content.clone(),
        file_name: tab.file_name.clone(),
    };
    let text = serde_json::to_string_pretty(&disk).map_err(|error| error.to_string())?;
    std::fs::write(folder.join(format!("{}.json", tab.file_name)), text)
        .map_err(|error| error.to_string())
}

pub fn rename(old_name: &str, new_name: &str) -> Result<(), String> {
    let folder = paths::tabs();
    let Ok(entries) = std::fs::read_dir(&folder) else {
        return Ok(());
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let Ok(tab) = serde_json::from_str::<DiskTab>(&text) else {
            continue;
        };
        if tab.name == old_name {
            let target = folder.join(format!("{new_name}.json"));
            return std::fs::rename(&path, &target)
                .map_err(|error| format!("Could not rename the tab file: {error}"));
        }
    }
    Ok(())
}

pub fn delete(name: &str) {    let folder = paths::tabs();
    let Ok(entries) = std::fs::read_dir(&folder) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let Ok(tab) = serde_json::from_str::<DiskTab>(&text) else {
            continue;
        };
        if tab.name == name {
            let _ = std::fs::remove_file(&path);
            break;
        }
    }
}

pub fn clear() {
    let folder = paths::tabs();
    let Ok(entries) = std::fs::read_dir(&folder) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().map(|extension| extension.eq_ignore_ascii_case("json")).unwrap_or(false) {
            let _ = std::fs::remove_file(path);
        }
    }
}
