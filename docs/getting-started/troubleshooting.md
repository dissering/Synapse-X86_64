# Troubleshooting

## Troubleshooting

| What you see | Cause | What to do |
| --- | --- | --- |
| `Open the Synapse X game first.` | No running Elixir client with a game window | Start the game, wait for its window, click Attach again |
| `The executor DLL is not installed. Put synapse_x_executor.dll next to Synapse X.exe.` | The executor DLL was not found | Put `synapse_x_executor.dll` next to `Synapse X.exe` |
| `Injection failed: OpenProcess failed: ...` | Synapse X may not open the game process | Run Synapse X at the same or higher elevation as the game, then retry |
| `The embedded executor was mapped, but its control pipe did not respond.` | The DLL loaded but the executor did not answer | Restart the game and attach again |
| `Fully close and reopen the game to load the updated executor.` | The game still has an older executor DLL loaded | Fully exit the game, reopen it, attach again |
| `The game is changing servers or still loading. Try again when the new session is ready.` | The client has no live session yet | Wait for the new session, then retry |
| `Synapse X is not attached to this client (executor not injected)` | No executor pipe exists for the client: the DLL is not injected, the game restarted, or a different DLL tag is loaded | Attach again; if it persists, fully restart the game |
| `... the executor pipe is busy` | Another UI request held the executor's single pipe for too long | Wait a moment and retry |
| `Executor initialization failed: ...` | The executor could not start in the client | Read the detail, restart the game, attach again |
| No console window | **Show Console** is off | Tick **Options → Show Console** |
| The console will not close | The window is guarded on purpose | Turn **Show Console** off |
| A script error disappeared | The console view is bounded | Check `%LOCALAPPDATA%\Synapse X\errors.log` |
| A script is missing from the list | It is not in `scripts\`, or not a plain `.lua`, `.luau` or `.txt` file name | Move it into `scripts\` with a supported name |
| `Script must be between 1 byte and 10 MiB.` | The script is empty or too large | Shorten it or split it |

## Removing Synapse X

Close the app, delete the folder you extracted it to, and delete `%LOCALAPPDATA%\Synapse X` to remove settings, tabs, scripts and logs.
