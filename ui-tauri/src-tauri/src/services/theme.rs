use serde_json::{json, Value};
use std::path::PathBuf;

use crate::services::paths;

fn button() -> Value {
    json!({
        "BackColor": "61, 61, 61, 255",
        "HoverColor": "44, 62, 78, 255",
        "ClickColor": "54, 72, 88, 255",
        "ForeColor": "255, 255, 255"
    })
}

fn chrome(section_extra: Value) -> Value {
    let mut base = json!({
        "BackColor": "51, 51, 51, 255",
        "BackgroundImageUrl": "",
        "TopBar": { "BackColor": "61, 61, 61, 255" },
        "synlabel": { "ForeColor": "255, 255, 255" },
        "Panel": { "BackColor": "61, 61, 61, 255" },
        "Button": button(),
        "Label": { "ForeColor": "255, 255, 255" },
        "Logo": { "BackgroundImageUrl": "" }
    });
    if let (Some(target), Some(extra)) = (base.as_object_mut(), section_extra.as_object()) {
        for (key, value) in extra {
            target.insert(key.clone(), value.clone());
        }
    }
    base
}

pub fn default_theme() -> Value {
    json!({
        "ExploitName": "Synapse X",
        "ShowVersion": false,
        "Editor Themes": [],
        "SynapseX": chrome(json!({
            "ListBox": {
                "BackColor": "61, 61, 61, 255",
                "ForeColor": "255, 255, 255"
            },
            "TabControl": {
                "BackColor": "61, 61, 61, 255",
                "ForeColor": "255, 255, 255"
            }
        })),
        "AccountKeyPrompt": chrome(json!({
            "TextBox": {
                "BackColor": "61, 61, 61, 255",
                "ForeColor": "255, 255, 255"
            }
        })),
        "ScriptHub": chrome(json!({
            "ListBox": {
                "BackColor": "30, 30, 30, 255",
                "ForeColor": "255, 255, 255"
            },
            "RichTextBox": {
                "BackColor": "30, 30, 30, 255",
                "ForeColor": "255, 255, 255"
            }
        })),
        "Options": chrome(json!({
            "Panel": { "BackColor": "30, 30, 30, 255" },
            "mainPanel": { "BackColor": "30, 30, 30, 255" },
            "CheckBox": { "ForeColor": "255, 255, 255" },
            "ComboBox": {
                "BackColor": "61, 61, 61, 255",
                "ForeColor": "255, 255, 255"
            }
        })),
        "ClientManager": chrome(json!({
            "Panel": { "BackColor": "51, 51, 51, 255" },
            "mainPanel": { "BackColor": "30, 30, 30, 255" },
            "CheckBox": { "ForeColor": "255, 255, 255" },
            "RichTextBox": {
                "BackColor": "30, 30, 30, 255",
                "ForeColor": "255, 255, 255"
            }
        }))
    })
}

pub fn load_or_create() -> Value {
    let folder = paths::theme();
    let _ = std::fs::create_dir_all(&folder);
    let file = folder.join("theme.json");
    if let Ok(text) = std::fs::read_to_string(&file) {
        if let Ok(value) = serde_json::from_str::<Value>(&text) {
            return value;
        }
    }
    let value = default_theme();
    if let Ok(text) = serde_json::to_string_pretty(&value) {
        let _ = std::fs::write(&file, text);
    }
    value
}

pub fn editor_html_path() -> Option<PathBuf> {
    let path = paths::theme().join("editor.html");
    path.is_file().then_some(path)
}
