# The console

## The console

The console window shows output from executor scripts: prints, warnings, and errors with their traceback. Output from the game itself stays in Roblox's own console.

- Show or hide it with **Options → Show Console**. It opens when a client attaches while the option is on. The window cannot be closed by hand; turn the option off to close it (it can be minimized).
- **Copy All** copies the visible log to the clipboard. **Clear** empties the window.
- The window keeps the most recent 400,000 characters. When older entries are dropped between polls, the console prints an `N entries dropped` notice.
- Every script error is also appended to `%LOCALAPPDATA%\Synapse X\errors.log`, whether the console is open or not. Each entry has a UTC timestamp, PID, error kind, source, message and traceback. When the file passes 2 MiB it is renamed to `errors.log.old` and a fresh log is started.
- With **Show Console** off, errors are forwarded to Roblox's console instead.
