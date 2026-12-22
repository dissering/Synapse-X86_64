use std::io::{BufRead, Write};

use serde_json::{json, Value};

use crate::services::{backend, clients, settings};
use crate::state::AppState;

const PROTOCOL_VERSION: &str = "2024-11-05";
const SERVER_NAME: &str = "Synapse MCP";
const SERVER_VERSION: &str = "2.1.3b";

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
            tool("get_guidance", "Return Synapse MCP usage guidance and executor API notes.", json!({}), &[])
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

const GUIDANCE: &str = r#"# Synapse MCP guidance

Synapse MCP exposes the Synapse X executor (Elixir x86-64 client) to an MCP client.

## Tools
- execute_script: runs Luau with the executor's globals (game, task, syn.*, getgenv,
  hookfunction, getconnections, request, ...). Prefer yielding-aware code: top-level
  scripts run on a yieldable thread, so task.wait and WaitForChild work.
- get_console_output / get_script_errors: poll after_id to follow new entries.
- get_diagnostic: VM attachment details for a client.
- list_clients: PIDs of running Elixir clients.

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
