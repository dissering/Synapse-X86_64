# Input

Synthesizes keyboard and mouse input at the Windows level, and answers whether
the game window is focused. Key arguments are Windows virtual-key codes (for
example `0x41` for A).

## Reference

### Keyboard

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `keypress` | `keypress(code: number): ()` | Presses a Windows virtual-key code. Aliases: `key_press`. | existing |
| `keyrelease` | `keyrelease(code: number): ()` | Releases a key. Alias: `key_release`. | existing |
| `keyclick` | `keyclick(code: number): ()` | Presses and releases a key. Aliases: `key_click`, `keytap`, `key_tap`. | existing |

### Mouse buttons

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `mouse1press` | `mouse1press(x?: number, y?: number): ()` | Presses the left mouse button. | existing |
| `mouse1click` | `mouse1click(): ()` | Clicks the left button. | existing |
| `mouse1release` | `mouse1release(x?: number, y?: number): ()` | Releases the left button. | existing |
| `mouse2press` | `mouse2press(x?: number, y?: number): ()` | Presses the right button. | existing |
| `mouse2click` | `mouse2click(): ()` | Clicks the right button. | existing |
| `mouse2release` | `mouse2release(x?: number, y?: number): ()` | Releases the right button. | existing |

### Pointer and wheel

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `mousemoveabs` | `mousemoveabs(x: number, y: number): ()` | Moves the cursor to absolute coordinates. Alias: `mouse_move_abs`. | existing |
| `mousemoverel` | `mousemoverel(dx: number, dy: number): ()` | Moves the cursor relatively. Alias: `mouse_move_rel`. | existing |
| `mousescroll` | `mousescroll(delta: (number \| boolean), x?: number, y?: number): ()` | Scrolls the wheel; a boolean means forward/back one notch. Alias: `mouse_scroll`. | existing |

### Window state

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `isrbxactive` | `isrbxactive(): boolean` | True when the game window is focused. Alias: `isgameactive`. | existing |
| `iswindowactive` | `iswindowactive(): boolean` | Native alias of the same window-focus check; volt-gap marks the alias coverage partial. | partial |

**partial** marks a function that is registered but whose contract differs from the documented one; the difference is stated in its description.

## Examples

### Press, move and click

```lua
keypress(0x41)
task.wait(0.05)
keyrelease(0x41)

mousemoveabs(100, 200)
mouse1click()
print(isrbxactive())
```

## Notes

`iswindowactive` is a native alias of the same window-focus check as
`isrbxactive`; **partial** means the alias coverage differs from the documented
surface.
