# Oth

Volt groups a secure thread-based hook layer for C functions under `oth`.
**Synapse X does not provide it in this build**: there is no `oth` table, and
none of the names below are registered.

## Reference

| Name (Volt surface) | Synapse X |
| --- | --- |
| `oth.hook` | not available |
| `oth.unhook` | not available |
| `oth.is_hook_thread` | not available |
| `oth.get_original_thread` | not available |
| `oth.get_root_callback` | not available |

There are no stubs, so indexing `oth` is a plain `attempt to index nil`. For
similar work use `hookfunction`, `newcclosure` and `hookmetamethod` from
[Closures](../closures/index.md).
