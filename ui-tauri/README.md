# Synapse X UI (Tauri 2)

The shipped Svelte 5 + TypeScript + Tauri 2 UI for Synapse X. It recreates the
retired Windows Forms desktop UI: the WinForms control tree, Designer
coordinates, colours, fonts and event handlers were the source of truth, and
the Rust side replaces the C# executor backend, settings and file plumbing.
There is no WinForms fallback; this is the only UI.

Windows only: process discovery, window capture and the executor pipe client use
Win32 APIs.

## Layout

```
ui-tauri/
├── public/editor/            ace.js, mode-lua.js, ext-language_tools.js, editor.html (verbatim)
├── src/
│   ├── assets/               icons and logos taken from the WinForms resources
│   ├── lib/
│   │   ├── components/
│   │   │   ├── client/       ClientPanel (Client Manager card)
│   │   │   ├── controls/     FlatButton, WinCheckBox, WinComboBox, WinListBox, WinTextBox
│   │   │   ├── dialogs/      ContextMenu, InputBoxHost, MessageBoxHost
│   │   │   └── layout/       TitleBar, ResizeBorder, TabStrip, AceEditor
│   │   ├── console/          Console log formatting and embedded icon PNGs
│   │   ├── services/         Typed invoke wrappers for every Tauri command
│   │   ├── stores/           Svelte 5 rune stores (settings, clients, tabs, console, theme, dialogs)
│   │   └── format.ts
│   ├── routes/               EditorRoute, ConsoleRoute, OptionsRoute, ScriptHubRoute,
│   │                         ClientManagerRoute, AccountKeyRoute
│   ├── styles/               theme.css (default theme colours), global.css
│   └── types/                Settings, backend DTOs, ScriptBlox DTOs, Ace API
└── src-tauri/
    ├── capabilities/default.json   least-privilege permissions
    ├── src/commands/               Tauri commands (backend, settings, tabs, scripts, scripthub, system, windows)
    ├── src/services/               pipe protocol, client discovery, capture, injection,
    │                               monitor loops, theme, paths, MCP stdio server
    └── src/state.rs                shared state across all windows
```

Every WinForms window is a separate Tauri window with its own hash route:

| WinForms form | Route | Window |
|---|---|---|
| `SynapseX` (Form1) | `/` | main, 853x381, min 853x381, resizable |
| `ExecutionConsoleForm` | `/console` | 820x460, min 560x320, resizable, user close blocked |
| `Options` (Form4) | `/options` | 330x430, fixed |
| `ScriptHub` (Form3) | `/scripthub` | 464x390, fixed |
| `ClientManager` (Form5) | `/clientmanager` | 500x500, fixed |
| `AccountKeyPrompt` (Form2) | `/accountkey` | 530x120, fixed, opened with `--account-key` |

## Requirements

- Windows 10/11 x64
- Node.js 20+ and npm
- Rust 1.85+ with the MSVC toolchain and Visual Studio 2022 C++ build tools
- WebView2 Runtime (installed on current Windows)

## Run

```powershell
cd ui-tauri
npm install
npm run tauri dev
```

The first Rust build downloads and compiles the Tauri dependency tree.

## Build

The shipped path is the `ui-tauri` job in `.github/workflows/ci.yml`: it
installs and builds the frontend, runs the Tauri release build, stages the
executable and `synapse_x_executor.dll`, and packs both into
`release\Synapse-X-windows-x64.zip`, which is the only release asset.

```powershell
cd ui-tauri
npm install
npm run build          # frontend only, output in dist/
npm run tauri build    # NSIS and MSI bundles in src-tauri/target/release/bundle/
```

Checks:

```powershell
npm run check          # svelte-check
$env:TMP = "..\.build\tmp"; $env:TEMP = $env:TMP
cd src-tauri; cargo check
```

## Executor integration

The UI talks to the executor over its named control pipe
`\\.\pipe\elixir_lua_<tag>_<pid>` using the protocol implemented by
`src-tauri/src/services/backend.rs`:

| Command | Meaning |
|---|---|
| `P` | probe, one byte `1` when alive |
| `V` | protocol version, expects `3` |
| `I` | identity blob (`name\tuser\tsession`) |
| `W` | environment initialization, status byte + message blob |
| `A` + length + source | execute, status byte + output blob |
| `O` + `u64` after id | console output batch |
| `R` + `u64` after id | script error batch |
| `C` + `0/1` | console enabled, one ack byte |
| `X` + length + source | synchronous source query |
| `D` | diagnostic blob |

The Attach button injects the executor with `LoadLibraryW` when the DLL is
available, then probes the pipe and prepares the session:

- `%LOCALAPPDATA%\Synapse X\payloads\synapse_x_executor*.dll`, or
- `synapse_x_executor.dll` next to the application, or
- the path in `SYNAPSE_X_EXECUTOR_DLL`.

If the DLL is not installed the UI reports that instead of pretending to attach.
A copy is built by the repository's Rust workspace
(`rust/target/release/synapse_x_executor.dll`).

## Data locations

The same `%LOCALAPPDATA%\Synapse X` tree as the WinForms build:

- `lib\settings.txt` - nine lines, same order as `GlobalVariablesClass`
- `lib\tabs\*.json` - saved editor tabs
- `scripts\` - script list for the right-hand list box
- `autoexec\` - executed after a successful attach
- `lib\scripthub\` - local hub scripts (the hub browses ScriptBlox online)
- `theme\theme.json` - colours; `theme\editor.html` optionally replaces the editor shell
- `errors.log` - structured script error reports
- `payloads\` - executor DLLs

## MCP

`Synapse X.exe --mcp` starts the stdio Model Context Protocol server with the
same tools as `McpServer.cs`: `execute_script`, `get_console_output`,
`get_script_errors`, `get_diagnostic`, `list_clients`, `get_guidance`. It reads
the MCP enabled flag from settings.

## Theme

`theme.json` is created with the same default structure as `ThemeManager.cs`.
Each window maps its section (`SynapseX`, `Options`, `ScriptHub`, `ClientManager`,
`AccountKeyPrompt`) onto CSS custom properties in
`src/lib/stores/theme.svelte.ts`. A custom `theme/editor.html` is used when present:
the three editor scripts are inlined the same way `EmbedJavaScriptContent` does
for the embedded template. Other relative files a custom editor HTML references
are not served.
