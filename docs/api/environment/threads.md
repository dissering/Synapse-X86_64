# Threads and identity

Every thread in the process can be listed, and its identity level read or
changed. Identity controls what the Roblox API allows a thread to do; only
level 1 is excluded from `setthreadidentity` (0-8 are accepted, and invalid
values return `false`).

`isparallel` reports whether the running thread belongs to an Actor's parallel
execution context.

## Reference

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `gettenv` | `gettenv(thread?: thread): {[string]: any}` | Environment of a thread, or of the running thread. | existing |
| `getallthreads` | `getallthreads(): {thread}` | Every thread in the process. Alias: `get_all_threads`. | existing |
| `isexecutorthread` | `isexecutorthread(thread?: thread): boolean` | True when the thread's environment is the executor's. | existing |
| `getthreadidentity` | `getthreadidentity(): number` | Current thread identity level. Aliases: `getidentity`, `getthreadcontext`. | existing |
| `setthreadidentity` | `setthreadidentity(identity: number): boolean` | Sets the identity level (0-8, not 1); false for invalid values. Aliases: `setidentity`, `setthreadcontext`. | existing |
| `isparallel` | `isparallel(): boolean` | True when running in a parallel (Actor) context. Aliases: `is_parallel`, `checkparallel`. | existing |

## Examples

### Raise identity for one block

```lua
local previous = getthreadidentity()
setthreadidentity(2)
print(getthreadidentity()) -- 2
setthreadidentity(previous)
```

## Notes

Threads from another Lua state have no environment here, so `gettenv` can return
`nil`. `isexecutorthread` checks the thread's environment rather than its
identity.

## See also

- [Environment](index.md)
- [Actors](../actors/index.md)
