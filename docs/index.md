---
title: "Synapse X Documentation"
---

# Synapse X Documentation

The documentation for the Synapse X executor on Windows x86-64. It covers the
desktop app, the Luau functions the executor publishes, and the Synapse MCP
server.

## Where to go

| Group | Pages |
| --- | --- |
| Introduction | This page |
| Getting Started | [Using Synapse X](getting-started/index.md) |
| API Reference | [Overview](api/index.md), then one page per category (Closures, Debug, ...) |
| MCP | [Synapse MCP](mcp/index.md), [Synapse MCP Guidance](mcp/guidance/index.md) |
| Customization | [Themes](customization/themes/index.md) |

The API reference is the ground truth for the executor surface: it is built
from the Rust-owned type definitions in
`rust/crates/synapse-x-type-definitions/src/lib.rs` and the native namespaces.
Tooling materializes the `.d.lua` files under `.build/generated-definitions/`.
Aliases
are listed with their function, and entries that differ from the sUNC contract
are marked **partial** instead of being rounded up.

## Conventions

- Code fences are Luau unless the fence says otherwise.
- `%LOCALAPPDATA%\Synapse X` is the per-user data folder referred to throughout.
- A **partial** marker means the function is registered but its contract differs
  from the sUNC one; the description states the difference.
