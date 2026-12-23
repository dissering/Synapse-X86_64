# Syn

The V3 compatibility namespace: the old `syn.*` entry points mapped onto the
current executor functions. `syn.crypt` and `syn.crypto` are the same table,
documented on [Syn V3 crypto](crypt.md).

Most calls are thin aliases (`syn.request` is `request`, `syn.write_clipboard` is
`setclipboard`, ...), with `syn.secure_call`, the GUI protection pair and the
trampoline as the substantial ones.

## Reference

The V3 compatibility namespace. `syn.crypt` and `syn.crypto` are the same table
as `__synx_v3_crypt`.

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `syn.cache_replace` | `syn.cache_replace(instance: Instance, replacement: Instance): ()` | Same as `cache.replace`. | existing |
| `syn.cache_invalidate` | `syn.cache_invalidate(instance: Instance): ()` | Same as `cache.invalidate`. | existing |
| `syn.is_cached` | `syn.is_cached(instance: Instance): boolean` | Same as `cache.iscached`. | existing |
| `syn.set_thread_identity` | `syn.set_thread_identity(identity: number): boolean` | Same as `setthreadidentity`. | existing |
| `syn.get_thread_identity` | `syn.get_thread_identity(): number` | Same as `getthreadidentity`. | existing |
| `syn.write_clipboard` | `syn.write_clipboard(content: string): ()` | Same as `setclipboard`. | existing |
| `syn.queue_on_teleport` | `syn.queue_on_teleport(source: string): ()` | Same as `queue_on_teleport`. | existing |
| `syn.clear_teleport_queue` | `syn.clear_teleport_queue(): ()` | Same as `clearqueueonteleport`. | existing |
| `syn.request` | `syn.request(options: table): table` | Same as `request`. | existing |
| `syn.is_beta` | `syn.is_beta(): boolean` | Always `false` in this build. | existing |
| `syn.crypt` | `syn.crypt: table` | V3 crypto namespace; see [Syn V3 crypto](crypt.md); `syn.crypto` is the same table. | existing |
| `syn.secure_call` | `syn.secure_call(callback: function, scriptOrOptions: (Instance \| SecureCallOptions), ...: any): ...any` | Calls a function as the given script, with its environment and identity 2. | existing |
| `syn.protect_gui` | `syn.protect_gui(gui: Instance): ()` | Keeps a GUI alive and hides it from game namecalls. | existing |
| `syn.unprotect_gui` | `syn.unprotect_gui(gui: Instance): ()` | Releases a protected GUI; errors when it is not protected. | existing |
| `syn.create_secure_function` | `syn.create_secure_function(code: string): string` | Wraps source into a secure function body. | existing |
| `syn.run_secure_function` | `syn.run_secure_function(code: string): ()` | Compiles and runs secure source. Aliases: `syn.secrun`, `syn.run_secure_lua`. | existing |
| `syn.trampoline_call` | `syn.trampoline_call(target: function, callstack: {TrampolineFrame}, options: TrampolineOptions, ...: any): (boolean, ...any)` | Calls a function with a spoofed stack and thread options. Alias: `syn.trampolinecall`. | existing |
| `syn.run_on_actor` | `syn.run_on_actor(actor: Actor, source: string, ...: any): boolean` | Same as `runonactor`. | existing |
| `syn.create_comm_channel` | `syn.create_comm_channel(): (number, BindableEvent)` | Same as `createcommchannel`. | existing |
| `syn.get_comm_channel` | `syn.get_comm_channel(id: number): BindableEvent?` | Same as `getcommchannel`. | existing |

## Examples

### The V3 entry points

```lua
print(syn.is_beta()) -- false
print(syn.get_thread_identity())

syn.write_clipboard("copied through syn")
print(syn.request ~= nil) -- true
```

## See also

- [Syn V3 crypto](crypt.md)
