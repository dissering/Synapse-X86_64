---
title: "Synapse MCP"
---

# Synapse MCP

Synapse MCP is a [Model Context Protocol](https://modelcontextprotocol.io) server built into `Synapse X.exe`. It runs over stdio and gives an MCP client (Claude Desktop, VS Code, Cursor or any other MCP host) tools that drive the Synapse X executor in a live Elixir game client.

The server is named `Synapse MCP` and reports version `2.1.3b`.

## Requirements

- Windows x64.
- No elevation: `Synapse X.exe` runs as the invoking user, so an MCP host can launch it without a UAC prompt.
- For executor tools, a running Elixir game client that Synapse X has already attached to. Start the game, then click Attach in the UI or enable Auto Inject.

## Start the server

The MCP server is the same executable as the UI, launched with `--mcp`:

```powershell
& "C:\Path\To\Synapse X.exe" --mcp
```

An MCP host normally launches this command itself and speaks JSON-RPC over the child process's stdin/stdout. `--mcp` mode creates no windows, and the UI can stay open at the same time.

## Enable or disable

The **Options** window has an **Enable Synapse MCP** checkbox (on by default). The preference is stored in `%LOCALAPPDATA%\Synapse X\lib\settings.bin` and is read when `--mcp` starts. When it is off, the server prints `Synapse MCP is disabled in Synapse X options.` on stderr and exits with code `2`. Turning it off does not stop a server that is already running.

## Host configuration

Replace the command path with the location where you extracted `Synapse X.exe`.

### Claude Desktop

Edit `%APPDATA%\Claude\claude_desktop_config.json`:

```json
{
  "mcpServers": {
    "synapse": {
      "command": "C:\\Users\\<you>\\Synapse X\\Synapse X.exe",
      "args": ["--mcp"]
    }
  }
}
```

### VS Code

Create `.vscode/mcp.json` in the workspace:

```json
{
  "servers": {
    "synapse": {
      "type": "stdio",
      "command": "C:\\Users\\<you>\\Synapse X\\Synapse X.exe",
      "args": ["--mcp"]
    }
  }
}
```

### Cursor

Edit `%USERPROFILE%\.cursor\mcp.json` (or `.cursor\mcp.json` in a project):

```json
{
  "mcpServers": {
    "synapse": {
      "command": "C:\\Users\\<you>\\Synapse X\\Synapse X.exe",
      "args": ["--mcp"]
    }
  }
}
```

## Tools

| Tool | Arguments | What it does |
| --- | --- | --- |
| `execute_script` | `code`, optional `pid` | Runs Luau in the attached Elixir client and returns its output |
| `get_console_output` | optional `pid`, `after_id` | Reads buffered console output (prints, warnings, errors) |
| `get_script_errors` | optional `pid`, `after_id` | Reads structured script errors (kind, source, message, traceback) |
| `get_diagnostic` | optional `pid` | Returns the executor's VM diagnostic report for the client |
| `list_clients` | none | Lists running Elixir clients with PID, start time and working set |
| `get_guidance` | none | Returns the built-in usage guidance |
| `screenshot_elixir_window` | optional `pid` | Captures the Elixir game window as a PNG image and saves it under `workspace\screenshots` |
| `rejoin_server` | optional `pid` | Rejoins the current experience: teleport to `game.PlaceId`, with a `game:Shutdown()` reconnect fallback |
| `get_game_info` | optional `pid` | Returns place id, game id, job id, player name/display name/user id and executor version |
| `get_player_info` | optional `pid` | Returns only the player name, display name and user id |
| `list_scripts` | none | Lists the scripts folder with each file's size |
| `read_script` | `name` | Reads one script from the scripts folder (10 MiB cap) |
| `write_script` | `name`, `content` | Creates or replaces one script in the scripts folder (10 MiB cap) |
| `execute_file` | `path`, optional `pid` | Runs a `.lua` or `.luau` file from the workspace folder |
| `get_settings` | none | Returns `console_enabled` and `mcp_enabled` |
| `set_setting` | `name`, `value` | Changes `console_enabled` or `mcp_enabled` and saves it |

When `pid` is omitted the first running Elixir client is used.

Notes:

- `execute_script` accepts 1 byte to 10 MiB of Luau. On failure the result text starts with `Execution failed:` and the tool result has `isError: true`.
- `get_console_output` and `get_script_errors` return entries newer than `after_id` (default 0), so pass the last id you saw to follow new output. The executor keeps a bounded history (512 console records of up to 8 KiB each), so very old entries may be gone.
- `get_diagnostic` returns the diagnostic text, or the error text when the request fails.
- `screenshot_elixir_window` returns MCP image content (PNG) plus a text block with the saved path. Files are written to `%LOCALAPPDATA%\Synapse X\workspace\screenshots`.
- `rejoin_server` runs a teleport first and falls back to shutting the client down for a reconnect. A successful rejoin can drop the executor connection before a result arrives; run it alone, never beside other probes.
- `get_game_info` and `get_player_info` run one short query each and return `key=value | ...` text.
- `list_scripts`, `read_script` and `write_script` operate on the scripts folder. Names are single file names ending in `.lua`, `.luau` or `.txt`; paths are confined to the folder and files are capped at 10 MiB.
- `execute_file` resolves paths inside the workspace folder only, accepts `.lua` and `.luau`, and applies the same 10 MiB cap.
- `get_settings` and `set_setting` expose only `console_enabled` and `mcp_enabled`; the license key is never read or written by MCP.
- The executor tools need an attached client; attach from the UI or with Auto Inject first.

## Protocol behaviour

- JSON-RPC 2.0 over stdio, one JSON object per line.
- Supported methods: `initialize` (protocol `2024-11-05`), `ping`, and the `tools` methods `list` and `call`.
- Notifications (requests without an `id`) never receive a response.
- Error codes: `-32601` unknown method, `-32602` unknown tool or invalid tool arguments, `-32603` internal error such as no running client.
- A malformed JSON line is reported on stderr and skipped; the server keeps serving the next line.
- When stdin closes or the pipe breaks, the server exits with code `0`.

## Guidance

`get_guidance` returns the short skill note that ships inside the server, covering the executor tools and scripting habits. A copy is in [the guidance page](guidance/index.md).

## Security notes

- The MCP server has the same powers as the executor, and `execute_script` can do anything an executor script can, including file access from Luau. Only connect hosts you trust and only run scripts you have read.
- The server's own file tools are confined to the scripts folder and the workspace folder, with extension allowlists, canonical path containment and 10 MiB caps. They never touch the settings file's license key.
- `write_script` can replace existing scripts and `set_setting` changes persisted options; treat both as destructive and review what you send.

## Driving the server from a host

Drive `--mcp` from a host with JSON-RPC lines.

```powershell
# initialize, run a script, then read its console output
@(
  '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"example","version":"1"}}}'
  '{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"execute_script","arguments":{"code":"print(2 + 2)"}}}'
  '{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"get_console_output","arguments":{}}}'
) | & "C:\Path\To\Synapse X.exe" --mcp
```

`execute_script` returns the script's output directly; `get_console_output` and
`get_script_errors` take an `after_id` to follow new entries.
