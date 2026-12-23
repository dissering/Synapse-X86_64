---
title: "Synapse MCP Guidance"
---

# Synapse MCP Guidance

This is the guidance `get_guidance` returns to an MCP client.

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
  .lua, .luau and .txt files of at most 10 MiB.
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
