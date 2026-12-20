# Synapse X (x86-64)

Synapse X is a Windows x86-64 UI and Luau executor for the Elixir runtime. The repository contains the full buildable source: the Rust executor with its built-in **Synapse v2.7** Luau decompiler, the C# WinForms UI, the modified Luau environment, vendor sources and notices, build scripts, and pinned manifests.

## Download

Get the latest release from the [Releases](https://github.com/dissering/Synapse-X86_64/releases/latest) page.

The release is a single self-contained executable:

- `Synapse.X.exe` - compressed single-file Windows UI with the executor DLL and the built-in Synapse v2.7 decompiler embedded. No sidecar `Injector.dll` or separate decompiler files are needed.

The recipient system needs the Microsoft WebView2 Runtime.

## Automatic updates

On startup, Synapse X checks the latest release from `https://api.github.com/repos/dissering/Synapse-X86_64/releases/latest`. When a newer release tag is available, it asks through a standard Windows message box whether to download and install it. If accepted, it downloads the updated executable, verifies the release asset SHA-256 digest before and after replacement, then restarts through a small PowerShell helper.

## Built-in decompiler

`decompile` and `decompile_bytecode` use the built-in **Synapse v2.7** decompiler. It runs inside the executor process with dedicated worker and decompile stacks, so there is no local HTTP server, no port 3000, and no temporary executable extraction. Successful decompilation results are cached in a bounded LRU cache (64 entries / 32 MiB) and the worker pool is warmed in the background at registration.

## Syn library

The `syn` namespace covers the Synapse X and V3 library surface:

- cache and context helpers: `cache_replace`, `cache_invalidate`, `is_cached`, `get_thread_identity`, `set_thread_identity`, `is_beta`
- clipboard, teleport queue, HTTP and actor/channel bridges: `write_clipboard`, `queue_on_teleport`, `clear_teleport_queue`, `request`, `run_on_actor`, `create_comm_channel`, `get_comm_channel`
- GUI protection: `protect_gui` and `unprotect_gui` hide a protected GUI subtree from recursive `FindFirstChild`-style queries made by non-executor contexts
- context spoofing: `secure_call` calls a function with a script's environment, script association, identity and spoofed line number, with `Script` table options plus optional `Environment` and `LineNumber`
- protected code strings: `create_secure_function`, `run_secure_function`, `secrun` and `run_secure_lua` seal, verify and execute source strings
- `trampoline_call`: spoofed caller frames (`func`, `source`, `name`, `currentline`, `numparams`, `is_vararg`, `env`), thread option presets (`script`, `identity`, `env`, `thread`), and `coroutine.running`/`gettenv`/`getfenv` context restoration
- `crypt` / `crypto`: V3 namespaces `base64`, `hex`, `url`, `lz4`, `zstd`, `derive` (`key`, yielding `password`), `user` (`encrypt`, `decrypt`, `sign`, `verify`, prompting variants), `seal` and `sign` keypairs, `sign.detached`, custom ciphers/hashes/HMACs, keyed Blake2b hashing and legacy `crypt` aliases

## Performance and size

- User and internal Luau bytecode includes type information for native code generation decisions, and the executor enables the client's Luau codegen/feedback/auto-promotion/inliner FastFlags when registering them.
- Environment bytecode is compiled on a background prewarm thread when the executor DLL starts, and staged environment installation runs in one VM scheduler dispatch instead of one dispatch per stage.
- The drawing overlay window and render thread are created lazily on the first `Drawing.new` call; the drawing state and renderer keep working across session changes.
- The decompiler worker pool starts in the background and repeated decompile requests hit the bounded result cache.
- The single-file UI remains compressed and ReadyToRun with English-only resources. Disabling ReadyToRun shrinks the file by about 1 MB but was kept on for startup speed; trimming stays disabled because WinForms/WebView2 reflection and embedded resources require the full runtime.

## Offline tests and CI

`tests/` contains a pinned Luau 0.750 C++ harness and offline cases for the `syn` API, V3 crypto wiring, `trampoline_call`/`secure_call`, and stock-vs-wrapped debug fidelity (96 lines). Rust unit tests verify BLAKE2b/BLAKE2s, PBKDF2 and RSA seal/sign vectors. The GitHub Actions workflow builds Luau, runs the offline suite and Rust tests, builds the single exe, and publishes it as the only release asset when a `v*` tag is pushed.

## Source layout

- `rust/` - Rust workspace: executor, guest VM engine, native modules, modified Luau environment (`rust/env/init.lua`), vendor sources, and the embedded decompiler source under `rust/vendor/synapse-decompiler/`.
- `ui/synapse-x/` - C# UI project, including `UpdateManager.cs` for the GitHub update checker and verified auto-updater.
- `tests/` - offline Luau harness, test cases and runner.
- `.github/workflows/` - CI and tag release workflow.
- `tools/` - pinned Luau 0.750 build script.
- `build-ui.ps1` - builds and packages the single-file compressed/ReadyToRun UI release.
- `BUILD.txt` - build steps and packaging notes.
- `NOTICE.txt` - third-party attribution and modification notices.

Standalone probe tools, diagnostic scripts, crash dumps, IDA databases, build outputs, and user data are not part of this repository.

## Build

Requirements: Windows x64, Rust/Cargo, Git, CMake, Visual Studio 2022 C++ x64 tools, PowerShell, and a .NET SDK.

```powershell
.\tools\build-luau-0750.ps1
.\tests\run-offline-tests.ps1
Push-Location .\rust
cargo test --release -p synapse-x-executor --lib
cargo build --release -p synapse-x-executor
Pop-Location
.\build-ui.ps1 -SkipNativeBuild -RuntimeDll .\rust\target\release\synapse_x_executor.dll
```

The final artifact is `release/Synapse X.exe`. See `BUILD.txt` and `NOTICE.txt` before redistributing.
