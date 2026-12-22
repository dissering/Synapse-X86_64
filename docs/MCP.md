# Synapse MCP

Synapse MCP is a [Model Context Protocol](https://modelcontextprotocol.io) server
built into `Synapse X.exe`. It runs over stdio and gives an MCP client (Claude
Desktop, VS Code, Cursor, or any other MCP host) tools that drive the Synapse X
executor, a live Elixir game client, the workspace and scripts folders, and the
saved settings.

The server is named `Synapse MCP` and reports version `2.1.3b`.

## Requirements

- Windows x64.
- No elevation. `Synapse X.exe` runs as the invoking user (`asInvoker`), so an
  MCP host can launch the server without a UAC prompt.
- For executor tools, a running Elixir game client that already has Synapse X
  attached. Start the game, then attach from the UI or enable Auto Inject.

## Start the server

The MCP server is the same executable as the UI, launched with `--mcp`:

```powershell
& "$env:LOCALAPPDATA\Synapse X\Synapse X.exe" --mcp
```

An MCP host normally launches this command itself and speaks JSON-RPC over the
child process's stdin/stdout. The UI can stay open at the same time; `--mcp`
mode does not create windows and does not terminate other Synapse X processes.

## Enable or disable

The **Options** window has an **Enable Synapse MCP** checkbox. The preference is
saved in `%LOCALAPPDATA%\Synapse X\lib\settings.txt` and applies the next time
`--mcp` starts. When disabled, the server prints a message on stderr and exits
with code `2`.

## Folders and limits

| Folder | Path | Used by |
| --- | --- | --- |
| Workspace | `%LOCALAPPDATA%\Synapse X\workspace` | `execute_file` |
| Scripts | `%LOCALAPPDATA%\Synapse X\scripts` | `list_scripts`, `read_script`, `write_script` |
| Settings | `%LOCALAPPDATA%\Synapse X\lib\settings.txt` | `get_settings`, `set_setting` |

- Script sources are limited to 10 MiB each (`execute_script` code, the file
  `execute_file` reads, and `read_script`/`write_script` content).
- One JSON-RPC request line is limited to 16 Mi characters; longer lines are
  discarded and answered with an "Invalid Request" error instead of growing
  memory.
- `execute_file` accepts `.lua` and `.luau` files. Paths may be relative to the
  workspace or absolute inside it, are capped at 512 characters, and are
  rejected if they leave the workspace or pass through a link/reparse point.
- Script names are plain file names (no folders), at most 120 characters, ending
  in `.lua`, `.luau` or `.txt`, matching what the editor's script list shows.
- `list_scripts` returns at most 1000 entries.

## Client configuration

### Claude Desktop

Edit `%APPDATA%\Claude\claude_desktop_config.json` (start Claude Desktop as
normally; no elevation is needed):

```json
{
  "mcpServers": {
    "synapse": {
      "command": "C:\\Users\\<you>\\AppData\\Local\\Synapse X\\Synapse X.exe",
      "args": ["--mcp"]
    }
  }
}
```

### VS Code

Create `.vscode/mcp.json` in the workspace (VS Code runs the server when the
workspace is opened):

```json
{
  "servers": {
    "synapse": {
      "type": "stdio",
      "command": "C:\\Users\\<you>\\AppData\\Local\\Synapse X\\Synapse X.exe",
      "args": ["--mcp"]
    }
  }
}
```

### Cursor

Edit `%USERPROFILE%\.cursor\mcp.json` (or `.cursor\mcp.json` in a project;
start Cursor normally):

```json
{
  "mcpServers": {
    "synapse": {
      "command": "C:\\Users\\<you>\\AppData\\Local\\Synapse X\\Synapse X.exe",
      "args": ["--mcp"]
    }
  }
}
```

## Tools

| Tool | Arguments | What it does |
| --- | --- | --- |
| `execute_script` | `code`, optional `pid` | Runs Luau in the attached client and returns its output |
| `execute_file` | `path`, optional `pid` | Runs a `.lua`/`.luau` file from the workspace |
| `get_console_output` | optional `pid`, `after_id` | Reads buffered console output (prints, warnings, errors) |
| `get_script_errors` | optional `pid`, `after_id` | Reads structured script errors with tracebacks |
| `get_diagnostic` | optional `pid` | Returns the executor's VM diagnostic report |
| `list_clients` | none | Lists running Elixir clients with PID, start time and working set |
| `get_client_info` | optional `pid` | Describes one client: PID, start time, working set, attachment and backend status |
| `list_scripts` | none | Lists scripts with size and modification time |
| `read_script` | `name` | Reads a script as text |
| `write_script` | `name`, `code` | Creates or overwrites a script |
| `get_settings` | none | Reads saved settings (never the license key) |
| `set_setting` | `name`, `value` | Changes one saved setting |
| `get_guidance` | none | Returns the built-in usage guidance for scripting |

When `pid` is omitted the first running Elixir client is used.

`set_setting` accepts these names: `auto_inject`, `clear_editor_prompt`,
`console_enabled`, `mcp_enabled`, `tab_closing_prompt`, `theme`, `top_most` and
`unlock_fps` (boolean settings, `theme` takes a string). Changes are saved for
the next launch. A running UI keeps its own in-memory copy and may overwrite the
file when it saves, and turning `mcp_enabled` off does not stop a server that is
already running.

## Protocol behaviour

- JSON-RPC 2.0 over stdio, one JSON object per line.
- Notifications (requests without an `id`) never receive a response.
- Error codes: `-32700` parse error, `-32600` invalid request, `-32601` unknown
  method, `-32602` invalid tool arguments, `-32603` internal error.
- Every request is isolated: malformed JSON, an unknown tool or a failing tool
  call is reported and the server keeps serving the next line.
- Tool execution failures (no game client, pipe timeout, locked file) come back
  as tool results with `isError: true`; bad arguments come back as JSON-RPC
  `-32602` errors.
- When the client closes stdin or the pipe breaks, the server exits cleanly
  with code `0`.

## Guidance / skills

`get_guidance` returns the short skill note that ships inside the server
(covering executor tools, file and setting tools, `WaitForChild`, remote events,
GC rooting, and anti-cheat testing habits). A copy lives in
`docs/MCP_SKILLS.md` for reference.

## Security notes

- The MCP server has the same powers as the executor; only connect hosts you
  trust and only run scripts you have read.
- File tools are confined to the workspace and scripts folders, reject path
  traversal and links, and enforce extension and size limits.
- Output is filtered: the Synapse X console records prints, warnings and errors
  from executor scripts, not from game scripts.
- When the Synapse X console is disabled, script errors are forwarded to the
  Roblox console instead.
