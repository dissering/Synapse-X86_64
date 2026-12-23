---
title: "Debug"
---

# Debug

The standard `debug` library is extended in place, and the added functions are
also installed as globals. The bytecode-level helpers work on Luau closures (or
a `ProtoProxy` handle from `debug.getproto`) and reject C closures; the stack
helpers work on a level or a thread.

`debug.traceback` and `debug.getcallstack` hide executor frames, so a traceback
from a script reads like the script's own stack.

## Reference

The standard `debug` library is extended in place; the global aliases below are
installed alongside it.

### Info and upvalues

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `debug.info` | `debug.info(target: (function \| number \| ProtoProxy), what: string, ...): ...` | Luau's `debug.info`, kept on the extended library. | existing |
| `debug.traceback` | `debug.traceback(message?: string, level?: number): string` | Extended traceback that hides executor frames. | existing |
| `debug.getinfo` | `debug.getinfo(target: (function \| number \| ProtoProxy)): table` | Returns the info table for a function, level or prototype. Global alias: `getinfo`. | existing |
| `debug.getupvalue` | `debug.getupvalue(target: (function \| number), index: number): any` | Reads one upvalue. Also `debug.getupvalues(target): table`. | existing |
| `debug.setupvalue` | `debug.setupvalue(target: (function \| number), index: number, value: any): ()` | Writes one upvalue. | existing |

### Constants and stack

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `debug.getconstant` | `debug.getconstant(target: (function \| number \| ProtoProxy), index?: number): any` | Reads one constant, or all with `debug.getconstants`. Luau closures only. | existing |
| `debug.setconstant` | `debug.setconstant(target: (function \| number \| ProtoProxy), index: number, value: any): function` | Replaces one constant. | existing |
| `debug.getstack` | `debug.getstack(level: number, index?: number): any` | Reads one stack slot or the whole frame; throws on C-closure frames. | existing |
| `debug.setstack` | `debug.setstack(level: number, index: number, value: any): ()` | Writes one stack slot. | existing |
| `debug.setinfo` | `debug.setinfo(target: (function \| number \| ProtoProxy), info: table): ()` | Replaces a function's info fields; C closures are rejected. | existing |

### Prototypes

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `debug.getproto` | `debug.getproto(target: (function \| number \| ProtoProxy), index?: number, activated?: boolean): (ProtoProxy \| {function} \| {ProtoProxy})` | Returns nested prototypes as handles or functions; `debug.getprotos` returns all. | existing |
| `ProtoProxy` | `type` | Opaque prototype handle returned by `debug.getproto`. | existing |

### Call stack and registry

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `debug.getcallstack` | `debug.getcallstack(offset?: number): {{source: string, line: number, currentline: number, what: string, name: string, func: function}}` | Returns the current call stack, hiding executor frames. Global alias: `getcallstack`. | existing |
| `debug.validlevel` | `debug.validlevel(level: number): boolean` | True when the level exists on the stack. Aliases: `debug.isvalidlevel`, `isvalidlevel`, `validlevel`. | existing |
| `debug.getregistry` | `debug.getregistry(): table` | Returns the Lua registry. Aliases: `getregistry`. | existing |

## Examples

### Read constants and upvalues

```lua
local function greet(name)
    local prefix = "hello, "
    return prefix .. name
end

print(#debug.getupvalues(greet)) -- 1

for index, constant in ipairs(debug.getconstants(greet)) do
    print(index, type(constant), constant)
end
```

## Notes

`debug.getinfo`, `debug.getcallstack`, `debug.getregistry` and `debug.validlevel`
are also available as `getinfo`, `getcallstack`, `getregistry` and `validlevel`.
`debug.validlevel` answers to `debug.isvalidlevel` as well.

## See also

- [Protos and constants](protos.md)
- [Hook management](../closures/hooking.md)
