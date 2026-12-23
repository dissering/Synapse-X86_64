# Settings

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

The Theme buttons next to these settings (Choose Background..., Theme Settings...) are covered in [Themes](../customization/themes/index.md).

Settings are stored in `%LOCALAPPDATA%\Synapse X\lib\settings.bin`, a small binary file with a versioned header (magic `SYNS`). It holds the toggles, editor theme, appearance fields and the account key. An older `settings.txt` in the same folder is read once and migrated. A corrupt or unreadable file is copied to `settings.bin.bak` and the defaults are used, so a bad file never stops the app.

Changes take effect immediately in the running app and are written when the app exits (the Theme dialog also saves when you click Apply).

**Reset Settings** deletes `settings.bin`, `settings.bin.bak`, any legacy `settings.txt` and the theme media folder, then restarts Synapse X.

The account key is entered in the Account Key window (`Synapse X.exe --account-key`). It is stored in `settings.bin` and is never sent back to the UI once saved.

## Updates

On startup Synapse X checks GitHub for a newer release and prompts when one exists.
