# Synapse X (x86-64)

Synapse X is a Windows x86-64 UI and Luau executor for the Elixir runtime. The repository contains the full buildable source: the Rust executor with its built-in **Synapse v2.7** Luau decompiler, the C# WinForms UI, the modified Luau environment, vendor sources and notices, build scripts, and pinned manifests.

## Download

Get the latest release from the [Releases](https://github.com/dissering/Synapse-X86_64/releases/latest) page.

The release is a single self-contained executable:

- `Synapse.X.exe` - compressed single-file Windows UI with the executor DLL and the built-in Synapse v2.7 decompiler embedded. No sidecar `Injector.dll` or separate decompiler files are needed.

The recipient system needs the Microsoft WebView2 Runtime.

## Automatic updates

On startup, Synapse X checks the latest release from `https://api.github.com/repos/dissering/Synapse-X86_64/releases/latest`. When a newer release tag is available, it asks through a standard Windows message box whether to download and install it. If accepted, it downloads the updated executable, then runs a small PowerShell helper that waits for Synapse X to exit, replaces the file, and restarts the app.

## Built-in decompiler

`decompile` and `decompile_bytecode` use the built-in **Synapse v2.7** decompiler. It runs inside the executor process with dedicated worker and decompile stacks, so there is no local HTTP server, no port 3000, and no temporary executable extraction. The decompiler is fast, parallel, and always available when the executor environment is loaded.

## Syn library

The `syn` namespace covers the Synapse library surface:

- cache helpers: `cache_replace`, `cache_invalidate`, `is_cached`
- execution context: `get_thread_identity`, `set_thread_identity`, `is_beta`
- clipboard, teleport queue and HTTP: `write_clipboard`, `queue_on_teleport`, `request`
- cryptography aliases: `crypt` and `crypto`
- GUI protection: `protect_gui` and `unprotect_gui` hide a protected GUI subtree from recursive `FindFirstChild`-style queries made by non-executor contexts
- context spoofing: `secure_call` calls a function with a script's environment, script association, identity and spoofed line number, with `Script` table options plus optional `Environment` and `LineNumber`
- protected code strings: `create_secure_function`, `run_secure_function` and `secrun` seal, verify and execute source strings

## Source layout

- `rust/` - Rust workspace: executor, guest VM engine, native modules, modified Luau environment (`rust/env/init.lua`), vendor sources, and the embedded decompiler source under `rust/vendor/synapse-decompiler/`.
- `ui/synapse-x/` - C# UI project, including `UpdateManager.cs` for the GitHub update checker and auto-updater.
- `tools/` - pinned Luau 0.750 build script.
- `build-ui.ps1` - builds and packages the single-file compressed/ReadyToRun UI release.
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

The final artifact is `release/Synapse X.exe`. See `BUILD.txt` and `NOTICE.txt` before redistributing.
