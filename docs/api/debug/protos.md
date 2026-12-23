# Protos and constants

A `ProtoProxy` is the opaque handle `debug.getproto` returns for a nested
prototype. The handle can be passed back to the bytecode-level debug functions,
and to `hookproto` in Closures, without activating the prototype.

## Reference

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `debug.getproto` | `debug.getproto(target: (function \| number \| ProtoProxy), index?: number, activated?: boolean): (ProtoProxy \| {function} \| {ProtoProxy})` | Returns nested prototypes as handles or functions; `debug.getprotos` returns all. | existing |
| `ProtoProxy` | `type` | Opaque prototype handle returned by `debug.getproto`. | existing |
| `debug.getconstant` | `debug.getconstant(target: (function \| number \| ProtoProxy), index?: number): any` | Reads one constant, or all with `debug.getconstants`. Luau closures only. | existing |
| `debug.setconstant` | `debug.setconstant(target: (function \| number \| ProtoProxy), index: number, value: any): function` | Replaces one constant. | existing |
| `debug.setinfo` | `debug.setinfo(target: (function \| number \| ProtoProxy), info: table): ()` | Replaces a function's info fields; C closures are rejected. | existing |

## Examples

### Walk a nested prototype

```lua
local function outer()
    local function inner() return 1 end
    return inner
end

local proto = debug.getproto(outer, 1)
print(type(proto)) -- a ProtoProxy handle

for index, constant in ipairs(debug.getconstants(proto)) do
    print(index, constant)
end
```

## Notes

`debug.getproto` can return handles, functions or a mix of both depending on the
`activated` argument; `debug.getprotos` returns all nested prototypes at once.
`debug.getconstant` without an index returns every constant, and
`debug.setinfo` rejects C closures.

## See also

- [Debug](index.md)
- [Hook management](../closures/hooking.md)
