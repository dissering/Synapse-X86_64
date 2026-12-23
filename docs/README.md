# Synapse X Documentation

The documentation for the Synapse X executor on Windows x86-64. It covers the
desktop app, the Luau functions the executor publishes, and the Synapse MCP
server.

## Where to go

| Group | Pages |
| --- | --- |
| Introduction | This page |
| Getting Started | [Using Synapse X](getting-started/index.md) |
| API Reference | [Overview](api/index.md), then one page per category (Closures, Debug, Reflection, ...) |
| MCP | [Synapse MCP](mcp/index.md), [Synapse MCP Guidance](mcp/guidance/index.md) |
| Customization | [Themes](customization/themes/index.md), [GitBook Styling](customization/gitbook/index.md) |

The API reference is the ground truth for the executor surface: it is built
from `rust/env/api.d.lua`, `rust/env/init.lua` and the native namespaces. Aliases
are listed with their function, and entries that differ from the documented
Volt/sUNC contract are marked **partial** instead of being rounded up.

## Conventions

- Code fences are Luau unless the fence says otherwise.
- `%LOCALAPPDATA%\Synapse X` is the per-user data folder referred to throughout.
- Volt is the other executor whose docs are used as a naming reference; when a
  page says "Volt documents", it is marking a difference, not claiming a feature.
