---
title: "Miscellaneous"
---

# Miscellaneous

Process and build identity, frame rate, FastFlags, clipboard, the teleport
queue, place saving, thread and global snapshots - the utilities that do not
belong to another category.

The `syn` V3 namespace mirrors several of these (`syn.write_clipboard`,
`syn.queue_on_teleport`, ...); see [Syn](../syn/index.md).

## Reference

### Executor identity

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `identifyexecutor` | `identifyexecutor(): (string, string)` | Returns `"Synapse X"` and the version. | existing |
| `getexecutorname` | `getexecutorname(): (string, string)` | Alias of `identifyexecutor`. | existing |
| `getexecutorversion` | `getexecutorversion(): string?` | The version string alone. | existing |
| `gethwid` | `gethwid(): string` | Hardware identifier of this machine. | existing |
| `get_process_identifier` | `get_process_identifier(): number` | Windows process id of the game client. | existing |

### Flags and performance

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `getfps` | `getfps(): number` | Current frame rate. | existing |
| `getfpscap` | `getfpscap(): number` | Current frame-rate cap (60 when uncapped). | existing |
| `setfpscap` | `setfpscap(fps: number): ()` | Sets the cap; `0` removes it. | existing |
| `getfflag` | `getfflag(name: string): string` | Reads a FastFlag; errors when unknown. | existing |
| `setfflag` | `setfflag(name: string, value: string): ()` | Writes a FastFlag; errors when unknown or invalid. | existing |
| `getfflagtype` | `getfflagtype(name: string): string` | The storage type of a FastFlag. | existing |

### Clipboard and dialogs

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `setclipboard` | `setclipboard(text: any): ()` | Writes the Windows clipboard. Aliases: `toclipboard`, `set_clipboard`, `to_clipboard`. | existing |
| `setrbxclipboard` | `setrbxclipboard(value: any): ()` | Alias of `setclipboard`; there is no separate Studio clipboard here. | partial |
| `getclipboard` | `getclipboard(): string` | Reads the Windows clipboard. Alias: `get_clipboard`. | existing |
| `messagebox` | `messagebox(text: any, title?: string, flags?: number): number` | Native message box; yields and returns the chosen button. | existing |

### Teleport and saving

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `queue_on_teleport` | `queue_on_teleport(source: string): ()` | Queues a script to run after the next teleport. Aliases: `queueonteleport`, `queue_teleport`, `queueteleport`. | existing |
| `clearqueueonteleport` | `clearqueueonteleport(): ()` | Clears the teleport queue. Aliases: `clear_teleport_queue`, `clearteleportqueue`. | existing |
| `saveinstance` | `saveinstance(options?: string \| Instance \| table, more_options?: table): ()` | Serializes the game (or one Instance) to RBXLX in the workspace. | partial |
| `saveplace` | `saveplace(path: string): ()` | Saves the place; forwards to `saveinstance`. | partial |

### Threads and globals

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `getthreads` | `getthreads(): {thread}` | Native thread snapshot. | existing |
| `getscriptglobals` | `getscriptglobals(): table` | Globals visible to scripts. | existing |

**partial** marks a function that is registered but whose contract differs from the documented one; the difference is stated in its description.

## Examples

### Clipboard round-trip

```lua
setclipboard("hello from Synapse X")
print(getclipboard()) -- hello from Synapse X
```

## Notes

**partial** entries: `setrbxclipboard` is an alias of `setclipboard` here, with
no separate Studio clipboard. `saveinstance` accepts a path string, an
Instance, an options table or an instance list, but only the options this
native port implements take effect; the rest are accepted and ignored.

`saveinstance` is this project's own Rust serializer
(`rust/crates/synapse-x-executor/src/native/saveinstance.rs`): it walks the
DataModel through the executor API and writes RBXLX into the workspace. Option
names are case-insensitive and keep their aliases (`FileName` -> `FilePath`,
`noscripts` -> scripts off, `timeout`, ...). The save is bounded in depth, node
count and output size, and fails closed on malformed data. It no longer bundles
UniversalSynSaveInstance; `NOTICE.txt` records the retirement.

`request` is documented with the WebSocket functions under [HTTP and WebSocket](../http-websocket/index.md).

## See also

- [HTTP and WebSocket](../http-websocket/index.md)
- [Syn](../syn/index.md)
