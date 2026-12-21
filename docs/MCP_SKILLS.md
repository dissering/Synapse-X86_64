# Synapse MCP guidance

Synapse MCP exposes the Synapse X executor (Elixir x86-64 client) to an MCP client.

## Tools
- `execute_script` runs Luau with the executor's globals (`game`, `task`, `syn.*`,
  `getgenv`, `hookfunction`, `getconnections`, `request`, ...). Top-level scripts
  run on a yieldable thread, so `task.wait` and `WaitForChild` work.
- `get_console_output` / `get_script_errors` poll with `after_id` to follow new entries.
- `get_diagnostic` reports VM attachment details for a client.
- `list_clients` lists running Elixir client PIDs.

## Practical notes
- Prefer `WaitForChild(name, timeout)` over busy loops when a service or child may not exist yet.
- `RemoteEvent`: `:FireServer(...)`; `RemoteFunction`: `:InvokeServer(...)`; `BindableEvent`: `:Fire(...)`.
- Keep long-lived references (connections, Drawing objects, loops) in `getgenv()` so GC does not collect them, and disconnect when done.
- For anti-cheat work stay inside the executor sandbox (`hookfunction`, `getrawmetatable`, `debug.*`), avoid writing files the game can read, and change one thing at a time.
- Errors raised inside `task.spawn`/`defer`/`delay` callbacks are reported to the Synapse X console; with the console disabled they go to the Roblox console instead.
