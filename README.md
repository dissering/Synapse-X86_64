# Synapse X (x86-64)

Windows x86-64 Synapse X: a Rust executor with a modified Luau environment and the V3 `syn` / `syn.crypt` libraries, the built-in Synapse v2.7 Luau decompiler, and a Svelte 5 + Tauri 2 desktop UI rendered in WebView2. The UI lives in `ui-tauri`; it is the only UI.

## Download

The release is one archive, [`Synapse-X-windows-x64.zip`](https://github.com/dissering/Synapse-X86_64/releases/latest). Extract it and run `Synapse X.exe`; keep `synapse_x_executor.dll` in the same folder, since the UI loads the executor payload from beside the executable (or from `%LOCALAPPDATA%\Synapse X\payloads`).

> [!CAUTION]
> Use at your own risk. This project is not affiliated with Roblox Corporation, and third-party executors may violate Roblox's Terms of Use and lead to account action. Before redistributing, read [NOTICE.txt](NOTICE.txt) and the bundled AGPL/MIT license texts.

## Requirements

| Requirement | Notes |
| --- | --- |
| Windows 10/11 x64 | Runs as the invoking user; no elevation is requested |
| [WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/) | Runs the Tauri UI (present on current Windows) |
| [Rust](https://www.rust-lang.org/tools/install) 1.85+ | MSVC toolchain with the `clippy` component |
| [Visual Studio 2022 C++ Build Tools](https://visualstudio.microsoft.com/vs/community/) | x64 C++ tools |
| [CMake](https://cmake.org/download/) 3.20+ | Pinned Luau build and offline test harness |
| [.NET SDK](https://dotnet.microsoft.com/download) 6.0+ | Theme merge test |
| [Git](https://git-scm.com/downloads) | Luau source checkout |
| [Node.js](https://nodejs.org/) 20+ and npm | Builds the Svelte frontend in `ui-tauri` |
| [PowerShell](https://learn.microsoft.com/powershell/scripting/install/installing-powershell) 7 | Runs the commands below |

## Build

From the repository root in PowerShell. The same steps run in [`.github/workflows/ci.yml`](.github/workflows/ci.yml).

1. Build the pinned Luau 0.750 library (`build.rs` and the offline harness link it).

   ```powershell
   git clone --depth 1 --branch 0.750 --single-branch https://github.com/luau-lang/luau.git .build\luau-0.750-src
   cmake -S .build\luau-0.750-src -B .build\luau-0.750-build -G "Visual Studio 17 2022" -A x64 `
       -DLUAU_BUILD_CLI=OFF -DLUAU_BUILD_TESTS=OFF -DLUAU_BUILD_WEB=OFF `
       -DLUAU_BUILD_SHARED=OFF -DLUAU_STATIC_CRT=OFF -DLUAU_EXTERN_C=OFF
   cmake --build .build\luau-0.750-build --config Release --target Luau.Compiler Luau.VM --parallel 4
   lib.exe /NOLOGO /OUT:.build\luau-0.750-build\Release\luau.lib `
       .build\luau-0.750-build\Release\Luau.Compiler.lib `
       .build\luau-0.750-build\Release\Luau.Ast.lib `
       .build\luau-0.750-build\Release\Luau.Bytecode.lib `
       .build\luau-0.750-build\Release\Luau.Common.lib `
       .build\luau-0.750-build\Release\Luau.VM.lib
   ```

   The source must be the `0.750` tag at commit `d87dca357ec377579c12e68651356f7d08fbedfb`.

2. Test, lint and build the Rust executor.

   ```powershell
   Push-Location rust
   cargo test --release --locked --lib -p synapse-x-executor
   cargo clippy --release --locked --offline -p synapse-x-executor --lib --no-deps -- -D warnings
   cargo build --release --locked -p synapse-x-executor
   Pop-Location
   ```

3. Build the UI and stage the release.

   ```powershell
   Push-Location ui-tauri
   npm ci
   npm run tauri build -- --no-bundle
   Pop-Location
   New-Item -ItemType Directory release -Force | Out-Null
   Copy-Item ui-tauri\src-tauri\target\release\synapse-x.exe 'release\Synapse X.exe' -Force
   Copy-Item rust\target\release\synapse_x_executor.dll release\synapse_x_executor.dll -Force
   Compress-Archive -Path 'release\Synapse X.exe', 'release\synapse_x_executor.dll' `
       -DestinationPath 'release\Synapse-X-windows-x64.zip' -Force
   ```

   Frontend-only commands:

   ```powershell
   cd ui-tauri
   npm run build      # Svelte frontend into dist/
   npm run check      # svelte-check
   npm run tauri dev  # run the app
   ```

4. Optional Rust checks for the CLVM mirror and Roblox bridge, from `rust/`.

   ```powershell
   cargo test -p clvm-lexer -p clvm-parser -p clvm-core -p clvm-bytecode -p clvm-compiler -p clvm-vm -p clvm-stdlib
   cargo run --release -p clvm-cli -- --tests
   cargo test -p roblox-bridge
   ```

   The offline harness, editor completion sync, strict Luau analysis and theme merge test are run directly by CI; their commands are in `.github/workflows/ci.yml`.

Build output:

| Path | What it is |
| --- | --- |
| `release/Synapse-X-windows-x64.zip` | Single release archive: `Synapse X.exe` and `synapse_x_executor.dll` |
| `ui-tauri/dist/` | Compiled frontend assets |

## Run

Extract `release\Synapse-X-windows-x64.zip` and start `Synapse X.exe` with `synapse_x_executor.dll` next to it, or run `npm run tauri dev` from `ui-tauri`. The main window opens the editor; the console window follows the **Show Console** option. Settings, tabs, scripts, auto-exec files and themes live under `%LOCALAPPDATA%\Synapse X`.

`Synapse X.exe --mcp` starts the stdio MCP server; see [docs/MCP.md](docs/MCP.md).

## Notices

See [NOTICE.txt](NOTICE.txt) for full attribution and license terms before redistribution. Key points:

- The UI is adapted from SammyC's Synapse-ZUI (MIT license in `ui-tauri/LICENSE-Synapse-ZUI.txt`).
- The built-in Synapse v2.7 decompiler is derived from Tovek V2.7 (MIT license in `rust/vendor/synapse-decompiler/LICENSE.txt`).
- The bundled UniversalSynSaveInstance integration is AGPL v3; `Drawing.luau` had no upstream license at download time and redistribution permission has not been established here.

> [!WARNING]
> Preserve the attribution, license, and corresponding source notices in [NOTICE.txt](NOTICE.txt) and the bundled license files when redistributing.
