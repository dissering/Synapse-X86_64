# Reflection

Reflection reads and writes what the normal Instance API hides: non-scriptable
properties, scriptability itself, physics ownership and simulation radius,
BSP and physical-config metadata, and whether a script is a Roblox core script.

`getproperties` / `gethiddenproperties` return tables rather than single values,
so they are the quick way to survey an object before reading one property.

## Reference

### Properties

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `getproperties` | `getproperties(instance: Instance): {[string]: any}` | Every readable property of an instance, including hidden ones. Alias: `get_properties`. | existing |
| `gethiddenproperty` | `gethiddenproperty(instance: Instance, property: string): (any, boolean)` | Reads a hidden (non-scriptable) property and whether it was hidden. Aliases: `gethiddenprop`, `get_hidden_prop`, `get_hidden_property`. | existing |
| `sethiddenproperty` | `sethiddenproperty(instance: Instance, property: string, value: any): boolean` | Writes a hidden property and returns whether it was hidden. | existing |
| `gethiddenproperties` | `gethiddenproperties(instance: Instance): {[string]: any}` | All hidden properties of an instance. Alias: `get_hidden_properties`. | existing |
| `isscriptable` | `isscriptable(instance: Instance, property: string): boolean` | Whether a property is scriptable; an invalid property raises. Alias: `is_scriptable`. | existing |
| `setscriptable` | `setscriptable(instance: Instance, property: string, scriptable: boolean): boolean` | Sets scriptability and returns the previous value. Alias: `set_scriptable`. | existing |

### Physics and simulation

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `isnetworkowner` | `isnetworkowner(part: BasePart): boolean` | True when this client owns the part's physics. | existing |
| `getsimulationradius` | `getsimulationradius(): (number, number)` | Returns the local player's simulation radius and maximum radius. | existing |
| `setsimulationradius` | `setsimulationradius(radius: number, maximum?: number): ()` | Sets both radii through hidden player properties. | existing |

### Internals

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `getpcd` | `getpcd(instance: Instance): any` | Reads the instance's `PhysicalConfigData` hidden property. | existing |
| `getpcdprop` | `getpcdprop(instance: Instance): any` | Alias of `getpcd`. | existing |
| `getbspval` | `getbspval(instance: Instance, property?: string): any` | Reads a BSP property (default `PhysicalConfigData`) as a string when possible. | existing |
| `getspecialinfo` | `getspecialinfo(instance: Instance): table?` | Returns a table of special instance metadata (name, class, full name, identity). | existing |
| `iscorescript` | `iscorescript(script: Instance): boolean` | True when the script is a Roblox core script. | existing |

## Examples

### Flip scriptability

```lua
local part = Instance.new("Part")

print(isscriptable(part, "Anchored")) -- true
local previous = setscriptable(part, "Anchored", false)
print(previous, isscriptable(part, "Anchored")) -- true false
setscriptable(part, "Anchored", true)
```

## Notes

`isscriptable` raises for an invalid property, and `setscriptable` returns the
previous value. `getsimulationradius` / `setsimulationradius` need a local player
and `isnetworkowner` needs a part that is being simulated.

## See also

- [Instances](../instances/index.md)
