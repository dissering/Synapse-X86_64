# Changelog

Release notes are taken from the matching `## <tag>` section below.
Sections use the public categories Added, Fixed and Removed.

## v0.4.1

### Changed
- The release is a single archive, `Synapse-X-windows-x64.zip`. Extract it and run `Synapse X.exe` with `synapse_x_executor.dll` next to it.

## v0.3.6-experimental

### Added
- Experimental: the executor's cryptographic helpers (HMAC, hex/URL coding, constant-time comparison, the v3 envelope, user/seal/sign envelopes, custom ciphers and key derivation) now run as Rust natives in `rust/crates/synapse-x-executor`; `rust/env/init.lua` keeps only argument validation and table wiring for them.


## v0.3.6

### Fixed
- Synapse X runs elevated again (requireAdministrator), so injection and native file access behave as before.

## v0.3.6

### Fixed
- Synapse X runs elevated again (requireAdministrator), so injection and native file access behave as before.
- Version constant bumped so the update checker does not prompt for an already-installed build.

## v0.3.5

### Added
- Rust port of the CLVM parser (`rust/crates/clvm-parser`) with 66 tests, including every C++ conformance script, verified by a 1,105-input differential harness with 0 mismatches.
- Release notes are generated from this changelog.

## v0.3.4

### Added
- Rust port of the CLVM lexer (`rust/crates/clvm-lexer`) with tests mirrored from the C++ conformance suite.

### Fixed
- Executor workspace moved to `%LOCALAPPDATA%\Synapse X\workspace` so it no longer shares a folder with autoexec.

## v0.3.3

### Fixed
- Options window: "Enable Synapse MCP" no longer overlaps the Client Manager button.
- The updater also compares the running executable's hash with the release asset, so a stale version constant cannot keep prompting.

### Removed
- Script Hub source dropdown and the ScriptBlox attribution label; the hub always browses the ScriptBlox catalog.

## v0.3.2

### Fixed
- The script view no longer exposes executor globals as own keys in `getfenv()`, restoring the stock Roblox table shape that protected loaders fingerprint.

## v0.3.0

### Added
- Synapse MCP server, started with `--mcp`, with tools for executing scripts and reading console output, script errors and diagnostics.
- Update download progress window with a native Windows progress bar.
- Console window that follows the Options toggle and clears on a new session.

### Fixed
- Console output is filtered by origin: only executor scripts feed the Synapse X console, game output stays in Roblox's console.
- Async callback errors are reported once with executor frames removed from the traceback.

## v0.2.9

### Fixed
- Executor yield handling across metamethods, comparisons, iteration, concatenation and debug hooks.
- Signal firing keeps a clean stack for handler dispatch.
- Myriad standards regressions and console session handling.

## v0.2.8

### Fixed
- Identity probe accepts a zeroed TLS mask instead of failing.

## v0.4.0

### Added
- Native Rust implementations for base64, LZ4, bit32 and disassembly parsing.
- Violation reader prints the full security mask, deltas and bit flips.
- Decompiler phase instrumentation for S_LATE, destruct, restructure and SSA rename.

### Changed
- Svelte + Tauri is the only UI; the WinForms project is retired.
- tools/ removed from the repository.


## v0.4.2

### Added
- Native Rust implementations for the os and console wrappers, with the executor owning its own os table.
- Volt API gap inventory and portable extension helpers.

### Fixed
- Tauri UI tab close icon, square window corners and dead Options/Script Hub buttons.
- Update checker reads the real build version and installs only SHA-256 verified releases.

### Changed
- CLVM, RobloxBridge, executor core and platform crates simplified: fewer lines and faster hot paths.
- Global theme system with image or video backgrounds, opacity, accent colors and editor themes.


## v0.4.3

### Added
- Native Rust implementations for reflection conveniences, proximity prompts and thread/closure helpers.

### Fixed
- Unused keep handles in the native misc bindings no longer fail the clippy gate.


## v0.4.4

### Added
- Native Rust implementations for event members, hidden UI, current actor, executor version and disassembly.

### Changed
- Callback tracking uses one weak table instead of two; dead proxy and drawing constants removed.


## v0.5.0

### Changed
- The executor environment is fully Rust-owned: init.lua is deleted and every wrapper, prelude stage, type definition and the saveinstance serializer are implemented in Rust.
- The vendored UniversalSynSaveInstance chunk is replaced by a native RBXLX serializer.
- CLVM is mirrored in Rust (8 crates, 386/386 conformance) and RobloxBridge is a Rust crate.


## v0.5.1

### Changed
- Repository is Lua-free and C#-free: test fixtures, theme test and Drawing source are Rust-owned.
- Releases are published locally; the GitHub Actions workflow is retired.


## v0.5.2

### Fixed
- Update checker no longer prompts for an already-installed release, and the update helper verifies both the executable and the executor DLL before restarting.
- The release folder and published source are updated with the same build as the release archive.
- Executor initialization reports a missing attachment cleanly instead of an OS file-not-found error.


## v0.5.3

### Fixed
- Secondary windows (Options, Script Hub, Console, Client Manager) open on their route and no longer appear as blank white windows.
- Options changes are saved immediately, the version title reads the running executable version, and failed window or setting actions show an error instead of failing silently.
- The executor installs metatable natives before callback tracking, so the environment prelude completes and scripts can execute.


## v0.5.4

### Added
- Synapse Decompiler v3 engine with faster, higher-fidelity Luau output.
- Offline Monaco script editor with Luau syntax highlighting and the full Synapse completion list.
- Per-surface transparency sliders for the window, title bars, panels, buttons, lists, tabs, inputs and editor.

### Fixed
- Executor environment initialization no longer faults while installing callback guards, so scripts run and the active session is detected.
- Tab close buttons stay a clean X instead of turning into a square when a tab is selected or hovered.
- Script Hub list entries stay inside their box instead of overlapping the pager and action buttons.

### Removed
- Ace editor as the default script editor.

## v0.5.5

### Added
- One UI opacity control replaces the per-surface opacity sliders and fades every window surface, control, dialog and editor together.
- Latest offsets, enums and fflags are included in the offset dumper.

### Fixed
- Executor initialization and the Instance metamethod guard no longer crash or corrupt yields after joining a game.
- Script execution recovers across server changes and reports the real session fault instead of claiming the game is still loading.

### Removed
- Internal test folders are no longer published in the repository.


## v0.5.6

### Fixed
- Instance reference cloning no longer fails with a nil runtime error, so Myriad loads and runs without the delayed game crash.
- Instance comparisons and instance scans return correct results and resume after waiting instead of hanging.


## v0.5.7

### Fixed
- Running scripts from the UI no longer crashes the game after they print output, including the Myriad loader and simple print tests.
