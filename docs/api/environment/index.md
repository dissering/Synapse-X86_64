---
title: "Environment"
---

# Environment

The environments this executor can see: its own globals (`getgenv`), the game's
(`getrenv`), the registry, per-thread environments and identities, and a walk
over the garbage collector.

`getgenv` is the shared table for every script in the session. Keep state that
must survive GC there, along with references to connections and drawing objects.

## Reference

### Environments

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `getgenv` | `getgenv(): {[string]: any}` | The executor's global environment. | existing |
| `getrenv` | `getrenv(): {[string]: any}` | The game's global environment. | existing |
| `getreg` | `getreg(): {[string]: any}` | The Lua registry. | existing |
| `gettenv` | `gettenv(thread?: thread): {[string]: any}` | Environment of a thread, or of the running thread. | existing |

### Garbage collection and threads

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `getgc` | `getgc(includeTables?: boolean): {any}` | Live GC objects; tables are included only when asked. | existing |
| `filtergc` | `filtergc(kind: string, options: table, returnOne?: boolean): any` | Walks the GC filtering by type and fields (`table`, `function`, `thread`, `userdata`). | existing |
| `getallthreads` | `getallthreads(): {thread}` | Every thread in the process. Alias: `get_all_threads`. | existing |
| `isexecutorthread` | `isexecutorthread(thread?: thread): boolean` | True when the thread's environment is the executor's. | existing |
| `isparallel` | `isparallel(): boolean` | True when running in a parallel (Actor) context. Aliases: `is_parallel`, `checkparallel`. | existing |

### Identity

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `getthreadidentity` | `getthreadidentity(): number` | Current thread identity level. Aliases: `getidentity`, `getthreadcontext`. | existing |
| `setthreadidentity` | `setthreadidentity(identity: number): boolean` | Sets the identity level (0-8, not 1); false for invalid values. Aliases: `setidentity`, `setthreadcontext`. | existing |

## Examples

### Persist state with getgenv

`getgenv()` is shared by every script in the session.

```lua
-- getgenv is shared by every script in this executor session.
local state = getgenv().ExampleState
if not state then
    state = { runs = 0 }
    getgenv().ExampleState = state
end
state.runs += 1
print(state.runs) -- 1 on the first run, 2 on the next

-- Anything that must survive GC goes here too.
local connection = game:GetService("RunService").Heartbeat:Connect(function() end)
getgenv().ExampleConnection = connection
getgenv().ExampleConnection:Disconnect()
```

## Notes

`getgc(true)` includes tables; without the argument only GC objects such as
functions, threads and userdata are returned. `filtergc` walks the same set with
a type and field filter. `gettenv` returns `nil` when the thread belongs to
another state.

## See also

- [Threads and identity](threads.md)
- [LuaStateProxy](../luastateproxy/index.md)
