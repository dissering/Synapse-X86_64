---
title: "MessageBox"
---

# MessageBox

The `MessageBox` object for styled dialogs, and the native `messagebox`
function for a plain Windows dialog. `MessageBox.new(options)` creates the
object; `:OnChoice(callback)` registers the handler, `:Show()` displays it
(yielding unless `Yield = false`) and `:Close()` delivers `"ForceClosed"`.

## Reference

### Message boxes

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `MessageBox.new` | `MessageBox.new(options?: {Title?: string, Text?: string, Icon?: string, Buttons?: table, Callback?: function, Yield?: boolean, Duration?: number}): MessageBox` | Creates a message box object. Also `MessageBox.New`. |
| `MessageBox:OnChoice` | `box:OnChoice(callback: function): ()` | Registers the choice callback. |
| `MessageBox:Show` | `box:Show(): ()` | Shows the box; yields unless `Yield = false`. |
| `MessageBox:Close` | `box:Close(): ()` | Delivers `"ForceClosed"` once. |
| `MessageBox.Icons` | `MessageBox.Icons: {Error, Question, Warning, Information}` | Icon names accepted by `Icon`. |

---

## Examples

### A message box object

```lua
local box = MessageBox.new({ Title = "Synapse X", Text = "Hello" })
box:OnChoice(function(choice) print(choice) end)
box:Show()
```

### The native dialog

```lua
local button = messagebox("Continue?", "Synapse X", 4) -- Yes/No flags
print(button)
```

## Notes

`MessageBox.Icons` lists the accepted icon names (`Error`, `Question`,
`Warning`, `Information`). The second example uses the Win32 message-box flag
values; `4` is the Yes/No button set.
