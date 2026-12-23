---
title: "Cache"
---

# Cache

The reference cache behind `cloneref`. Three operations: ask whether an instance
is cached, drop it, or point the cached entry at a replacement.

The same operations are mirrored on the V3 namespace as `syn.is_cached`,
`syn.cache_invalidate` and `syn.cache_replace`.

## Reference

### Reference cache

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `cache.iscached` | `cache.iscached(instance: Instance): boolean` | True when the instance is in the reference cache. | existing |
| `cache.invalidate` | `cache.invalidate(instance: Instance): ()` | Drops the instance (and aliases of it) from the cache. | existing |
| `cache.replace` | `cache.replace(instance: Instance, replacement: Instance): ()` | Points the cached entry at another instance. | existing |

## Examples

### Work with the cache

```lua
local part = Instance.new("Part")
part.Parent = workspace

if cache.iscached(part) then
    cache.invalidate(part)
end

part:Destroy()
```

## See also

- [Instances](../instances/index.md)
- [Syn](../syn/index.md)
