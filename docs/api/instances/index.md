---
title: "Instances"
---

# Instances

Instance helpers that go around the normal API: a protected UI container, the
full instance cache, distinct references, callback properties, and firing
interaction events (click detectors, touches, proximity prompts).

`gethui()` is the container for UI that should survive game-side cleanup;
`getinstances()` and `getnilinstances()` expose objects the DataModel walk
misses.

## Reference

### Lists and cache

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `gethui` | `gethui(): Instance` | A hidden ScreenGui under CoreGui for protected UI. Aliases: `get_hidden_ui`, `get_hidden_gui`, `gethiddengui`, `get_hui`. | existing |
| `getinstances` | `getinstances(): {Instance}` | Every live instance, including detached ones. | existing |
| `getnilinstances` | `getnilinstances(): {Instance}` | Instances whose parent is `nil`. | existing |
| `getinstancecache` | `getinstancecache(): table` | The instance cache map. | existing |
| `getinstancesbyclass` | `getinstancesbyclass(className: string): {Instance}` | Live instances of one class. | existing |
| `getobjects` | `getobjects(asset: (string \| number)): {Instance}` | Inserts an asset and returns its children. Also `GetObjects(instance, asset)`. | existing |
| `getrendersteppedlist` | `getrendersteppedlist(): {function}` | Functions bound with `RunService:BindToRenderStep`. | existing |

### References

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `cloneref` | `cloneref(instance: Instance): Instance` | A distinct reference to the same instance. Alias: `clonereference`. | existing |
| `compareinstances` | `compareinstances(a: Instance, b: Instance): boolean` | True when both references point at the same instance. | existing |

### Callbacks and events

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `getcallbackvalue` | `getcallbackvalue(instance: Instance, property: string, returnRaw?: boolean): function?` | The callback behind a property; `nil` when there is none. Aliases: `getcallbackmember`, `get_callback_value`, `get_callback_member`. | existing |
| `setcallbackvalue` | `setcallbackvalue(instance: Instance, property: string, callback: function): ()` | Replaces a property callback. Aliases: `setcallbackmember`, `set_callback_value`, `set_callback_member`. | existing |
| `getcallbackthread` | `getcallbackthread(instance: Instance, property: string): thread?` | The thread that registered a callback. Alias: `get_callback_thread`. | existing |
| `geteventmember` | `geteventmember(instance: Instance, event: string): any` | The event member of an instance by name. Alias: `get_event_member`. | existing |

### Interaction

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `fireclickdetector` | `fireclickdetector(detector: ClickDetector, distance?: number, event?: string): ()` | Fires a ClickDetector event (`MouseClick`, `RightMouseClick`, `MouseHoverEnter`, `MouseHoverLeave`). | existing |
| `firetouchinterest` | `firetouchinterest(part: BasePart, target: Instance, toggle?: boolean): ()` | Starts (`false`/`0`) or ends (`true`/`1`) a touch between two parts. | existing |
| `fireproximityprompt` | `fireproximityprompt(prompt: ProximityPrompt, amount?: number): boolean` | Activates a ProximityPrompt. | existing |

## Examples

### Protected UI and reference identity

```lua
local gui = Instance.new("ScreenGui")
gui.Parent = gethui()

local part = Instance.new("Part")
local ref = cloneref(part)
print(compareinstances(ref, part)) -- true: same instance
print(ref ~= part) -- true: distinct reference
gui:Destroy()
```

## Notes

`getobjects` also has the `GetObjects(instance, asset)` spelling. Fire helpers
accept optional arguments: distance and event for `fireclickdetector`, amount for
`fireproximityprompt`, and a toggle for `firetouchinterest`.

## See also

- [Cache](../cache/index.md)
