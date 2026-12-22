# Synapse MCP guidance

Synapse MCP exposes the Synapse X executor (Elixir x86-64 client), the
workspace and scripts folders, and the saved settings to an MCP client.

## Executor tools
- `execute_script` runs Luau with the executor's globals (`game`, `task`, `syn.*`,
  `getgenv`, `hookfunction`, `getconnections`, `request`, ...). Top-level scripts
  run on a yieldable thread, so `task.wait` and `WaitForChild` work.
- `execute_file` reads a `.lua`/`.luau` file under `%LOCALAPPDATA%\Synapse X\workspace`
  and runs it, so larger scripts never have to be pasted through JSON.
- `get_console_output` / `get_script_errors` poll with `after_id` to follow new entries.
- `get_diagnostic` reports VM attachment details for a client.
- `list_clients` / `get_client_info` list running Elixir clients with PID, start
  time, working set and attachment state.

## Files and settings
- `list_scripts` / `read_script` / `write_script` work on the flat scripts folder
  (`%LOCALAPPDATA%\Synapse X\scripts`); names are single file names ending in
  `.lua`, `.luau` or `.txt`.
- `get_settings` / `set_setting` read and write `settings.txt` (auto inject, top
  most, console enabled, MCP enabled, editor theme, FPS unlock, prompts). Changes
  apply on the next launch; a running UI may overwrite the file when it saves.
  The license key is never returned.

## Practical notes
- Prefer `WaitForChild(name, timeout)` over busy loops when a service or child may not exist yet.
- `RemoteEvent`: `:FireServer(...)`; `RemoteFunction`: `:InvokeServer(...)`; `BindableEvent`: `:Fire(...)`.
- Keep long-lived references (connections, Drawing objects, loops) in `getgenv()` so GC does not collect them, and disconnect when done.
- For anti-cheat work stay inside the executor sandbox (`hookfunction`, `getrawmetatable`, `debug.*`), avoid writing files the game can read, and change one thing at a time.
- Errors raised inside `task.spawn`/`defer`/`delay` callbacks are reported to the Synapse X console; with the console disabled they go to the Roblox console instead.
