# API Reference

The executor surface, grouped the way this site's sidebar is grouped. Every name
here is registered by this build: the declarations in `rust/env/api.d.lua`, the
bindings `rust/env/init.lua` publishes, and the native namespaces under
`rust/crates/synapse-x-executor/src/native/`. If a name is not in those files it
is not in this reference.

## How to read an entry

Signatures use Luau type notation. `?` marks an optional argument or a value
that can be `nil`. Methods are written `object:Method(...)`. Aliases are listed in
the description instead of as separate rows.

The status column follows the comparison in `.build/tmp/volt-gap.md`:

- **existing** - registered under the documented name with an equivalent contract.
- **partial** - registered, but a documented name, argument, return or error
  behaviour differs; the description says how.

Volt categories with no implementation here are still present as pages, marked
as unavailable: [oth](oth/index.md), [VoltSignal](voltsignal/index.md) and
[Net](net/index.md).

### Scripting

| Group | What it covers |
| --- | --- |
| [Closures](closures/index.md) | Function type checks, copying, wrapping and hooking. |
| [Debug](debug/index.md) | Constants, upvalues, protos and stack access. |
| [Reflection](reflection/index.md) | Hidden properties, scriptability and physics ownership. |
| [Metatable](metatable/index.md) | Raw metatables, read-only control and namecall methods. |
| [Environment](environment/index.md) | Globals, thread environments, identity and GC access. |
| [Bit](bit/index.md) | The 32-bit bitwise library. |
| [Scripts](scripts/index.md) | Script discovery, bytecode, environments and compilation. |
| [LuaStateProxy](luastateproxy/index.md) | Handles over Lua states and cross-state events. |
| [oth](oth/index.md) | Volt's C-function hook layer: not available here. |

### Instances & Events

| Group | What it covers |
| --- | --- |
| [Instances](instances/index.md) | Instance helpers, references, callbacks and fired events. |
| [Cache](cache/index.md) | The reference cache behind cloneref. |
| [Signals](signals/index.md) | Connections, firing, introspection and the Signal object. |
| [VoltSignal](voltsignal/index.md) | Volt's signal object: not available here. |
| [Actors](actors/index.md) | Actors, parallel threads and cross-context channels. |

### System

| Group | What it covers |
| --- | --- |
| [Filesystem](filesystem/index.md) | Files, folders, dialogs and directory watching. |
| [Input](input/index.md) | Synthetic keyboard and mouse input. |
| [Console](console/index.md) | The executor's console window. |
| [Crypt](crypt/index.md) | Hashing, HMAC, randomness and AES. |
| [Encoding](encoding/index.md) | Base64, LZ4 and Zstandard. |
| [Miscellaneous](miscellaneous/index.md) | Identity, FPS, FastFlags, clipboard and place saving. |
| [Memory](memory/index.md) | The native memory namespace. |
| [Syn](syn/index.md) | The V3 compatibility namespace. |
| [Synx](synx/index.md) | Native functions by name. |
| [Regex](regex/index.md) | Compiled regular expressions. |
| [MessageBox](messagebox/index.md) | Styled dialogs and the native message box. |

### Graphics & Network

| Group | What it covers |
| --- | --- |
| [Drawing](drawing/index.md) | Retained drawing objects and immediate-mode paint. |
| [HTTP and WebSocket](http-websocket/index.md) | Requests and client sockets. |
| [Net](net/index.md) | Volt's packet namespace: not available here. |
