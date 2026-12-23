# Hook management

A hook swaps a function's implementation while keeping the original callable.
`hookfunction` covers plain functions, `hookmetamethod` one metamethod on an
object, and `hookproto` a nested prototype handle obtained from
`debug.getproto`. Every hook has a matching restore call that errors when there
is nothing to restore.

## Reference

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `hookfunction` | `hookfunction(target: function, replacement: function): function` | Replaces a function's implementation and returns the original to call or restore. | existing |
| `restorefunction` | `restorefunction(target: function): ()` | Removes a `hookfunction` hook; errors when the function is not hooked. | existing |
| `isfunctionhooked` | `isfunctionhooked(target: function): boolean` | True when the function currently carries a hook. | existing |
| `hookmetamethod` | `hookmetamethod(object: any, method: string, replacement: function): function` | Hooks one metamethod on an object and returns the original. Alias: `hook_meta_method`. | existing |
| `hookproto` | `hookproto(proto: ProtoProxy, hook: function): ()` | Hooks a nested prototype handle from `debug.getproto`. | existing |
| `isprotohooked` | `isprotohooked(proto: ProtoProxy): boolean` | True when that prototype is hooked. | existing |
| `restoreproto` | `restoreproto(proto: ProtoProxy): ()` | Removes a prototype hook; errors when it is not hooked. | existing |
| `setstackhidden` | `setstackhidden(fnOrLevel: (function \| number), hidden: boolean): ()` | Hides a function or stack level from traces and `debug` output. Aliases: `sethiddenstack`, `set_stack_hidden`. | existing |
| `isstackhidden` | `isstackhidden(fnOrLevel: (function \| number)): boolean` | True when that function or level is hidden. Aliases: `ishiddenstack`, `is_stack_hidden`. | existing |

## Examples

### Hook a metamethod

Hook a metamethod on a table you own and always call the original.

```lua
-- Hook a metamethod on a table you own; always call the original through.
local object = setmetatable({}, {
    __index = function(_, key) return "missing: " .. key end,
})
local original
original = hookmetamethod(object, "__index", function(self, key)
    if key == "hello" then return "world" end
    return original(self, key)
end)

print(object.hello) -- world
print(object.other) -- missing: other
```

## Notes

`hookmetamethod` also answers to `hook_meta_method`. `hookproto` operates on a
`ProtoProxy`, so keep the handle from `debug.getproto` around: restoring needs
the same handle. `setstackhidden` accepts a function or a stack level.

## See also

- [Closures](index.md)
- [Protos and constants](../debug/protos.md)
