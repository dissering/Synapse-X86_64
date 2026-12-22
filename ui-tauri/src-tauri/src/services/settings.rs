use crate::models::Settings;
use crate::services::paths;

/// bool.TryParse: trims whitespace, accepts True/False in any casing, and
/// yields false when the text is not a boolean.
fn try_parse_bool(value: Option<&str>) -> bool {
    value
        .map(str::trim)
        .map(|text| text.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
}

/// The console/MCP lines default to true when missing or unparsable.
fn parse_bool_or(value: Option<&str>, fallback: bool) -> bool {
    match value.map(str::trim) {
        Some(text) if text.eq_ignore_ascii_case("true") => true,
        Some(text) if text.eq_ignore_ascii_case("false") => false,
        _ => fallback,
    }
}

pub fn load() -> Settings {
    let path = paths::settings();
    let mut settings = Settings::default();
    let Ok(text) = std::fs::read_to_string(&path) else {
        return settings;
    };
    let mut lines = text.lines();
    // The exact read order of GlobalVariablesClass.LoadSettingsAsync.
    let auto_inject = try_parse_bool(lines.next());
    let tab_closing_prompt = try_parse_bool(lines.next());
    let clear_editor_prompt = try_parse_bool(lines.next());
    let top_most = try_parse_bool(lines.next());
    let unlock_fps = try_parse_bool(lines.next());
    let editor_theme = lines.next().unwrap_or("").to_string();
    let current_key = lines.next().unwrap_or("").to_string();
    let console_enabled = parse_bool_or(lines.next(), true);
    let mcp_enabled = parse_bool_or(lines.next(), true);

    settings.auto_inject = auto_inject;
    settings.tab_closing_prompt = tab_closing_prompt;
    settings.clear_editor_prompt = clear_editor_prompt;
    settings.top_most = top_most;
    settings.unlock_fps = unlock_fps;
    settings.editor_theme = editor_theme;
    settings.current_key = current_key;
    settings.console_enabled = console_enabled;
    settings.mcp_enabled = mcp_enabled;
    settings
}

pub fn save(settings: &Settings) -> std::io::Result<()> {
    paths::ensure_dirs();
    // bool.ToString() in C# is "True"/"False"; bool.TryParse accepts either case.
    let text = |value: bool| if value { "True".to_string() } else { "False".to_string() };
    let lines = [
        text(settings.auto_inject),
        text(settings.tab_closing_prompt),
        text(settings.clear_editor_prompt),
        text(settings.top_most),
        text(settings.unlock_fps),
        settings.editor_theme.clone(),
        settings.current_key.clone(),
        text(settings.console_enabled),
        text(settings.mcp_enabled),
    ];
    // StreamWriter.WriteLine uses CRLF on Windows.
    let mut text = lines.join("\r\n");
    text.push_str("\r\n");
    std::fs::write(paths::settings(), text)
}
