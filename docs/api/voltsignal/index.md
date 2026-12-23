# VoltSignal

`VoltSignal` is Volt's own signal object. **Synapse X does not register a
`VoltSignal` global in this build.**

Our equivalent is `Signal`, documented under [Signals](../signals/index.md):
`Signal.new()` returns an event with `:Connect`, `:Once`, `:Wait` and `:Fire`.
Cross-state `LuaStateProxy.Event` values are plain `Signal`s too.

A script written for Volt that calls `VoltSignal.new()` fails here. Port it to
`Signal.new()` and keep the same connect/fire calls.

## Reference

This build registers no `VoltSignal` names, so there is no function list for
this category. The signal surface that does exist is
[Signals](../signals/index.md): `Signal.new()` plus the `getconnections` family.
