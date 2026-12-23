# Synapse X (x86-64)

Windows x86-64 Synapse X: a Rust executor with a modified Luau environment and the V3 `syn` / `syn.crypt` libraries, the built-in Synapse v2.7 Luau decompiler, and a Svelte 5 + Tauri 2 desktop UI rendered in WebView2. The UI lives in `ui-tauri`; it is the only UI.

## Download

The release is one archive, [`Synapse-X-windows-x64.zip`](https://github.com/dissering/Synapse-X86_64/releases/latest). Extract it and run `Synapse X.exe`; keep `synapse_x_executor.dll` in the same folder, since the UI loads it from beside the executable.

> [!CAUTION]
> Use at your own risk. This project is not affiliated with Roblox Corporation, and third-party executors may violate Roblox's Terms of Use and lead to account action. Before redistributing, read [NOTICE.txt](NOTICE.txt) and the bundled AGPL/MIT license texts.

## Quick start

1. Extract `Synapse-X-windows-x64.zip` to a folder you can write to, keeping `Synapse X.exe` and `synapse_x_executor.dll` together.
2. Start the Elixir game client, then run `Synapse X.exe`.
3. In the editor click **Attach**, paste your script, and click **Execute**. Output appears in the console.

## Documentation

| Group | Pages |
| --- | --- |
| Introduction | [README.md](docs/README.md) |
| Getting Started | [Using Synapse X](docs/getting-started/index.md) |
| API Reference | [Overview](docs/api/index.md), then one page per category starting at [Closures](docs/api/closures/index.md) |
| MCP | [Synapse MCP](docs/mcp/index.md), [Synapse MCP guidance](docs/mcp/guidance/index.md) |
| Customization | [Themes](docs/customization/themes/index.md), [GitBook styling](docs/customization/gitbook/index.md) |

## Notices

See [NOTICE.txt](NOTICE.txt) for attribution and license terms before redistributing. Preserve the notices and bundled license files when you do.
