use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};

use base64::Engine;
use serde_json::{json, Value};

use crate::models::Settings;
use crate::services::{backend, capture, clients, paths, scripts, settings};
use crate::state::AppState;

const PROTOCOL_VERSION: &str = "2024-11-05";
const SERVER_NAME: &str = "Synapse MCP";
const SERVER_VERSION: &str = "2.1.3b";

/// Mirrors the executor's own source cap; the file tools use the same number.
const MAX_FILE_BYTES: u64 = scripts::MAX_SCRIPT_BYTES as u64;

fn within_file_cap(len: u64) -> bool {
    len <= MAX_FILE_BYTES
}
const SCRIPT_EXTENSIONS: [&str; 3] = ["lua", "luau", "txt"];
const EXECUTABLE_EXTENSIONS: [&str; 2] = ["lua", "luau"];
const SETTING_NAMES: [&str; 2] = ["console_enabled", "mcp_enabled"];

struct McpError {
    code: i64,
    message: String,
}

impl McpError {
    fn new(code: i64, message: impl Into<String>) -> Self {
        Self { code, message: message.into() }
    }
}

fn text_result(text: impl Into<String>, is_error: bool) -> Value {
    json!({
        "content": [{ "type": "text", "text": text.into() }],
        "isError": is_error
    })
}

fn content_result(content: Vec<Value>, is_error: bool) -> Value {
    json!({ "content": content, "isError": is_error })
}

fn property(kind: &str, description: &str) -> Value {
    json!({ "type": kind, "description": description })
}

fn tool(name: &str, description: &str, properties: Value, required: &[&str]) -> Value {
    let mut schema = json!({ "type": "object", "properties": properties });
    if !required.is_empty() {
        schema["required"] = json!(required);
    }
    json!({ "name": name, "description": description, "inputSchema": schema })
}

fn pid_property() -> Value {
    property("number", "Optional Elixir client PID; defaults to the first running client.")
}

fn list_tools() -> Value {
    json!({
        "tools": [
            tool("execute_script", "Run Luau in the attached Elixir client and return the execution output.", json!({
                "code": property("string", "Luau source to execute."),
                "pid": pid_property()
            }), &["code"]),
            tool("get_console_output", "Read buffered Synapse X console output (script prints, warnings and errors).", json!({
                "pid": pid_property(),
                "after_id": property("number", "Only return entries newer than this id.")
            }), &[]),
            tool("get_script_errors", "Read structured script errors (kind, source, message, traceback).", json!({
                "pid": pid_property(),
                "after_id": property("number", "Only return errors newer than this id.")
            }), &[]),
            tool("get_diagnostic", "Return the executor's VM diagnostic report for an attached client.", json!({
                "pid": pid_property()
            }), &[]),
            tool("list_clients", "List the Elixir game clients visible to Synapse X.", json!({}), &[]),
            tool("get_guidance", "Return Synapse MCP usage guidance and executor API notes.", json!({}), &[]),
            tool("screenshot_elixir_window", "Capture the Elixir game window as a PNG image and save it under the workspace screenshots folder.", json!({
                "pid": pid_property()
            }), &[]),
            tool("rejoin_server", "Rejoin the current experience with a teleport and a shutdown fallback. Do not run while other probes are executing.", json!({
                "pid": pid_property()
            }), &[]),
            tool("get_game_info", "Return place id, game id, job id, local player identity and executor version.", json!({
                "pid": pid_property()
            }), &[]),
            tool("get_player_info", "Return the local player's name, display name and user id.", json!({
                "pid": pid_property()
            }), &[]),
            tool("list_scripts", "List the scripts in the Synapse X scripts folder.", json!({}), &[]),
            tool("read_script", "Read one script from the Synapse X scripts folder (256 MiB cap).", json!({
                "name": property("string", "File name in the scripts folder, ending in .lua, .luau or .txt.")
            }), &["name"]),
            tool("write_script", "Create or replace one script in the Synapse X scripts folder (256 MiB cap).", json!({
                "name": property("string", "File name in the scripts folder, ending in .lua, .luau or .txt."),
                "content": property("string", "Script source to write.")
            }), &["name", "content"]),
            tool("execute_file", "Run a .lua or .luau file from the Synapse X workspace folder.", json!({
                "path": property("string", "Path relative to the workspace folder."),
                "pid": pid_property()
            }), &["path"]),
            tool("get_settings", "Return the MCP-visible settings: console_enabled and mcp_enabled.", json!({}), &[]),
            tool("set_setting", "Change console_enabled or mcp_enabled and save it. The license key is not accessible.", json!({
                "name": property("string", "Setting name: console_enabled or mcp_enabled."),
                "value": property("boolean", "New value.")
            }), &["name", "value"])
        ]
    })
}

fn number_argument(arguments: &Value, name: &str) -> Option<f64> {
    arguments.get(name).and_then(Value::as_f64)
}

fn resolve_pid(arguments: &Value) -> Result<u32, McpError> {
    if let Some(pid) = number_argument(arguments, "pid") {
        return Ok(pid as u32);
    }
    clients::discover_runtimes()
        .first()
        .map(|runtime| runtime.pid)
        .ok_or_else(|| McpError::new(-32603, "No Elixir game client is running."))
}

fn resolve_after_id(arguments: &Value) -> u64 {
    number_argument(arguments, "after_id")
        .filter(|value| *value >= 0.0)
        .map(|value| value as u64)
        .unwrap_or(0)
}

fn level_name(level: u8) -> &'static str {
    match level {
        1 => "warn",
        2 => "error",
        _ => "info",
    }
}

/// The executor reports the chunk's first return value with Rust debug
/// quoting. Our own query snippets return plain strings, so the surrounding
/// quotes are noise in the tool output.
fn clean_returned(output: &str) -> String {
    let trimmed = output.trim();
    if trimmed.len() >= 2 && trimmed.starts_with('"') && trimmed.ends_with('"') {
        trimmed[1..trimmed.len() - 1].to_string()
    } else {
        trimmed.to_string()
    }
}

const GAME_INFO_SOURCE: &str = r#"local player = game:GetService("Players").LocalPlayer
local executorName, executorVersion = "unknown", "unknown"
if type(identifyexecutor) == "function" then
    executorName, executorVersion = identifyexecutor()
end
return table.concat({
    "place_id=" .. tostring(game.PlaceId),
    "game_id=" .. tostring(game.GameId),
    "job_id=" .. tostring(game.JobId),
    "player_name=" .. (player and player.Name or ""),
    "display_name=" .. (player and player.DisplayName or ""),
    "user_id=" .. (player and tostring(player.UserId) or ""),
    "executor=" .. tostring(executorName) .. " " .. tostring(executorVersion),
}, " | ")"#;

const PLAYER_INFO_SOURCE: &str = r#"local player = game:GetService("Players").LocalPlayer
if not player then
    return "player_name= | display_name= | user_id="
end
return table.concat({
    "player_name=" .. player.Name,
    "display_name=" .. player.DisplayName,
    "user_id=" .. tostring(player.UserId),
}, " | ")"#;

const REJOIN_SOURCE: &str = r#"local TeleportService = game:GetService("TeleportService")
local player = game:GetService("Players").LocalPlayer
if not player then
    return "Rejoin failed: no local player is available."
end
local placeId = game.PlaceId
local ok, reason = pcall(function()
    TeleportService:Teleport(placeId, player)
end)
if ok then
    return string.format("Rejoin requested: teleporting to place %d.", placeId)
end
local shutdownOk, shutdownReason = pcall(function()
    game:Shutdown()
end)
if shutdownOk then
    return string.format("Rejoin requested: teleport blocked (%s); the client is shutting down to reconnect.", tostring(reason))
end
return string.format("Rejoin failed: %s; shutdown fallback failed: %s", tostring(reason), tostring(shutdownReason))"#;

const GUIDANCE: &str = r#"# Synapse MCP guidance

Synapse MCP exposes the Synapse X executor (Elixir x86-64 client) to an MCP client.

## Tools
- execute_script: runs Luau with the executor's globals (game, task, syn.*, getgenv,
  hookfunction, getconnections, request, ...). Prefer yielding-aware code: top-level
  scripts run on a yieldable thread, so task.wait and WaitForChild work.
- get_console_output / get_script_errors: poll after_id to follow new entries.
- get_diagnostic: VM attachment details for a client.
- list_clients: PIDs of running Elixir clients.
- screenshot_elixir_window: captures the Elixir game window as a PNG and saves it
  under workspace\screenshots.
- rejoin_server: teleports to the current place and falls back to shutting the
  client down. Run it alone, never beside other probes.
- get_game_info / get_player_info: place, game, job and local player identity.
- list_scripts / read_script / write_script: the scripts folder, limited to
  .lua, .luau and .txt files of at most 256 MiB.
- execute_file: runs a .lua or .luau file from the workspace folder.
- get_settings / set_setting: console_enabled and mcp_enabled only; the license
  key is never exposed.

## Practical notes
- Use WaitForChild with a timeout instead of busy loops when a service or child may
  not exist yet.
- RemoteEvents: :FireServer(...) for events, :InvokeServer(...) for functions;
  BindableEvent uses :Fire(...).
- For long-running UI or loops, keep references in getgenv() so GC does not collect
  them, and clean up connections when done.
- Anti-cheat work: stay inside the executor sandbox (hookfunction, getrawmetatable,
  debug.*), avoid writing files the game can read, and test one change at a time.
- Errors raised inside task.spawn/defer/delay callbacks are reported to the Synapse X
  console; when the console is disabled they go to the Roblox console instead.
"#;

fn extension_allowed(path: &Path, allowed: &[&str]) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .map(|extension| {
            allowed
                .iter()
                .any(|allowed| extension.eq_ignore_ascii_case(allowed))
        })
        .unwrap_or(false)
}

fn extension_list(allowed: &[&str]) -> String {
    allowed
        .iter()
        .map(|extension| format!(".{extension}"))
        .collect::<Vec<_>>()
        .join(", ")
}

fn canonical_root(root: &Path) -> Result<PathBuf, String> {
    std::fs::create_dir_all(root)
        .map_err(|error| format!("Could not create {}: {error}", root.display()))?;
    std::fs::canonicalize(root)
        .map_err(|error| format!("Could not resolve {}: {error}", root.display()))
}

/// Resolves an existing file under `root`, refusing links, non-files, wrong
/// extensions, oversized files and anything whose canonical path escapes the
/// folder. Containment is checked after canonicalisation so `..` and reparse
/// points cannot walk out.
fn resolve_existing(root: &Path, relative: &str, allowed: &[&str]) -> Result<PathBuf, String> {
    let relative = relative.trim();
    if relative.is_empty() {
        return Err("A file name is required.".to_string());
    }
    let candidate = Path::new(relative);
    if candidate.is_absolute() {
        return Err("Use a path relative to the managed folder.".to_string());
    }
    if !extension_allowed(candidate, allowed) {
        return Err(format!("Use a file ending in {}.", extension_list(allowed)));
    }
    let root = canonical_root(root)?;
    let joined = root.join(candidate);
    let metadata = std::fs::symlink_metadata(&joined)
        .map_err(|_| format!("File not found: {relative}"))?;
    if metadata.file_type().is_symlink() || !metadata.is_file() {
        return Err(format!("Not a regular file: {relative}"));
    }
    if !within_file_cap(metadata.len()) {
        return Err(format!(
            "{relative} is {} bytes, over the {MAX_FILE_BYTES} byte limit.",
            metadata.len()
        ));
    }
    let canonical = std::fs::canonicalize(&joined)
        .map_err(|error| format!("Could not resolve {relative}: {error}"))?;
    if !canonical.starts_with(&root) {
        return Err("The path leaves the managed folder.".to_string());
    }
    Ok(canonical)
}

fn read_capped_with(path: &Path, cap: u64) -> Result<String, String> {
    use std::io::Read;

    let file = std::fs::File::open(path)
        .map_err(|error| format!("Could not open {}: {error}", path.display()))?;
    let mut bytes = Vec::new();
    file.take(cap + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("Could not read {}: {error}", path.display()))?;
    if bytes.len() as u64 > cap {
        return Err(format!("The file is over the {cap} byte limit."));
    }
    String::from_utf8(bytes).map_err(|_| "The file is not valid UTF-8 text.".to_string())
}

fn read_capped(path: &Path) -> Result<String, String> {
    read_capped_with(path, MAX_FILE_BYTES)
}

/// Writes `content` under `root` after the same containment checks as reads.
/// The parent is canonicalised first, so a link in the path cannot redirect
/// the write outside the folder.
fn write_checked(root: &Path, relative: &str, content: &[u8], allowed: &[&str]) -> Result<PathBuf, String> {
    if !within_file_cap(content.len() as u64) {
        return Err(format!(
            "The content is {} bytes, over the {MAX_FILE_BYTES} byte limit.",
            content.len()
        ));
    }
    let relative = relative.trim();
    if relative.is_empty() {
        return Err("A file name is required.".to_string());
    }
    let candidate = Path::new(relative);
    if candidate.is_absolute() {
        return Err("Use a path relative to the managed folder.".to_string());
    }
    if !extension_allowed(candidate, allowed) {
        return Err(format!("Use a file ending in {}.", extension_list(allowed)));
    }
    let root = canonical_root(root)?;
    let joined = root.join(candidate);
    let parent = joined
        .parent()
        .ok_or_else(|| "The file path has no parent folder.".to_string())?;
    std::fs::create_dir_all(parent)
        .map_err(|error| format!("Could not create {}: {error}", parent.display()))?;
    let parent = std::fs::canonicalize(parent)
        .map_err(|error| format!("Could not resolve the file folder: {error}"))?;
    if !parent.starts_with(&root) {
        return Err("The path leaves the managed folder.".to_string());
    }
    let name = joined
        .file_name()
        .ok_or_else(|| "The file path has no file name.".to_string())?;
    let target = parent.join(name);
    if let Ok(metadata) = std::fs::symlink_metadata(&target) {
        if metadata.file_type().is_symlink() {
            return Err("Refusing to replace a link.".to_string());
        }
        if !metadata.is_file() {
            return Err("The target is not a regular file.".to_string());
        }
    }
    std::fs::write(&target, content)
        .map_err(|error| format!("Could not write {}: {error}", target.display()))?;
    Ok(target)
}

fn list_script_entries() -> Result<Vec<(String, u64)>, String> {
    let root = paths::scripts();
    let canonical = canonical_root(&root)?;
    let entries = std::fs::read_dir(&root)
        .map_err(|error| format!("Could not list {}: {error}", root.display()))?;
    let mut found = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !scripts::is_supported_name(&name) {
            continue;
        }
        let Ok(file_type) = entry.file_type() else { continue };
        if !file_type.is_file() || file_type.is_symlink() {
            continue;
        }
        let path = entry.path();
        if std::fs::canonicalize(&path).map(|path| path.starts_with(&canonical)).unwrap_or(false) {
            found.push((name, entry.metadata().map(|metadata| metadata.len()).unwrap_or(0)));
        }
    }
    found.sort_by_key(|a| a.0.to_lowercase());
    Ok(found)
}

fn settings_view(settings: &Settings) -> Value {
    json!({
        "console_enabled": settings.console_enabled,
        "mcp_enabled": settings.mcp_enabled
    })
}

fn apply_setting(settings: &mut Settings, name: &str, value: bool) -> Result<(), String> {
    match name {
        "console_enabled" => settings.console_enabled = value,
        "mcp_enabled" => settings.mcp_enabled = value,
        other => {
            return Err(format!(
                "Unknown setting: {other}. Allowed: {}",
                SETTING_NAMES.join(", ")
            ))
        }
    }
    Ok(())
}

fn execution_text(result: &crate::models::BackendExecutionResult) -> (String, bool) {
    if result.success {
        (clean_returned(&result.output), false)
    } else if result.output.trim().is_empty() {
        (format!("Execution failed: {}", result.message), true)
    } else {
        (format!("Execution failed: {}", result.output), true)
    }
}

fn run_query(
    state: &AppState,
    runtime: &tokio::runtime::Runtime,
    pid: u32,
    source: &str,
) -> (String, bool) {
    let result = runtime.block_on(backend::execute(state, pid, source));
    execution_text(&result)
}

fn call_tool(state: &AppState, runtime: &tokio::runtime::Runtime, parameters: &Value) -> Result<Value, McpError> {
    let name = parameters.get("name").and_then(Value::as_str).unwrap_or("");
    let arguments = parameters.get("arguments").cloned().unwrap_or_else(|| json!({}));
    match name {
        "execute_script" => {
            let code = arguments
                .get("code")
                .and_then(Value::as_str)
                .ok_or_else(|| McpError::new(-32602, "execute_script requires code"))?;
            let pid = resolve_pid(&arguments)?;
            let result = runtime.block_on(backend::execute(state, pid, code));
            let text = if result.success {
                if result.output.trim().is_empty() { "Executed.".to_string() } else { result.output }
            } else if result.output.trim().is_empty() {
                format!("Execution failed: {}", result.message)
            } else {
                format!("Execution failed: {}", result.output)
            };
            Ok(text_result(text, !result.success))
        }
        "get_console_output" => {
            let pid = resolve_pid(&arguments)?;
            let after = resolve_after_id(&arguments);
            let messages = runtime.block_on(backend::poll_console(state, pid, after));
            if messages.is_empty() {
                return Ok(text_result("(no console output)", false));
            }
            let text = messages
                .iter()
                .map(|message| format!("[{}] {} {}", message.id, level_name(message.level), message.text))
                .collect::<Vec<_>>()
                .join("\n");
            Ok(text_result(text, false))
        }
        "get_script_errors" => {
            let pid = resolve_pid(&arguments)?;
            let after = resolve_after_id(&arguments);
            let errors = runtime.block_on(backend::poll_errors(state, pid, after));
            if errors.is_empty() {
                return Ok(text_result("(no script errors)", false));
            }
            let text = errors
                .iter()
                .map(|error| {
                    let mut line = format!(
                        "[{}] {} ({})\n{}",
                        error.id,
                        error.kind.label(),
                        error.source,
                        error.message
                    );
                    if !error.traceback.trim().is_empty() {
                        line.push('\n');
                        line.push_str(&error.traceback);
                    }
                    line
                })
                .collect::<Vec<_>>()
                .join("\n\n");
            Ok(text_result(text, false))
        }
        "get_diagnostic" => {
            let pid = resolve_pid(&arguments)?;
            let diagnostic = runtime
                .block_on(backend::diagnostic(state, pid))
                .unwrap_or_else(|error| error);
            Ok(text_result(diagnostic, false))
        }
        "list_clients" => {
            let runtimes = clients::discover_runtimes();
            if runtimes.is_empty() {
                return Ok(text_result("(no Elixir clients)", false));
            }
            let text = runtimes
                .iter()
                .map(|runtime| {
                    format!(
                        "pid {} started {} working set {} bytes",
                        runtime.pid, runtime.start_time_utc, runtime.working_set_bytes
                    )
                })
                .collect::<Vec<_>>()
                .join("\n");
            Ok(text_result(text, false))
        }
        "get_guidance" => Ok(text_result(GUIDANCE, false)),
        "screenshot_elixir_window" => {
            let pid = resolve_pid(&arguments)?;
            let window = clients::game_window_for_pid(pid).ok_or_else(|| {
                McpError::new(-32603, format!("No Elixir game window was found for pid {pid}."))
            })?;
            let data_url = capture::capture_window(window).ok_or_else(|| {
                McpError::new(
                    -32603,
                    "The Elixir game window could not be captured; it may be minimized or hidden.",
                )
            })?;
            let encoded = data_url
                .strip_prefix("data:image/png;base64,")
                .ok_or_else(|| McpError::new(-32603, "The capture did not return a PNG image."))?;
            let bytes = base64::engine::general_purpose::STANDARD
                .decode(encoded)
                .map_err(|error| McpError::new(-32603, format!("The captured PNG could not be decoded: {error}")))?;
            let folder = paths::workspace().join("screenshots");
            std::fs::create_dir_all(&folder).map_err(|error| {
                McpError::new(-32603, format!("Could not create {}: {error}", folder.display()))
            })?;
            let stamp = chrono::Utc::now().format("%Y%m%d-%H%M%S-%3f");
            let path = folder.join(format!("elixir-{pid}-{stamp}.png"));
            std::fs::write(&path, &bytes).map_err(|error| {
                McpError::new(-32603, format!("Could not save {}: {error}", path.display()))
            })?;
            Ok(content_result(
                vec![
                    json!({ "type": "image", "data": encoded, "mimeType": "image/png" }),
                    json!({ "type": "text", "text": format!("Saved to {}", path.display()) }),
                ],
                false,
            ))
        }
        "rejoin_server" => {
            let pid = resolve_pid(&arguments)?;
            let (text, failed) = run_query(state, runtime, pid, REJOIN_SOURCE);
            Ok(text_result(text, failed))
        }
        "get_game_info" => {
            let pid = resolve_pid(&arguments)?;
            let (text, failed) = run_query(state, runtime, pid, GAME_INFO_SOURCE);
            Ok(text_result(text, failed))
        }
        "get_player_info" => {
            let pid = resolve_pid(&arguments)?;
            let (text, failed) = run_query(state, runtime, pid, PLAYER_INFO_SOURCE);
            Ok(text_result(text, failed))
        }
        "list_scripts" => {
            let entries = list_script_entries().map_err(|error| McpError::new(-32603, error))?;
            if entries.is_empty() {
                return Ok(text_result("(no scripts)", false));
            }
            let text = entries
                .iter()
                .map(|(name, size)| format!("{name} ({size} bytes)"))
                .collect::<Vec<_>>()
                .join("\n");
            Ok(text_result(text, false))
        }
        "read_script" => {
            let name = arguments
                .get("name")
                .and_then(Value::as_str)
                .ok_or_else(|| McpError::new(-32602, "read_script requires name"))?;
            if !scripts::is_supported_name(name) {
                return Err(McpError::new(
                    -32602,
                    "Use a file name ending in .lua, .luau or .txt.",
                ));
            }
            let path = resolve_existing(&paths::scripts(), name, &SCRIPT_EXTENSIONS)
                .map_err(|error| McpError::new(-32603, error))?;
            let text = read_capped(&path).map_err(|error| McpError::new(-32603, error))?;
            Ok(text_result(text, false))
        }
        "write_script" => {
            let name = arguments
                .get("name")
                .and_then(Value::as_str)
                .ok_or_else(|| McpError::new(-32602, "write_script requires name"))?;
            let content = arguments
                .get("content")
                .and_then(Value::as_str)
                .ok_or_else(|| McpError::new(-32602, "write_script requires content"))?;
            if !scripts::is_supported_name(name) {
                return Err(McpError::new(
                    -32602,
                    "Use a file name ending in .lua, .luau or .txt.",
                ));
            }
            let path = write_checked(&paths::scripts(), name, content.as_bytes(), &SCRIPT_EXTENSIONS)
                .map_err(|error| McpError::new(-32603, error))?;
            Ok(text_result(format!("Wrote {} bytes to {}", content.len(), path.display()), false))
        }
        "execute_file" => {
            let relative = arguments
                .get("path")
                .and_then(Value::as_str)
                .ok_or_else(|| McpError::new(-32602, "execute_file requires path"))?;
            let path = resolve_existing(&paths::workspace(), relative, &EXECUTABLE_EXTENSIONS)
                .map_err(|error| McpError::new(-32603, error))?;
            let source = read_capped(&path).map_err(|error| McpError::new(-32603, error))?;
            let pid = resolve_pid(&arguments)?;
            let result = runtime.block_on(backend::execute(state, pid, &source));
            let text = if result.success {
                if result.output.trim().is_empty() { "Executed.".to_string() } else { result.output }
            } else if result.output.trim().is_empty() {
                format!("Execution failed: {}", result.message)
            } else {
                format!("Execution failed: {}", result.output)
            };
            Ok(text_result(text, !result.success))
        }
        "get_settings" => {
            let current = settings::load();
            Ok(text_result(
                serde_json::to_string_pretty(&settings_view(&current)).unwrap_or_default(),
                false,
            ))
        }
        "set_setting" => {
            let setting = arguments
                .get("name")
                .and_then(Value::as_str)
                .ok_or_else(|| McpError::new(-32602, "set_setting requires name"))?;
            let value = arguments
                .get("value")
                .and_then(Value::as_bool)
                .ok_or_else(|| McpError::new(-32602, "set_setting requires a boolean value"))?;
            let mut current = settings::load();
            apply_setting(&mut current, setting, value).map_err(|error| McpError::new(-32602, error))?;
            settings::save(&current)
                .map_err(|error| McpError::new(-32603, format!("Could not save settings: {error}")))?;
            *state.settings.lock().unwrap_or_else(|e| e.into_inner()) = current.clone();
            Ok(text_result(
                serde_json::to_string_pretty(&settings_view(&current)).unwrap_or_default(),
                false,
            ))
        }
        _ => Err(McpError::new(-32602, format!("Unknown tool: {name}"))),
    }
}

fn handle(state: &AppState, runtime: &tokio::runtime::Runtime, request: &Value) -> Option<Value> {
    let id = request.get("id")?.clone();
    let method = request.get("method").and_then(Value::as_str).unwrap_or("");
    let result: Result<Value, McpError> = match method {
        "initialize" => Ok(json!({
            "protocolVersion": PROTOCOL_VERSION,
            "capabilities": { "tools": {} },
            "serverInfo": { "name": SERVER_NAME, "version": SERVER_VERSION }
        })),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(list_tools()),
        "tools/call" => call_tool(state, runtime, &request.get("params").cloned().unwrap_or(Value::Null)),
        other => Err(McpError::new(-32601, format!("Method not found: {other}"))),
    };
    Some(match result {
        Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
        Err(error) => json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": { "code": error.code, "message": error.message }
        }),
    })
}

pub fn run() -> i32 {
    let loaded = settings::load();
    if !loaded.mcp_enabled {
        eprintln!("Synapse MCP is disabled in Synapse X options.");
        return 2;
    }
    let state = AppState::default();
    *state.settings.lock().unwrap_or_else(|e| e.into_inner()) = loaded;
    let runtime = match tokio::runtime::Builder::new_multi_thread().enable_all().build() {
        Ok(runtime) => runtime,
        Err(error) => {
            eprintln!("Synapse MCP could not start its runtime: {error}");
            return 1;
        }
    };
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        match serde_json::from_str::<Value>(&line) {
            Ok(request) => {
                if let Some(response) = handle(&state, &runtime, &request) {
                    let _ = writeln!(stdout, "{response}");
                    let _ = stdout.flush();
                }
            }
            Err(error) => eprintln!("Synapse MCP: invalid JSON: {error}"),
        }
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT_DIR: AtomicU64 = AtomicU64::new(0);

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(label: &str) -> Self {
            let path = std::env::temp_dir().join(format!(
                "synapse-mcp-{label}-{}-{}",
                std::process::id(),
                NEXT_DIR.fetch_add(1, Ordering::Relaxed)
            ));
            std::fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn read_resolution_stays_inside_the_root() {
        let dir = TempDir::new("read-inside");
        let nested = dir.0.join("nested");
        std::fs::create_dir_all(&nested).unwrap();
        std::fs::write(nested.join("probe.lua"), "return 1").unwrap();

        let resolved = resolve_existing(&dir.0, "nested/probe.lua", &EXECUTABLE_EXTENSIONS).unwrap();
        assert!(resolved.starts_with(std::fs::canonicalize(&dir.0).unwrap()));

        let outside = TempDir::new("read-outside");
        std::fs::write(outside.0.join("secret.lua"), "return 2").unwrap();
        let escaped = format!("../{}", outside.0.file_name().unwrap().to_string_lossy());
        assert!(resolve_existing(&dir.0, &format!("{escaped}/secret.lua"), &EXECUTABLE_EXTENSIONS).is_err());
        assert!(resolve_existing(&dir.0, outside.0.join("secret.lua").to_str().unwrap(), &EXECUTABLE_EXTENSIONS).is_err());
    }

    #[test]
    fn read_resolution_enforces_the_extension_allowlist() {
        let dir = TempDir::new("read-extension");
        std::fs::write(dir.0.join("notes.txt"), "hello").unwrap();
        std::fs::write(dir.0.join("runnable.luau"), "return 1").unwrap();

        assert!(resolve_existing(&dir.0, "notes.txt", &EXECUTABLE_EXTENSIONS).is_err());
        assert!(resolve_existing(&dir.0, "runnable.luau", &EXECUTABLE_EXTENSIONS).is_ok());
        assert!(resolve_existing(&dir.0, "notes.txt", &SCRIPT_EXTENSIONS).is_ok());
    }

    #[test]
    fn file_cap_boundary_is_exact() {
        assert_eq!(MAX_FILE_BYTES, 256 * 1024 * 1024);
        assert!(within_file_cap(0));
        assert!(within_file_cap(MAX_FILE_BYTES));
        assert!(!within_file_cap(MAX_FILE_BYTES + 1));
        assert!(!within_file_cap(u64::MAX));
    }

    #[test]
    fn write_checked_writes_inside_and_refuses_bad_paths() {
        let dir = TempDir::new("write");
        let path = write_checked(&dir.0, "sub/out.lua", b"print('hi')", &SCRIPT_EXTENSIONS).unwrap();
        assert_eq!(std::fs::read_to_string(path).unwrap(), "print('hi')");

        assert!(write_checked(&dir.0, "sub/bad.exe", b"x", &SCRIPT_EXTENSIONS).is_err());
        assert!(write_checked(&dir.0, "../escape.lua", b"x", &SCRIPT_EXTENSIONS).is_err());
    }

    #[test]
    fn read_capped_accepts_the_limit_and_refuses_one_more() {
        let dir = TempDir::new("cap");
        let path = dir.0.join("probe.lua");
        std::fs::write(&path, b"12345").unwrap();
        assert_eq!(read_capped_with(&path, 5).unwrap(), "12345");
        assert_eq!(
            read_capped_with(&path, 4).unwrap_err(),
            "The file is over the 4 byte limit."
        );
        assert_eq!(read_capped(&path).unwrap(), "12345");
    }

    #[test]
    fn settings_view_never_exposes_the_license_key() {
        let current = Settings {
            current_key: "SECRET-KEY".to_string(),
            console_enabled: false,
            mcp_enabled: true,
            ..Settings::default()
        };
        let view = settings_view(&current).to_string();
        assert!(!view.contains("SECRET-KEY"));
        assert!(!view.contains("current_key"));
        assert!(view.contains("console_enabled"));
        assert!(view.contains("mcp_enabled"));
    }

    #[test]
    fn only_console_and_mcp_settings_can_change() {
        let mut current = Settings {
            current_key: "KEEP".to_string(),
            ..Settings::default()
        };
        apply_setting(&mut current, "console_enabled", false).unwrap();
        apply_setting(&mut current, "mcp_enabled", false).unwrap();
        assert!(!current.console_enabled);
        assert!(!current.mcp_enabled);
        assert_eq!(current.current_key, "KEEP");

        assert!(apply_setting(&mut current, "current_key", true).is_err());
        assert!(apply_setting(&mut current, "auto_inject", true).is_err());
        assert_eq!(current.current_key, "KEEP");
    }

    #[test]
    fn tools_list_round_trips_through_the_protocol_handler() {
        let state = AppState::default();
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let request = json!({ "jsonrpc": "2.0", "id": 7, "method": "tools/list" });
        let response = handle(&state, &runtime, &request).unwrap();
        assert_eq!(response["id"], 7);
        assert_eq!(response["result"]["tools"].as_array().unwrap().len(), 16);

        // Notifications carry no id and must not receive a response.
        let notification = json!({ "jsonrpc": "2.0", "method": "tools/list" });
        assert!(handle(&state, &runtime, &notification).is_none());
    }

    #[test]
    fn every_listed_tool_has_a_schema_and_required_arguments() {
        let tools = list_tools();
        let tools = tools["tools"].as_array().unwrap();
        assert_eq!(tools.len(), 16);
        for entry in tools {
            assert!(entry["name"].is_string());
            assert_eq!(entry["inputSchema"]["type"], "object");
            assert!(entry["inputSchema"]["properties"].is_object());
        }
    }
}
