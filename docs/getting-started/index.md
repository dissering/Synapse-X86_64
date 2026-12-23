---
title: "Using Synapse X"
---

# Using Synapse X

Everything the desktop app needs: install it, attach to a game client, and run
your first script. The editor, console and the other windows have their own
pages.

## Requirements

- Windows 10 or 11, x86-64.
- Microsoft WebView2 Runtime (included with current Windows).
- An Elixir game client: `ElixirGameClient.exe`, `Elixir.exe` or `elixir-runtime.exe`, with its `ElixirGameWindow` window.

Synapse X requests administrator elevation on launch (UAC prompt). If the game runs elevated, start Synapse X at the same level, or injection will be denied by the operating system.

## Install and run

1. Download `Synapse-X-windows-x64.zip` from the [latest release](https://github.com/dissering/Synapse-X86_64/releases/latest).
2. Extract it to a folder you can write to. Keep `Synapse X.exe` and `synapse_x_executor.dll` together.
3. Run `Synapse X.exe`. The editor opens, and the console opens too while **Show Console** is on (the default).

The executor DLL is loaded from `synapse_x_executor.dll` next to `Synapse X.exe`.

Two command-line switches change what starts:

| Command | Starts |
| --- | --- |
| `Synapse X.exe --mcp` | The stdio MCP server, without windows. See [MCP](../mcp/index.md). |
| `Synapse X.exe --account-key` | The Account Key window for entering a key (the UI still starts). |

## Where Synapse X keeps its files

Everything is under `%LOCALAPPDATA%\Synapse X`:

| Path | Contents |
| --- | --- |
| `autoexec\` | Scripts run automatically after attaching |
| `scripts\` | Scripts listed in the editor (`.lua`, `.luau`, `.txt`) |
| `theme\` | `theme.json`, an optional `editor.html`, and `media\` for background files |
| `workspace\` | Free-form folder, opened with the Workspace button |
| `lib\tabs\` | Saved editor tabs, one JSON file per tab |
| `lib\settings.bin` | Saved settings, editor theme, appearance and account key |
| `errors.log` | Script errors, appended by the app |

## Attaching to a game client

Scripts only run in a running Elixir game client that Synapse X has attached to.

1. Start the game and wait for its window.
2. Click **Attach** in the editor's button row. Synapse X attaches to every Elixir client it finds, maps `synapse_x_executor.dll` into it and prepares the executor. Once a client is attached the button reads **Attached**.
3. To attach automatically from now on, tick **Auto Inject** in Options. Synapse X then tries each new client once a second, at most once every 5 seconds per client.

Attached clients appear in the Client Manager. The **Enabled** checkbox there chooses which clients receive scripts and console output; the first attached client is enabled automatically.

If no game is running yet, Attach reports `Open the Synapse X game first.`
