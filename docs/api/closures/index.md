---
title: "Closures"
---

# Closures

The closure family answers "what is this function?" and changes the answer when
needed: type checks (C closure, Luau closure, executor closure, `newcclosure`
wrapper), copying and wrapping, hooking functions and metamethods, and
prototype-level hooks fed by `debug.getproto`.

Hooks are reversible. The hooking function returns the original implementation,
and `restorefunction` / `restoreproto` put it back. `isexecutorclosure` is the
reliable way to tell executor-owned functions from game ones; its aliases are
listed in the table.

## Reference

### Type checks and copies

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `checkcaller` | `checkcaller(): boolean` | True when the current thread was called by executor code rather than by the game. | existing |
| `iscclosure` | `iscclosure(f: function): boolean` | True when the function is a C closure. | existing |
| `islclosure` | `islclosure(f: function): boolean` | True when the function is a Luau closure. | existing |
| `isexecutorclosure` | `isexecutorclosure(f: function): boolean` | True when the function belongs to the executor. Aliases: `checkclosure`, `isourclosure`, `isexecutorfunction`. | existing |
| `clonefunction` | `clonefunction(f: function): function` | Copies a closure; the copy shares the original upvalues. | existing |
| `newcclosure` | `newcclosure(f: function, name: string?): function` | Wraps a Luau function as a yieldable C closure with no exposed upvalues. | existing |
| `newlclosure` | `newlclosure(f: function): function` | Wraps a function as a plain Luau closure. | existing |
| `isnewcclosure` | `isnewcclosure(f: function): boolean` | True when the function is a `newcclosure` wrapper. Aliases: `is_new_cclosure`, `iscustomcclosure`. | existing |
| `comparefunctions` | `comparefunctions(a: function, b: function): boolean` | Compares two functions for identity. Aliases: `compareclosures`, `comparefunction`. | existing |

### Hooking

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `hookfunction` | `hookfunction(target: function, replacement: function): function` | Replaces a function's implementation and returns the original to call or restore. | existing |
| `restorefunction` | `restorefunction(target: function): ()` | Removes a `hookfunction` hook; errors when the function is not hooked. | existing |
| `isfunctionhooked` | `isfunctionhooked(target: function): boolean` | True when the function currently carries a hook. | existing |
| `hookmetamethod` | `hookmetamethod(object: any, method: string, replacement: function): function` | Hooks one metamethod on an object and returns the original. Alias: `hook_meta_method`. | existing |
| `hookproto` | `hookproto(proto: ProtoProxy, hook: function): ()` | Hooks a nested prototype handle from `debug.getproto`. | existing |
| `isprotohooked` | `isprotohooked(proto: ProtoProxy): boolean` | True when that prototype is hooked. | existing |
| `restoreproto` | `restoreproto(proto: ProtoProxy): ()` | Removes a prototype hook; errors when it is not hooked. | existing |

### Bytecode and stack hiding

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `getfunctionhash` | `getfunctionhash(f: function): string` | SHA-384 hex hash of a Luau function's bytecode; rejects C closures. | existing |
| `getfunctionbytecode` | `getfunctionbytecode(f: function): string` | Returns a Luau function's bytecode; rejects C closures. | existing |
| `setstackhidden` | `setstackhidden(fnOrLevel: (function \| number), hidden: boolean): ()` | Hides a function or stack level from traces and `debug` output. Aliases: `sethiddenstack`, `set_stack_hidden`. | existing |
| `isstackhidden` | `isstackhidden(fnOrLevel: (function \| number)): boolean` | True when that function or level is hidden. Aliases: `ishiddenstack`, `is_stack_hidden`. | existing |

### Reflection

The Reflection entries moved here from their own page; the list is unchanged.

#### Properties

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `getproperties` | `getproperties(instance: Instance): {[string]: any}` | Every readable property of an instance, including hidden ones. Alias: `get_properties`. | existing |
| `gethiddenproperty` | `gethiddenproperty(instance: Instance, property: string): (any, boolean)` | Reads a hidden (non-scriptable) property and whether it was hidden. Aliases: `gethiddenprop`, `get_hidden_prop`, `get_hidden_property`. | existing |
| `sethiddenproperty` | `sethiddenproperty(instance: Instance, property: string, value: any): boolean` | Writes a hidden property and returns whether it was hidden. | existing |
| `gethiddenproperties` | `gethiddenproperties(instance: Instance): {[string]: any}` | All hidden properties of an instance. Alias: `get_hidden_properties`. | existing |
| `isscriptable` | `isscriptable(instance: Instance, property: string): boolean` | Whether a property is scriptable; an invalid property raises. Alias: `is_scriptable`. | existing |
| `setscriptable` | `setscriptable(instance: Instance, property: string, scriptable: boolean): boolean` | Sets scriptability and returns the previous value. Alias: `set_scriptable`. | existing |

#### Physics and simulation

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `isnetworkowner` | `isnetworkowner(part: BasePart): boolean` | True when this client owns the part's physics. | existing |
| `getsimulationradius` | `getsimulationradius(): (number, number)` | Returns the local player's simulation radius and maximum radius. | existing |
| `setsimulationradius` | `setsimulationradius(radius: number, maximum?: number): ()` | Sets both radii through hidden player properties. | existing |

#### Internals

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `getpcd` | `getpcd(instance: Instance): any` | Reads the instance's `PhysicalConfigData` hidden property. | existing |
| `getpcdprop` | `getpcdprop(instance: Instance): any` | Alias of `getpcd`. | existing |
| `getbspval` | `getbspval(instance: Instance, property?: string): any` | Reads a BSP property (default `PhysicalConfigData`) as a string when possible. | existing |
| `getspecialinfo` | `getspecialinfo(instance: Instance): table?` | Returns a table of special instance metadata (name, class, full name, identity). | existing |
| `iscorescript` | `iscorescript(script: Instance): boolean` | True when the script is a Roblox core script. | existing |

## Examples

### Hook and restore a function

A hook returns the original, so the wrapper can call through.

```lua
-- hookfunction returns the original implementation.
local function add(a, b) return a + b end
local original
original = hookfunction(add, function(a, b)
    return original(a, b) * 2
end)

print(add(2, 3))             -- 10
print(isfunctionhooked(add)) -- true

restorefunction(add)
print(add(2, 3))             -- 5
print(isfunctionhooked(add)) -- false
```

## Notes

`getfunctionhash` is a SHA-384 hex digest and rejects C closures, as does
`getfunctionbytecode`. `setstackhidden` / `isstackhidden` take a function or a
stack level and hide it from tracebacks and `debug` output.

## See also

- [Hook management](hooking.md)
- [Debug](../debug/index.md)
- [Metatable](../metatable/index.md)
- [Instances](../instances/index.md)
