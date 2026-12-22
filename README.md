# Synapse X (x86-64)

Windows x86-64 Synapse X: a Rust executor with the modified Luau environment and V3 `syn` / `syn.crypt` libraries, the built-in **Synapse v2.7** Luau decompiler, and a **Svelte 5 + Tauri 2** desktop UI rendered in WebView2. The UI lives in `ui-tauri`; it is the only UI. The original WinForms UI is retired and no longer part of the build.

> [!CAUTION]
> Use at your own risk. This project is not affiliated with Roblox Corporation, and third-party executors may violate Roblox's Terms of Use and lead to account action. Before redistributing, read [NOTICE.txt](NOTICE.txt) and the bundled AGPL/MIT license texts.

> [!IMPORTANT]
> Need help? Start with [BUILD.txt](BUILD.txt) for full build notes and [NOTICE.txt](NOTICE.txt) for attribution and license terms. For a ready-to-run build, download the [latest release](https://github.com/dissering/Synapse-X86_64/releases/latest).

## What is in the box

| Piece | Where | What it does |
| --- | --- | --- |
| Executor | `rust/crates/synapse-x-executor` | Named-pipe control server, Luau environment, renderer, decompiler bridge |
| Luau environment | `rust/env` | `syn` / `syn.crypt` V3 API, `Drawing`, `saveinstance`, Roblox shims |
| Decompiler | `rust/vendor/synapse-decompiler` | Synapse v2.7, embedded in the executor |
| Desktop UI | `ui-tauri` | Svelte 5 + TypeScript frontend, Tauri 2 shell; windows for editor, console, options, script hub, client manager and account key |
| Editor assets | `ui-tauri/public/editor` | `ace.js`, `mode-lua.js`, `ext-language_tools.js`, `editor.html` |
| CLVM mirror | `rust/crates/clvm-*` | Luau compiler and register VM in Rust |

The UI talks to the executor over its named control pipe `\\.\pipe\elixir_lua_<tag>_<pid>`: probe (`P`), version (`V`), identity/session (`I`), environment init (`W`), execute (`A`), console output (`O`), script errors (`R`), console enabled (`C`), synchronous source query (`X`) and diagnostics (`D`). The Tauri commands are listed in `ui-tauri/README.md`.

## Requirements

| Requirement | Notes |
| --- | --- |
| Windows 10/11 x64 | Runs as the invoking user; no elevation is requested |
| [WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/) | Runs the Tauri UI (present on current Windows) |
| [Rust](https://www.rust-lang.org/tools/install) 1.85+ | With Cargo and the `clippy` component |
| [Visual Studio 2022 C++ Build Tools](https://visualstudio.microsoft.com/vs/community/) | x64 C++ tools |
| [CMake](https://cmake.org/download/) 3.20+ | Used by the offline test harness |
| [.NET SDK](https://dotnet.microsoft.com/download) 6.0+ | Runs the theme merge test |
| [Git](https://git-scm.com/downloads) and [PowerShell](https://learn.microsoft.com/powershell/scripting/install/installing-powershell) | Checkout and build scripts |
| [Node.js](https://nodejs.org/) 20+ and npm | Builds the Svelte frontend in `ui-tauri` |

> [!TIP]
> The build scripts fetch pinned [Luau 0.750](https://github.com/luau-lang/luau/tree/0.750) and, for strict Luau checks, [luau-lsp 1.71.0](https://github.com/JohnnyMorganz/luau-lsp/releases/tag/1.71.0) automatically. You do not need to install them by hand.

## Build

Run from the repository root in PowerShell:

1. Build the pinned Luau 0.750 library (fetches and verifies Luau 0.750 at commit `d87dca357ec377579c12e68651356f7d08fbedfb`).

   ```powershell
   .\scripts\build-luau-0750.ps1
   ```

2. Run the offline test harness, strict Luau checks and the theme merge test.

   ```powershell
   .\tests\run-offline-tests.ps1
   .\tests\check-luau-strict.ps1
   .\tests\check-theme-merge.ps1
   ```

3. Test, lint and build the Rust executor.

   ```powershell
   Push-Location .\rust
   cargo test --release -p synapse-x-executor --lib
   cargo clippy --release -p synapse-x-executor --lib --no-deps -- -D warnings
   cargo build --release -p synapse-x-executor
   Pop-Location
   ```

4. Build the UI and stage the release.

   ```powershell
   .\build-tauri.ps1 -SkipNativeBuild -RuntimeDll .\rust\target\release\synapse_x_executor.dll
   ```

   `build-tauri.ps1` installs `ui-tauri/node_modules` with `npm ci` (or `npm install` when `node_modules` is absent), runs `npm run build`, then the Tauri build (or `cargo build --release` in `ui-tauri/src-tauri` when the Tauri CLI is unavailable). It copies the executable to `release\Synapse X.exe` and the executor DLL next to it as `release\synapse_x_executor.dll`. If `release\Synapse X.exe` is locked by a running instance, the Tauri build stays in `ui-tauri/src-tauri/target/release` and a warning is printed.

   Frontend-only and dev commands:

   ```powershell
   cd ui-tauri
   npm install
   npm run build      # Svelte frontend into dist/
   npm run check      # svelte-check
   npm run tauri dev  # run the app
   ```

### CLVM (Rust)

The Luau compiler and register VM (CLVM) is the Rust mirror in `rust/crates/clvm-*`; the C++ tree is retired. From `rust/`:

```powershell
cargo test -p clvm-lexer -p clvm-parser -p clvm-core -p clvm-bytecode -p clvm-compiler -p clvm-vm -p clvm-stdlib
cargo run --release -p clvm-cli -- --tests
```

The conformance suite prints `CLVM conformance: 386/386 passed, 0 failed`.

The Roblox bridge that hosted the C++ environment is the Rust mirror in `rust/crates/roblox-bridge`; the C++ copy is retired. From `rust/`:

```powershell
cargo test -p roblox-bridge
```

### Build output

| Path | What it is |
| --- | --- |
| `release/Synapse X.exe` | Tauri executable (Svelte UI) |
| `release/synapse_x_executor.dll` | Executor payload that sits next to it; it is also found in `%LOCALAPPDATA%\Synapse X\payloads` or via `SYNAPSE_X_EXECUTOR_DLL` |
| `ui-tauri/dist/` | Compiled frontend assets |
| `ui-tauri/src-tauri/target/release/bundle/` | Optional NSIS/MSI installers |

## Run

Start `release\Synapse X.exe`, or `npm run tauri dev` from `ui-tauri`. The main window opens the editor; the console window follows the **Show Console** option, and the other windows open from the editor's buttons. Settings, tabs, scripts, auto-exec files and themes live under `%LOCALAPPDATA%\Synapse X`.

## Verify

1. Run the build steps above and confirm every command exits `0`.
2. Confirm the release folder contains exactly the executable and the executor DLL, and print their sizes and SHA-256 hashes.

   ```powershell
   $entries = @(Get-ChildItem -LiteralPath .\release -Force | Sort-Object Name)
   $names = $entries.Name
   if ($names -ne @('Synapse X.exe', 'synapse_x_executor.dll')) {
       throw "unexpected release contents: $($names -join ', ')"
   }
   foreach ($file in $entries) {
       $hash = (Get-FileHash -LiteralPath $file.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
       Write-Output "asset=$($file.Name) bytes=$($file.Length) sha256=$hash"
   }
   ```

   Expected output has one `asset=Synapse X.exe` line and one `asset=synapse_x_executor.dll` line, each with `bytes=` and `sha256=`.

3. Open the app, press **Attach** with a game running, and confirm the console shows the executor output. Attach failures are reported in the UI instead of being hidden.

> [!NOTE]
> [`.github/workflows/ci.yml`](.github/workflows/ci.yml) runs the same chain on `windows-latest`: pinned Luau build, offline tests, strict Luau checks, theme merge test, Rust tests, clippy, executor DLL build, then the `ui-tauri` job (Node 20, `npm ci`, `npm run build`, `cargo check`, `build-tauri.ps1`) and its release-asset check. Tags matching `v*` publish the Tauri `release/Synapse X.exe` plus `synapse_x_executor.dll`, with the SHA-256 in the release notes.

## What is verified / not verified

**Verified by the offline harness and CI workflow**

- CI builds pinned Luau 0.750, runs the offline test harness and completion sync, the strict Luau checks, the theme merge test, Rust crate tests and clippy with warnings denied, and the executor DLL build.
- CI builds the Svelte frontend, runs `cargo check --locked` for the Tauri shell, builds the Tauri release and verifies the release assets.
- Cargo restores dependencies from the pinned manifests and `Cargo.lock` files.

**Not verified here**

- No local build or test transcript is recorded in this README; run the steps above or check the latest CI run for current results.
- The offline harness does not exercise a live Roblox client, so injection, pipe traffic and window capture against a real game are not covered.
- [NOTICE.txt](NOTICE.txt) records that no game save was run for the bundled UniversalSynSaveInstance integration.

## Synapse MCP

`Synapse X.exe --mcp` runs a stdio [Model Context Protocol](https://modelcontextprotocol.io) server named **Synapse MCP**. It exposes `execute_script`, `get_console_output`, `get_script_errors`, `get_diagnostic`, `list_clients` and `get_guidance` to an MCP host while the UI keeps running separately. The **Enable Synapse MCP** option in Settings controls whether `--mcp` starts. See [docs/MCP.md](docs/MCP.md) for host configuration and [docs/MCP_SKILLS.md](docs/MCP_SKILLS.md) for the bundled guidance.

## Notices

See [NOTICE.txt](NOTICE.txt) for full attribution and license terms before redistribution. Key points:

- The UI is adapted from SammyC's Synapse-ZUI (MIT license in `ui-tauri/LICENSE-Synapse-ZUI.txt`).
- The built-in Synapse v2.7 decompiler is derived from Tovek V2.7 (MIT license in `rust/vendor/synapse-decompiler/LICENSE.txt`).
- The bundled UniversalSynSaveInstance integration is AGPL v3; `Drawing.luau` had no upstream license at download time and redistribution permission has not been established here.

> [!WARNING]
> Preserve the attribution, license, and corresponding source notices in [NOTICE.txt](NOTICE.txt) and the bundled license files when redistributing.
