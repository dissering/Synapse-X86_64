---
title: "Synx (deprecated)"
---

# Synx (deprecated)

Deprecated alias for the `syn` namespace: use `syn.native(name, ...)` and
`syn.has(name)` instead. The compatibility table is kept for older scripts.

`synx.NATIVES` lists what this build can resolve. An unresolved name raises
`not supported by this executor: <name>` rather than returning silently.

The namespace also mirrors the debug helpers (`getupvalue`, `getconstants`,
`getproto`, `getstack`, `setstack`, `getinfo`, ...).

## Reference

### Native lookup

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `synx.NATIVES` | `synx.NATIVES: {string}` | Names of the native functions this build can resolve. | existing |
| `synx.native` | `synx.native(name: string, ...: any): ...any` | Calls a native by name; raises `not supported by this executor: <name>` when unavailable. | existing |
| `synx.has` | `synx.has(name: string): boolean` | True when a native name resolves. | existing |

`synx` also mirrors the debug helpers (`getupvalue`, `getupvalues`, `setupvalue`,
`getconstant`, `getconstants`, `setconstant`, `getproto`, `getprotos`, `getstack`,
`setstack`, `getinfo`).

## Examples

### Check before you call

```lua
print(#synx.NATIVES)

for _, name in ipairs(synx.NATIVES) do
    if synx.has(name) then
        print(name)
    end
end
```
