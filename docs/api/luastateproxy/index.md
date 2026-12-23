# LuaStateProxy

Handles over Lua states. A proxy can run source in its state (`:Execute`), list
the Actors behind an actor state, and carries an `Event` for cross-state
messages. `LuaStateProxy.new()` covers the current state; `getluastate`,
`getgamestate` and `getactorstates` hand out proxies for other states.

Our proxy `Event` is a plain `Signal`; Volt documents a `VoltSignal` there. The
calls (`:Connect`, `:Once`, `:Wait`, `:Fire`) are the same.

## Reference

### Handles

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `LuaStateProxy.new` | `LuaStateProxy.new(): LuaStateProxy?` | A handle for the current Lua state. | existing |
| `LuaStateProxy:Execute` | `proxy:Execute(source: string, ...: any): ()` | Runs source in the proxy's state (through the actor when it is an actor state). | existing |
| `LuaStateProxy:GetActors` | `proxy:GetActors(): {Actor}` | Actors behind the state; empty for non-actor proxies. | existing |
| `LuaStateProxy.Id` | `proxy.Id: number` | Sequence id of the proxy. | existing |
| `LuaStateProxy.IsActorState` | `proxy.IsActorState: boolean` | Whether the proxy wraps an Actor. | existing |
| `LuaStateProxy.Event` | `proxy.Event: Signal` | Cross-state event (a plain `Signal`). | existing |

### State accessors

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `getluastate` | `getluastate(target?: Instance): LuaStateProxy?` | State for an Actor target, or the current state. | existing |
| `getgamestate` | `getgamestate(): LuaStateProxy` | Proxy for the game state. | existing |
| `getactorstates` | `getactorstates(): {LuaStateProxy}` | One proxy per known Actor. | existing |

## Examples

### Run code in another state

```lua
local proxy = LuaStateProxy.new()
if proxy then
    print(proxy.Id, proxy.IsActorState)
    proxy:Execute("print('from the proxy state')")
end

local game_state = getgamestate()
print(game_state.Id)
```

## Notes

`getluastate(target)` takes an Actor or a script instance; without an argument it
returns the current state. `:GetActors()` returns an empty table for a non-actor
proxy.

## See also

- [Actors](../actors/index.md)
- [Signals](../signals/index.md)
