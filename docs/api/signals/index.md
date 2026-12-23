# Signals

Everything around `RBXScriptSignal`s: their connections, firing and replication,
argument introspection, hooking, and a pure-Lua `Signal` for your own events.

Each connection object exposes `Function`, `Enabled`, `ForeignState`,
`LuaConnection`, and `:Enable()` / `:Disable()`.

## Reference

### Connections and firing

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `getconnections` | `getconnections(signal: RBXScriptSignal): {Connection}` | Every connection of a signal; each entry exposes `Function`, `Enabled`, `ForeignState`, `LuaConnection` and `:Enable()`/`:Disable()`. Aliases: `getfriends`, `get_signal_cons`. | existing |
| `firesignal` | `firesignal(signal: RBXScriptSignal, ...: any): ()` | Runs every enabled connection of a signal. | existing |
| `replicatesignal` | `replicatesignal(signal: RBXScriptSignal, ...: any): ()` | Replicates a signal firing through the engine. | existing |
| `cansignalreplicate` | `cansignalreplicate(signal: RBXScriptSignal): boolean` | Whether the signal can be replicated. Alias: `can_signal_replicate`. | existing |

### Inspection

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `getsignalargumentsinfo` | `getsignalargumentsinfo(signal: RBXScriptSignal): table` | Argument types the signal carries. Alias: `get_signal_arguments_info`. | existing |
| `getsignalarguments` | `getsignalarguments(signal: RBXScriptSignal): table` | Current argument values of the signal. Alias: `get_signal_arguments`. | existing |
| `getsignalwhitelist` | `getsignalwhitelist(signal: RBXScriptSignal): table` | Signals the engine allows this signal to replicate to. | existing |

### Hooking and Signal objects

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `hooksignal` | `hooksignal(signal: RBXScriptSignal, hook: function): ()` | Interposes on every Luau connection of a signal; the hook may return `false` to skip the original. Alias: `hook_signal`. | existing |
| `restoresignal` | `restoresignal(signal: RBXScriptSignal): ()` | Undoes `hooksignal`. Alias: `restore_signal`. | existing |
| `issignalhooked` | `issignalhooked(signal: RBXScriptSignal): boolean` | True when the signal is hooked. Alias: `is_signal_hooked`. | existing |
| `Signal.new` | `Signal.new(): Signal` | A pure-Lua event with `:Connect`, `:Once`, `:Wait` and `:Fire`. | existing |

## Examples

### Inspect connections and fire a signal

A detached folder gives a signal with no game listeners, safe to fire.

```lua
-- A detached folder has no game listeners, so this is safe to fire.
local folder = Instance.new("Folder")
local signal = folder.ChildAdded
local fired = 0
signal:Connect(function() fired += 1 end)

firesignal(signal, Instance.new("Part")) -- runs every enabled connection
print(fired) -- 1

for _, connection in ipairs(getconnections(signal)) do
    print(connection.Function, connection.Enabled)
    connection:Disable()
end
firesignal(signal, Instance.new("Part"))
print(fired) -- still 1: the connection is disabled
folder:Destroy()
```

### A pure-Lua signal

```lua
local event = Signal.new()
event:Connect(function(value) print("got", value) end)
event:Fire("hello")
print(event:Wait ~= nil) -- Wait exists too
```

## Notes

`Signal` is our own event object and the equivalent of Volt's `VoltSignal`; see
[VoltSignal](../voltsignal/index.md) for the mapping.

## See also

- [Connections and hooks](connections.md)
- [VoltSignal](../voltsignal/index.md)
