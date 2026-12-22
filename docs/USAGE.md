# Using Synapse X

This guide covers the desktop app: installing the release, attaching to a game client, running scripts, and the windows and folders around them.

## Requirements

- Windows 10 or 11, x86-64.
- Microsoft WebView2 Runtime (included with current Windows).
- An Elixir game client: `ElixirGameClient.exe`, `Elixir.exe` or `elixir-runtime.exe`, with its `ElixirGameWindow` window.

Synapse X runs as the invoking user and does not ask for elevation. If the game runs elevated, start Synapse X at the same level, or injection will be denied by the operating system.

## Install and run

1. Download `Synapse-X-windows-x64.zip` from the [latest release](https://github.com/dissering/Synapse-X86_64/releases/latest).
2. Extract it to a folder you can write to. Keep `Synapse X.exe` and `synapse_x_executor.dll` together.
3. Run `Synapse X.exe`. The editor opens, and the console opens too while **Show Console** is on (the default).

The executor payload is loaded from, in order:

1. the file named by the `SYNAPSE_X_EXECUTOR_DLL` environment variable, when it exists;
2. `synapse_x_executor.dll` next to `Synapse X.exe`;
3. the first `synapse_x_executor*.dll` in `%LOCALAPPDATA%\Synapse X\payloads`.

Two command-line switches change what starts:

| Command | Starts |
| --- | --- |
| `Synapse X.exe --mcp` | The stdio MCP server, without windows. See [MCP.md](MCP.md). |
| `Synapse X.exe --account-key` | The Account Key window for entering a key (the UI still starts). |

## Where Synapse X keeps its files

Everything is under `%LOCALAPPDATA%\Synapse X`:

| Path | Contents |
| --- | --- |
| `autoexec\` | Scripts run automatically after attaching |
| `scripts\` | Scripts listed in the editor (`.lua`, `.luau`, `.txt`) |
| `theme\` | `theme.json`, an optional `editor.html`, and `media\` for background files |
| `workspace\` | Free-form folder, opened with the Workspace button |
| `payloads\` | Optional copies of the executor DLL |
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

## The editor

The main window is the editor:

- **Tabs** across the top. `+` adds a tab; `X` closes one, asking first while **Tab Closing Prompt** is on. Right-click a tab for **Save Tab**, **Rename Tab** and **Clear Tabs**. Tab names are limited to 20 characters and the last tab cannot be closed.
- **Script list** on the right, showing files from `scripts\`. Right-click it for **Execute**, **Load Into Editor**, **New Script**, **Rename**, **Delete**, **Open Scripts Folder** and **Refresh**. Double-click a script to open it in a tab.
- **Button row**: **Execute** (runs the active tab in every enabled client), **Clear**, **Open File**, **Execute File**, **Save File**, **Options**, **Attach** and **Script Hub**.

Tabs are restored from `lib\tabs` on the next launch. Content is written back when you use **Save Tab**, rename a tab, or exit the app.

## Running scripts

1. Attach to a client.
2. Type or open a script in a tab.
3. Click **Execute**. The script is sent to every enabled client; prints, warnings and errors show up in the console.

The same path is used by **Execute File**, the script list's **Execute** entry and Script Hub's **Execute** button. A script must be between 1 byte and 10 MiB.

If no client is enabled, execution reports `Select an attached game client first.`

## The console

The console window shows output from executor scripts: prints, warnings, and errors with their traceback. Output from the game itself stays in Roblox's own console.

- Show or hide it with **Options → Show Console**. It opens when a client attaches while the option is on. The window cannot be closed by hand; turn the option off to close it (it can be minimized).
- **Copy All** copies the visible log to the clipboard. **Clear** empties the window.
- The window keeps the most recent 400,000 characters. When older entries are dropped between polls, the console prints an `N entries dropped` notice.
- Every script error is also appended to `%LOCALAPPDATA%\Synapse X\errors.log`, whether the console is open or not. Each entry has a UTC timestamp, PID, error kind, source, message and traceback. When the file passes 2 MiB it is renamed to `errors.log.old` and a fresh log is started.
- With **Show Console** off, errors are forwarded to Roblox's console instead.

## Script Hub

Script Hub browses the ScriptBlox catalog. Search by name (Enter or **Search**), page with `<` and `>`, read the selected script's details, and click **Execute** to run it in the attached client. It needs an internet connection and an attached client. **Close** dismisses the window.

## Client Manager

**Options → Client Manager** shows one panel per attached Elixir client:

- The player's headshot and name, loaded from the client (the PID is shown until the name arrives).
- A live screenshot of the client, refreshed about four times a second.
- **Kill** terminates that game process. It checks the process start time first, so a client that has since restarted is left alone.
- **Enabled** selects the client for script execution and console output.

## Auto Exec

Files in `%LOCALAPPDATA%\Synapse X\autoexec` run automatically after a client is attached, once per game session:

- Only `.lua` and `.luau` files run, in case-insensitive name order.
- At most 128 files and 16 MiB in total; empty files and files over 10 MiB are skipped.
- A failing file is written to `errors.log`, and the remaining files still run.

Open the folder with **Options → Auto Exec**.

## Workspace

**Options → Workspace** opens `%LOCALAPPDATA%\Synapse X\workspace`. It is a plain folder for files you want to keep alongside your scripts; nothing runs from it automatically.

## Settings

The Options window holds every saved setting:

| Option | Default | Effect |
| --- | --- | --- |
| Auto Inject | off | Attaches to new Elixir clients automatically |
| Unlock FPS | off | Saved preference for the frame-rate cap (scripts can also call `setfpscap`) |
| Clear Editor Prompt | on | Asks before **Clear** empties the editor |
| Tab Closing Prompt | on | Asks before closing a tab or all tabs |
| Top Most | on | Keeps every Synapse X window above other windows |
| Show Console | on | Opens the console window; turning it off closes it |
| Enable Synapse MCP | on | Allows `--mcp` to start the MCP server |
| Editor Theme | `tomorrow_night_eighties` | Ace theme for the script editor |

The Theme buttons next to these settings (Choose Background..., Theme Settings...) are covered in [THEMES.md](THEMES.md).

Settings are stored in `%LOCALAPPDATA%\Synapse X\lib\settings.bin`, a small binary file with a versioned header (magic `SYNS`). It holds the toggles, editor theme, appearance fields and the account key. An older `settings.txt` in the same folder is read once and migrated. A corrupt or unreadable file is copied to `settings.bin.bak` and the defaults are used, so a bad file never stops the app.

Changes take effect immediately in the running app and are written when the app exits (the Theme dialog also saves when you click Apply).

**Reset Settings** deletes `settings.bin`, `settings.bin.bak`, any legacy `settings.txt` and the theme media folder, then restarts Synapse X.

The account key is entered in the Account Key window (`Synapse X.exe --account-key`). It is stored in `settings.bin` and is never sent back to the UI once saved.

## Updates

On startup Synapse X checks GitHub for a newer release and prompts when one exists.

## Troubleshooting

| What you see | Cause | What to do |
| --- | --- | --- |
| `Open the Synapse X game first.` | No running Elixir client with a game window | Start the game, wait for its window, click Attach again |
| `The executor payload is not installed. Put synapse_x_executor.dll next to the application or in %LOCALAPPDATA%\Synapse X\payloads.` | The executor DLL was not found | Put `synapse_x_executor.dll` next to `Synapse X.exe` |
| `Injection failed: OpenProcess failed: ...` | Synapse X may not open the game process | Run Synapse X at the same or higher elevation as the game, then retry |
| `The embedded executor was mapped, but its control pipe did not respond.` | The DLL loaded but the executor did not answer | Restart the game and attach again |
| `Fully close and reopen the game to load the updated executor.` | The game still has an older executor DLL loaded | Fully exit the game, reopen it, attach again |
| `The game is changing servers or still loading. Try again when the new session is ready.` | The client has no live session yet | Wait for the new session, then retry |
| `Executor initialization failed: ...` | The executor could not start in the client | Read the detail, restart the game, attach again |
| No console window | **Show Console** is off | Tick **Options → Show Console** |
| The console will not close | The window is guarded on purpose | Turn **Show Console** off |
| A script error disappeared | The console view is bounded | Check `%LOCALAPPDATA%\Synapse X\errors.log` |
| A script is missing from the list | It is not in `scripts\`, or not a plain `.lua`, `.luau` or `.txt` file name | Move it into `scripts\` with a supported name |
| `Script must be between 1 byte and 10 MiB.` | The script is empty or too large | Shorten it or split it |

## Removing Synapse X

Close the app, delete the folder you extracted it to, and delete `%LOCALAPPDATA%\Synapse X` to remove settings, tabs, scripts and logs.
