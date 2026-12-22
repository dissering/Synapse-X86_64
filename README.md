# Synapse X (x86-64)

Windows x86-64 Synapse X release packaged as a single `Synapse.X.exe`, with the built-in **Synapse v2.7** Luau decompiler, V3 `syn` / `syn.crypt` libraries, and a structured script error console. The shipped UI is the Svelte 5 + Tauri 2 app in `ui-tauri` (WebView2); the original WinForms UI in `ui/synapse-x` is kept as a fallback build.

> [!CAUTION]
> Use at your own risk. This project is not affiliated with Roblox Corporation, and third-party executors may violate Roblox's Terms of Use and lead to account action. Before redistributing, read [NOTICE.txt](NOTICE.txt) and the bundled AGPL/MIT license texts.

> [!IMPORTANT]
> Need help? Start with [BUILD.txt](BUILD.txt) for full build notes and [NOTICE.txt](NOTICE.txt) for attribution and license terms. For a ready-to-run build, download the [latest release](https://github.com/dissering/Synapse-X86_64/releases/latest).


## Download

| Item | Detail |
| --- | --- |
| Source | [Latest release](https://github.com/dissering/Synapse-X86_64/releases/latest) |
| Artifact | One self-contained `Synapse.X.exe` |
| Updates | Automatic, SHA-256-verified |
| Recipient runtime | [Microsoft Edge WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/) |

> [!NOTE]
> The release EXE bundles the .NET runtime, the executor DLL, and the built-in Synapse v2.7 decompiler. Recipient systems still need WebView2.

## Requirements

| Requirement | Notes |
| --- | --- |
| Windows 10/11 x64 | Runs as the invoking user; no elevation is requested |
| [WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/) | Runs the UI |
| [Rust](https://www.rust-lang.org/tools/install) 1.85+ | With Cargo and the `clippy` component |
| [Visual Studio 2022 C++ Build Tools](https://visualstudio.microsoft.com/vs/community/) | x64 C++ tools |
| [CMake](https://cmake.org/download/) 3.20+ | Used by the offline test harness |
| [.NET SDK](https://dotnet.microsoft.com/download) 6.0+ | Builds the .NET 6 Windows UI |
| [Git](https://git-scm.com/downloads) and [PowerShell](https://learn.microsoft.com/powershell/scripting/install/installing-powershell) | Checkout and build scripts |
| [Node.js](https://nodejs.org/) 20+ | Builds the Svelte frontend in `ui-tauri` (and the editor completion checks) |

> [!TIP]
> The build scripts fetch pinned [Luau 0.750](https://github.com/luau-lang/luau/tree/0.750) and, for strict Luau checks, [luau-lsp 1.71.0](https://github.com/JohnnyMorganz/luau-lsp/releases/tag/1.71.0) automatically. You do not need to install them by hand.

## Build

Run from the repository root in PowerShell:

1. Build the pinned Luau 0.750 library (fetches and verifies Luau 0.750 at commit `d87dca357ec377579c12e68651356f7d08fbedfb`).

   ```powershell
   .\scripts\build-luau-0750.ps1
   ```

2. Run the offline test harness and completion sync.

   ```powershell
   .\tests\run-offline-tests.ps1
   ```

3. Run the strict Luau checks and the theme merge test.

   ```powershell
   .\tests\check-luau-strict.ps1
   .\tests\check-theme-merge.ps1
   ```

4. Test, lint, and build the Rust executor.

   ```powershell
   Push-Location .\rust
   cargo test --release -p synapse-x-executor --lib
   cargo clippy --release -p synapse-x-executor --lib --no-deps -- -D warnings
   cargo build --release -p synapse-x-executor
   Pop-Location
   ```

5. Build the UI release. The Svelte 5 + Tauri 2 UI is the shipped UI; the WinForms build stays as a fallback.

   ```powershell
   # Shipped UI (Svelte 5 + Tauri 2):
   .\build-tauri.ps1 -SkipNativeBuild -RuntimeDll .\rust\target\release\synapse_x_executor.dll

   # Fallback UI (WinForms), still supported:
   .\build-ui.ps1 -SkipNativeBuild -RuntimeDll .\rust\target\release\synapse_x_executor.dll
   ```

   `build-tauri.ps1` runs `npm ci` (or `npm install` when `node_modules` is absent), `npm run build`, then the Tauri build (or `cargo build --release` when the Tauri CLI is unavailable). If npm or the Tauri CLI cannot be reached offline it says so and falls back to `build-ui.ps1` unless `-NoFallback` is passed.

### CLVM (Rust)

The Luau compiler and register VM (CLVM) is the Rust mirror in `rust/crates/clvm-*`; the C++ tree is retired. From `rust/`:

```powershell
cargo test -p clvm-lexer -p clvm-parser -p clvm-core -p clvm-bytecode -p clvm-compiler -p clvm-vm -p clvm-stdlib
cargo run --release -p clvm-cli -- --tests
```

The conformance suite prints `CLVM conformance: 386/386 passed, 0 failed`.

The Roblox bridge that hosted the C++ environment is the Rust mirror in
`rust/crates/roblox-bridge`; the C++ copy is retired. From `rust/`:

```powershell
cargo test -p roblox-bridge
```

### Build output

| Path | What it is |
| --- | --- |
| `release/Synapse X.exe` | Tauri build (shipped UI). The executor DLL sits next to it as `release/synapse_x_executor.dll`; it is also found in `%LOCALAPPDATA%\Synapse X\payloads` or via `SYNAPSE_X_EXECUTOR_DLL` |
| `build-ui.ps1` output | WinForms fallback: `release/Synapse X.exe`, a single compressed, ReadyToRun file with the executor DLL and built-in Synapse v2.7 decompiler embedded; no sidecar `Injector.dll` or separate decompiler files are required |

## Verify

1. Run the build steps above and confirm every command exits `0`.
2. Confirm the release folder contains only `Synapse X.exe` and print its size and SHA-256.

   ```powershell
   $entries = @(Get-ChildItem -LiteralPath .\release -Force)
   if ($entries.Count -ne 1 -or $entries[0].Name -ne 'Synapse X.exe') {
       throw "release folder must contain only Synapse X.exe: $($entries.Name -join ', ')"
   }
   $exe = $entries[0]
   $hash = (Get-FileHash -LiteralPath $exe.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
   Write-Output "asset=$($exe.Name)"
   Write-Output "bytes=$($exe.Length)"
   Write-Output "sha256=$hash"
   ```

   Expected output starts with `asset=Synapse X.exe`, followed by `bytes=` and `sha256=` lines.

> [!NOTE]
> [`.github/workflows/ci.yml`](.github/workflows/ci.yml) runs the same chain on `windows-latest` (Luau build, offline tests, strict Luau checks, theme merge test, Rust tests, clippy, executor DLL build) using `--locked` for Cargo. It then builds the Tauri UI (`ui-tauri` job: Node 20, `npm ci`, `npm run build`, `cargo check`, `build-tauri.ps1`) and keeps the WinForms single-file publish as a fallback job (`ui-winforms`, with its single-asset `release/` check). Tags matching `v*` publish the Tauri `release/Synapse X.exe` (plus `synapse_x_executor.dll`) with its SHA-256 in the release notes, or the WinForms exe when the Tauri artifact is missing.

## What is verified / not verified

**Verified by the offline harness and CI workflow**

- The Windows CI workflow builds pinned Luau 0.750, runs the offline test harness and completion check, runs strict Luau checks, runs the theme merge test, runs Rust crate tests and clippy with warnings denied, builds the executor DLL, builds the single-file release, and verifies `release/` contains only `Synapse X.exe`.
- Cargo and NuGet restore dependencies from the pinned project manifests.

**Not verified here**

- No local build or test transcript is recorded in this README; run the steps above or check the latest CI run for current results.
- The offline harness does not exercise a live Roblox client.
- [NOTICE.txt](NOTICE.txt) records that no game save was run for the bundled UniversalSynSaveInstance integration.

## Synapse MCP

`Synapse X.exe --mcp` runs a stdio [Model Context Protocol](https://modelcontextprotocol.io) server named **Synapse MCP**. It exposes `execute_script`, `get_console_output`, `get_script_errors`, `get_diagnostic`, `list_clients` and `get_guidance` to an MCP host while the UI keeps running separately. The **Enable Synapse MCP** option in Settings controls whether `--mcp` starts. See [docs/MCP.md](docs/MCP.md) for host configuration and [docs/MCP_SKILLS.md](docs/MCP_SKILLS.md) for the bundled guidance.

## Notices

See [NOTICE.txt](NOTICE.txt) for full attribution and license terms before redistribution. Key points:

- The UI is adapted from SammyC's Synapse-ZUI (MIT license in `ui/synapse-x/LICENSE.txt`).
- The built-in Synapse v2.7 decompiler is derived from Tovek V2.7 (MIT license in `rust/vendor/synapse-decompiler/LICENSE.txt`).
- The bundled UniversalSynSaveInstance integration is AGPL v3; `Drawing.luau` had no upstream license at download time and redistribution permission has not been established here.

> [!WARNING]
> Preserve the attribution, license, and corresponding source notices in [NOTICE.txt](NOTICE.txt) and the bundled license files when redistributing.
