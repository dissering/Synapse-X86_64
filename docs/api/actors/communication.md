# Actor communication

Two ways in and out of another context: run source there, or pass messages over
a channel. `runonactor` serializes its arguments; `runonthread` runs on a
yielded thread in this VM (up to 64 arguments). Channels are `(id,
BindableEvent)` pairs that either side can look up by id.

## Reference

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `runonactor` | `runonactor(actor: Actor, source: string, ...: any): boolean` | Runs source on an Actor with serialized arguments. Aliases: `run_on_actor`. | existing |
| `runonthread` | `runonthread(thread: thread, source: string, ...: any): ()` | Runs source on a yielded thread in this VM (up to 64 arguments). Alias: `run_on_thread`. | existing |
| `createcommchannel` | `createcommchannel(): (number, BindableEvent)` | Creates a cross-context communication channel. Aliases: `create_comm_channel`. | existing |
| `getcommchannel` | `getcommchannel(id: number): BindableEvent?` | Looks up a channel by id. Aliases: `get_comm_channel`. | existing |

## Examples

### One channel, two ends

```lua
local id, channel = createcommchannel()

channel.Event:Connect(function(message)
    print("received", message)
end)

channel:Fire("ping")
local other = getcommchannel(id)
if other then other:Fire("pong") end
```

## Notes

`createcommchannel` / `getcommchannel` are also spelled `create_comm_channel` /
`get_comm_channel`, and `syn.create_comm_channel` / `syn.get_comm_channel`.

## See also

- [Actors](index.md)
