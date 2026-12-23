---
title: "Metatable"
---

# Metatable

Raw metatable access that ignores `__metatable` locks, read-only control for
tables, and the namecall method of the current invocation. The names are the
standard sUNC-shaped ones; the alias cluster to know is `makewriteable` /
`makewritable` and `iswriteable` / `iswritable`.

## Reference

### Raw metatables

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `getrawmetatable` | `getrawmetatable(object: any): table?` | Returns the real metatable, bypassing `__metatable` locks. | existing |
| `setrawmetatable` | `setrawmetatable(object: any, mt: table?): any` | Replaces the real metatable, temporarily unlocking read-only tables, and returns the object. | existing |

### Read-only and writable

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `isreadonly` | `isreadonly(object: table): boolean` | True when the table is frozen/read-only. | existing |
| `setreadonly` | `setreadonly(object: table, readonly: boolean): ()` | Freezes or unfreezes a table. | existing |
| `makereadonly` | `makereadonly(object: table): table` | Freezes a table and returns it. | existing |
| `makewriteable` | `makewriteable(object: table): table` | Unfreezes a table and returns it. | existing |
| `makewritable` | `makewritable(object: table): table` | Native unfreeze. Alias: `iswriteable`/`iswritable` pairs with `iswritable`. | existing |
| `iswritable` | `iswritable(object: table): boolean` | True when the table is not read-only. Alias: `iswriteable`. | existing |

### Namecall

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `getnamecallmethod` | `getnamecallmethod(): string?` | The method name of the current `__namecall` invocation. | existing |
| `setnamecallmethod` | `setnamecallmethod(method: string): ()` | Overrides the method name seen by the current namecall. | existing |

## Examples

### Freeze and unfreeze

```lua
local list = { 1, 2, 3 }
makereadonly(list)
print(isreadonly(list)) -- true

makewritable(list)
print(isreadonly(list)) -- false
print(iswritable(list)) -- true
```

## Notes

`setrawmetatable` temporarily unlocks read-only tables while it works and
returns the object. `getnamecallmethod` returns `nil` outside a `__namecall`
invocation; `setnamecallmethod` changes the name the current invocation sees.

## See also

- [Hook management](../closures/hooking.md)
