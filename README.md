# Synapse X (x86-64)

Windows x86-64 Synapse X release with a single `Synapse.X.exe`, built-in **Synapse v2.7** decompiler, and V3 `syn` / `syn.crypt` libraries. Requires WebView2.

## Download

[Latest release](https://github.com/dissering/Synapse-X86_64/releases/latest) — one self-contained `Synapse.X.exe` with automatic SHA-256-verified updates.

## Build

Requires Windows x64, Rust, CMake, VS 2022 C++ tools, .NET SDK, and PowerShell.

```powershell
.\tools\build-luau-0750.ps1
.\tests\run-offline-tests.ps1
Push-Location .\rust
cargo test --release -p synapse-x-executor --lib
cargo build --release -p synapse-x-executor
Pop-Location
.\build-ui.ps1 -SkipNativeBuild -RuntimeDll .\rust\target\release\synapse_x_executor.dll
```

Output: `release/Synapse X.exe`. See `BUILD.txt` and `NOTICE.txt`.
