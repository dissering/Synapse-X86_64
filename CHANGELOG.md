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

