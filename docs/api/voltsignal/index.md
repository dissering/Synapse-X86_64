# VoltSignal

`VoltSignal` is Volt's own signal object. **Synapse X does not register a
`VoltSignal` global in this build.**

Our equivalent is `Signal`, documented under [Signals](../signals/index.md):
`Signal.new()` returns an event with `:Connect`, `:Once`, `:Wait` and `:Fire`.
Cross-state `LuaStateProxy.Event` values are plain `Signal`s too.

A script written for Volt that calls `VoltSignal.new()` fails here. Port it to
`Signal.new()` and keep the same connect/fire calls.
