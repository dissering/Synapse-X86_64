---
title: "Actors"
---

# Actors

Enumerate Actors and the threads they own, run source on an Actor or on a
yielded thread, and open communication channels between execution contexts.

Parallel Luau is the reason this exists: an Actor is a separate execution
context, and `runonactor` is how you get code into it.

## Reference

### Discovery

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `getactors` | `getactors(): {Actor}` | Every Actor in the DataModel. | existing |
| `getcurrentactor` | `getcurrentactor(): Actor?` | The Actor of the running thread. Alias: `get_current_actor`. | existing |
| `getactorfromthread` | `getactorfromthread(thread: thread): Actor?` | The Actor that owns a thread. | existing |
| `getactorthreads` | `getactorthreads(): {thread}` | Threads started by actor jobs. | existing |
| `getdeletedactors` | `getdeletedactors(): {Actor}` | Actors destroyed since the last query. Alias: `get_deleted_actors`. | existing |

### Execution

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `runonactor` | `runonactor(actor: Actor, source: string, ...: any): boolean` | Runs source on an Actor with serialized arguments. Aliases: `run_on_actor`. | existing |
| `runonthread` | `runonthread(thread: thread, source: string, ...: any): ()` | Runs source on a yielded thread in this VM (up to 64 arguments). Alias: `run_on_thread`. | existing |

### Communication

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `createcommchannel` | `createcommchannel(): (number, BindableEvent)` | Creates a cross-context communication channel. Aliases: `create_comm_channel`. | existing |
| `getcommchannel` | `getcommchannel(id: number): BindableEvent?` | Looks up a channel by id. Aliases: `get_comm_channel`. | existing |

## Examples

### Talk to an actor

```lua
for _, actor in ipairs(getactors()) do
    runonactor(actor, "print('hello from an actor')")
end

local id, channel = createcommchannel()
channel.Event:Connect(function(message) print(id, message) end)
channel:Fire("hello from the main state")
print(getcommchannel(id) ~= nil) -- true
```

## Notes

Actor state events (`on_actor_added`, `on_actor_state_created`) are not
implemented by this executor. `getdeletedactors` returns Actors destroyed since
the previous call.

## See also

- [Actor communication](communication.md)
- [LuaStateProxy](../luastateproxy/index.md)
