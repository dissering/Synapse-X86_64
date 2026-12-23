# Connections and hooks

Inspect what is connected to a signal, run or replicate it, and interpose on its
Luau connections. `firesignal` runs every enabled connection; `replicatesignal`
goes through the engine instead. `hooksignal` wraps each Luau connection and
`restoresignal` removes the wrapper.

## Reference

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `getconnections` | `getconnections(signal: RBXScriptSignal): {Connection}` | Every connection of a signal; each entry exposes `Function`, `Enabled`, `ForeignState`, `LuaConnection` and `:Enable()`/`:Disable()`. Aliases: `getfriends`, `get_signal_cons`. | existing |
| `firesignal` | `firesignal(signal: RBXScriptSignal, ...: any): ()` | Runs every enabled connection of a signal. | existing |
| `replicatesignal` | `replicatesignal(signal: RBXScriptSignal, ...: any): ()` | Replicates a signal firing through the engine. | existing |
| `cansignalreplicate` | `cansignalreplicate(signal: RBXScriptSignal): boolean` | Whether the signal can be replicated. Alias: `can_signal_replicate`. | existing |
| `getsignalargumentsinfo` | `getsignalargumentsinfo(signal: RBXScriptSignal): table` | Argument types the signal carries. Alias: `get_signal_arguments_info`. | existing |
| `getsignalarguments` | `getsignalarguments(signal: RBXScriptSignal): table` | Current argument values of the signal. Alias: `get_signal_arguments`. | existing |
| `getsignalwhitelist` | `getsignalwhitelist(signal: RBXScriptSignal): table` | Signals the engine allows this signal to replicate to. | existing |
| `hooksignal` | `hooksignal(signal: RBXScriptSignal, hook: function): ()` | Interposes on every Luau connection of a signal; the hook may return `false` to skip the original. Alias: `hook_signal`. | existing |
| `restoresignal` | `restoresignal(signal: RBXScriptSignal): ()` | Undoes `hooksignal`. Alias: `restore_signal`. | existing |
| `issignalhooked` | `issignalhooked(signal: RBXScriptSignal): boolean` | True when the signal is hooked. Alias: `is_signal_hooked`. | existing |

## Examples

### Hook one signal

```lua
local folder = Instance.new("Folder")
local signal = folder.ChildAdded
signal:Connect(function(child) print("original", child.Name) end)

hooksignal(signal, function(child)
    print("hooked", child.Name)
    return false -- skip the original connection
end)

Instance.new("Part").Parent = folder
print(issignalhooked(signal)) -- true
restoresignal(signal)
folder:Destroy()
```

## Notes

`getsignalargumentsinfo` describes the argument types; `getsignalarguments`
returns the values of the current firing. `getsignalwhitelist` is the set of
signals the engine allows this one to replicate to.

## See also

- [Signals](index.md)
