# Synapse MCP

Synapse MCP is a [Model Context Protocol](https://modelcontextprotocol.io) server
built into `Synapse X.exe`. It runs over stdio and gives an MCP client (Claude
Desktop, VS Code, Cursor, or any other MCP host) tools that drive the Synapse X
executor and a live Elixir game client.

The server is named `Synapse MCP` and reports version `2.1.3b`.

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

## Client configuration

Most hosts accept a JSON block like this:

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

Start the Elixir game client and attach Synapse X (or enable Auto Inject) before
calling tools that need a game process.

## Tools

| Tool | Arguments | What it does |
| --- | --- | --- |
| `execute_script` | `code`, optional `pid` | Runs Luau in the attached client and returns its output |
| `get_console_output` | optional `pid`, `after_id` | Reads buffered console output (prints, warnings, errors) |
| `get_script_errors` | optional `pid`, `after_id` | Reads structured script errors with tracebacks |
| `get_diagnostic` | optional `pid` | Returns the executor's VM diagnostic report |
| `list_clients` | none | Lists running Elixir clients with PID and start time |
| `get_guidance` | none | Returns the built-in usage guidance for scripting |

When `pid` is omitted the first running Elixir client is used.

## Guidance / skills

`get_guidance` returns the short skill note that ships inside the server
(covering `WaitForChild`, remote events, GC rooting, and anti-cheat testing
habits). A copy lives in `docs/MCP_SKILLS.md` for reference.

## Security notes

- The MCP server has the same powers as the executor; only connect hosts you
  trust and only run scripts you have read.
- Output is filtered: the Synapse X console records prints, warnings and errors
  from executor scripts, not from game scripts.
- When the Synapse X console is disabled, script errors are forwarded to the
  Roblox console instead.
