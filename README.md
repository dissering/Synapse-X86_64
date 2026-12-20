# Synapse X (x86-64)

Synapse X is a Windows x86-64 UI and Luau executor for the Elixir runtime. The repository contains the full buildable source: the Rust executor, the C# WinForms UI, the modified Luau environment, vendor sources and notices, build scripts, and the pinned Tovek runtime inputs.

## Download

Get the latest release from the [Releases](https://github.com/dissering/Synapse-X86_64/releases/latest) page.

Release assets:

- `Synapse.X.exe` - single-file Windows UI with the executor DLL embedded; no sidecar `Injector.dll` is needed. (The local build script names it `Synapse X.exe`.)
- `web-server.exe`, `luau-lifter.exe`, `LICENSE.txt` - Tovek runtime files. Put these in a `tovek` folder next to `Synapse X.exe`.

The recipient system needs the Microsoft WebView2 Runtime.

## Automatic updates

On startup, Synapse X checks the latest release from `https://api.github.com/repos/dissering/Synapse-X86_64/releases/latest`. When a newer release tag is available, it asks through a standard Windows message box whether to download and install it. If accepted, it downloads the updated executable and any Tovek assets, then runs a small PowerShell helper that waits for Synapse X to exit, replaces the files, and restarts the app.

## Source layout

- `rust/` - Rust workspace: executor, guest VM engine, native modules, modified Luau environment (`rust/env/init.lua`), vendor sources, and the injector helper.
- `ui/synapse-x/` - C# UI project, including `UpdateManager.cs` for the GitHub update checker and auto-updater.
- `tools/` - pinned Luau 0.750 build script and required Tovek runtime inputs.
- `build-ui.ps1` - builds and packages the single-file UI release.
- `BUILD.txt` - build steps and packaging notes.
- `NOTICE.txt` - third-party attribution and modification notices.

Standalone tests, probe tools, diagnostic scripts, crash dumps, IDA databases, build outputs, and user data are not part of this repository.

## Build

Requirements: Windows x64, Rust/Cargo, Git, CMake, Visual Studio 2022 C++ x64 tools, PowerShell, and a .NET SDK.

```powershell
.\tools\build-luau-0750.ps1
Push-Location .\rust
cargo build --release -p synapse-x-executor
Pop-Location
.\build-ui.ps1 -SkipNativeBuild -RuntimeDll .\rust\target\release\synapse_x_executor.dll
```

The final files are `release/Synapse X.exe` and `release/tovek/`. See `BUILD.txt` and `NOTICE.txt` before redistributing.
