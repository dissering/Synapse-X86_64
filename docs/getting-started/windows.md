# Script Hub, Client Manager, Auto Exec and Workspace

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
