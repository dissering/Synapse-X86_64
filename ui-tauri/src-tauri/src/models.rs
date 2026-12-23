use serde::{Deserialize, Serialize};

/// User-facing appearance settings. Colours are normalised `#rrggbb` strings;
/// the binary format stores them as three bytes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ThemeSettings {
    /// Copied media file under `%LOCALAPPDATA%\Synapse X\theme\media`, or empty.
    pub background_path: String,
    /// Opacity of the background layer, 0-100.
    pub background_opacity: u8,
    /// Overlay colour drawn over the background for readability.
    pub dim_color: String,
    /// Overlay opacity, 0-100.
    pub dim_opacity: u8,
    pub accent_color: String,
    pub text_color: String,
    /// Panel corner radius in pixels; 0 keeps the square WinForms look.
    pub corner_radius: u16,
    /// Surface opacities, 0-100: 100 is opaque and 0 is clear.
    pub form_opacity: u8,
    pub topbar_opacity: u8,
    pub panel_opacity: u8,
    pub button_opacity: u8,
    pub list_opacity: u8,
    pub tab_opacity: u8,
    pub input_opacity: u8,
    pub editor_opacity: u8,
}

impl Default for ThemeSettings {
    fn default() -> Self {
        Self {
            background_path: String::new(),
            background_opacity: 100,
            dim_color: "#000000".to_string(),
            dim_opacity: 0,
            accent_color: "#2c3e4e".to_string(),
            text_color: "#ffffff".to_string(),
            corner_radius: 0,
            form_opacity: 100,
            topbar_opacity: 100,
            panel_opacity: 100,
            button_opacity: 100,
            list_opacity: 100,
            tab_opacity: 100,
            input_opacity: 100,
            editor_opacity: 100,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub auto_inject: bool,
    pub tab_closing_prompt: bool,
    pub clear_editor_prompt: bool,
    pub top_most: bool,
    pub unlock_fps: bool,
    pub editor_theme: String,
    pub current_key: String,
    pub console_enabled: bool,
    pub mcp_enabled: bool,
    pub theme: ThemeSettings,
}

impl Default for Settings {
    fn default() -> Self {
        // Mirrors the static defaults in GlobalVariablesClass.cs.
        Self {
            auto_inject: false,
            tab_closing_prompt: true,
            clear_editor_prompt: true,
            top_most: true,
            unlock_fps: false,
            editor_theme: "tomorrow_night_eighties".to_string(),
            current_key: String::new(),
            console_enabled: true,
            mcp_enabled: true,
            theme: ThemeSettings::default(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeProcess {
    pub pid: u32,
    pub start_time_utc: String,
    pub working_set_bytes: u64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackendResult {
    pub pid: u32,
    pub success: bool,
    pub message: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackendExecutionResult {
    pub pid: u32,
    pub success: bool,
    pub message: String,
    pub output: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackendConsoleMessage {
    pub pid: u32,
    pub id: u64,
    pub level: u8,
    pub text: String,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ScriptErrorKind {
    Syntax,
    Runtime,
    Timeout,
    Environment,
    Internal,
}

impl ScriptErrorKind {
    pub fn label(self) -> &'static str {
        match self {
            ScriptErrorKind::Syntax => "Syntax Error",
            ScriptErrorKind::Runtime => "Runtime Error",
            ScriptErrorKind::Timeout => "Execution Timed Out",
            ScriptErrorKind::Environment => "Environment Error",
            ScriptErrorKind::Internal => "Internal Executor Error",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScriptErrorInfo {
    pub pid: u32,
    pub id: u64,
    pub kind: ScriptErrorKind,
    pub source: String,
    pub message: String,
    pub traceback: String,
    pub timestamp_utc: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClientEntry {
    pub pid: u32,
    pub selected: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConsoleEntry {
    pub kind: String,
    pub pid: Option<u32>,
    pub source: String,
    pub text: String,
    pub timestamp_utc: String,
    pub error_report: Option<ScriptErrorInfo>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScriptbloxScript {
    pub id: String,
    pub slug: String,
    pub title: String,
    pub game_name: String,
    pub game_id: Option<i64>,
    pub features: String,
    pub script: String,
    pub image_uri: Option<String>,
    pub is_verified: bool,
    pub is_patched: bool,
    pub is_universal: bool,
    pub requires_key: bool,
    pub views: i32,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScriptbloxPage {
    pub page: i32,
    pub total_pages: i32,
    pub next_page: Option<i32>,
    pub scripts: Vec<ScriptbloxScript>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub available: bool,
    pub current_version: String,
    pub latest_version: String,
    pub release_url: String,
    /// The release ships the Windows asset with a verifiable digest.
    pub installable: bool,
    pub asset_name: String,
    pub asset_size: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TabData {
    #[serde(alias = "name")]
    pub name: String,
    #[serde(alias = "content", default)]
    pub content: String,
    #[serde(alias = "fileName")]
    pub file_name: String,
}
