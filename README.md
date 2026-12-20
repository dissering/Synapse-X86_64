# Synapse X (x86-64)

Windows x86-64 Synapse X release with a single `Synapse.X.exe`, built-in **Synapse v2.7** decompiler, V3 `syn` / `syn.crypt` libraries, and a structured script error console. Requires WebView2.

## Download

[Latest release](https://github.com/dissering/Synapse-X86_64/releases/latest) — one self-contained `Synapse.X.exe` with automatic SHA-256-verified updates.

## Requirements

- Windows 10/11 x64 with administrator rights (the executable requests elevation through UAC)
- [Microsoft Edge WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/) to run the UI
- [Rust](https://www.rust-lang.org/tools/install) 1.85+ with Cargo (and the `clippy` component)
- [Visual Studio 2022 C++ Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/) with x64 C++ tools
- [CMake](https://cmake.org/download/) 3.20+
- [.NET SDK](https://dotnet.microsoft.com/download) 6.0 or newer (builds the .NET 6 Windows UI)
- [Git](https://git-scm.com/downloads) and [PowerShell](https://learn.microsoft.com/powershell/scripting/install/installing-powershell)
- [Node.js](https://nodejs.org/) for the editor completion checks

The build scripts fetch pinned [Luau 0.750](https://github.com/luau-lang/luau/tree/0.750) and (for strict Luau checks) [luau-lsp 1.71.0](https://github.com/JohnnyMorganz/luau-lsp/releases/tag/1.71.0) automatically.

## Build

```powershell
.\tools\build-luau-0750.ps1
.\tests\run-offline-tests.ps1
.\tests\check-luau-strict.ps1
.\tests\check-theme-merge.ps1
Push-Location .\rust
cargo test --release -p synapse-x-executor --lib
cargo clippy --release -p synapse-x-executor --lib --no-deps -- -D warnings
cargo build --release -p synapse-x-executor
Pop-Location
.\build-ui.ps1 -SkipNativeBuild -RuntimeDll .\rust\target\release\synapse_x_executor.dll
```

Output: `release/Synapse X.exe`. See [BUILD.txt](BUILD.txt) and [NOTICE.txt](NOTICE.txt).
