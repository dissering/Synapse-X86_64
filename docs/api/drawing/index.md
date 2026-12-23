---
title: "Drawing"
---

# Drawing

Drawing objects are the retained-mode overlay API: create one with
`Drawing.new(kind)`, set its properties, and destroy it when done. Objects start
hidden, so `Visible = true` is the last step before anything appears.

Properties are read and written on the object; `getrenderproperty` /
`setrenderproperty` reach the same fields by name. The full property list is at
the end of the reference.

## Reference

### Drawing objects

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `Drawing.new` | `Drawing.new(kind: string): DrawingObject` | Creates a drawing object (`Square`, `Rectangle`, `Line`, `Circle`, `Text`, `Image`, `Triangle`, `Quad`). | existing |
| `Drawing.Fonts` | `Drawing.Fonts: {UI: 0, System: 1, Plex: 2, Monospace: 3}` | Font ids for text drawings. | existing |
| `DrawingObject:Destroy` | `object:Destroy(): ()` | Removes the drawing. Alias: `Remove`. | existing |

### Render objects

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `isrenderobj` | `isrenderobj(object: any): boolean` | True when the value is a live drawing object. Aliases: `isrenderobject`, `is_render_obj`. | existing |
| `getrenderproperty` | `getrenderproperty(object: DrawingObject, property: string): any` | Reads a drawing property. Alias: `get_render_property`. | existing |
| `setrenderproperty` | `setrenderproperty(object: DrawingObject, property: string, value: any): ()` | Writes a drawing property. Alias: `set_render_property`. | existing |
| `cleardrawcache` | `cleardrawcache(): ()` | Removes every drawing. Alias: `clear_draw_cache`. | existing |

### Immediate mode

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `DrawingImmediate.GetPaint` | `DrawingImmediate.GetPaint(zIndex?: number): PaintHandle` | A paint handle whose `:Connect(callback)` runs each render frame; `:Disconnect(id)` and `:Clear()` manage connections. | existing |
| `DrawingImmediate` primitives | `Line(from, to, color?, thickness?)`, `Circle(position, radius, color?, thickness?, segments?)`, `FilledCircle(position, radius, color?, segments?)`, `Triangle(a, b, c, color?, filled?, thickness?)`, `FilledTriangle(a, b, c, color?)`, `Rectangle(position, size, color?, filled?, thickness?, rounding?)`, `FilledRectangle(position, size, color?, rounding?)`, `Quad(a, b, c, d, color?, filled?, thickness?)`, `FilledQuad(a, b, c, d, color?)`, `Text(position, text, color?, size?)`, `OutlinedText(position, text, color?, outlineColor?, size?)` | Immediate-mode frame primitives; callable only inside a paint callback. | existing |
| `DrawingImmediate.Fonts` | `DrawingImmediate.Fonts: {Default: 0, SansSerif: 1, Monospace: 2, UI: 3, Code: 4}` | Font ids for immediate text. | existing |

Drawing properties (read/write on the object): `Visible`, `ZIndex`,
`Transparency`, `Color`, `Position`, `Size`, `Thickness`, `Filled`, `Text`,
`TextColor`, `TextSize`, `TextBounds`, `Center`, `Outline`, `OutlineColor`,
`Font`, `From`, `To`, `Radius`, `NumSides`, `PointA`, `PointB`, `PointC`,
`PointD`, `Data`, plus the read-only `__OBJECT_EXISTS`.

## Examples

### Draw on screen

Drawing objects start hidden and must be destroyed by hand.

```lua
-- Drawing objects are hidden by default and must be destroyed by hand.
local label = Drawing.new("Text")
label.Text = "Synapse X"
label.Size = 20
label.Font = Drawing.Fonts.Monospace
label.Position = Vector2.new(20, 20)
label.Color = Color3.fromRGB(0, 200, 255)
label.Outline = true
label.OutlineColor = Color3.fromRGB(0, 0, 0)
label.Visible = true

task.wait(2) -- keep the reference alive while it is on screen
label:Destroy()
```

## Notes

`Drawing.Fonts` is the font enum for text drawings. `isrenderobj` checks that a
value is a live object, and `cleardrawcache` removes every drawing at once.
`DrawFont.Register` and `font:GetTextBounds` are not implemented by this
executor - only the numeric `DrawingImmediate.Fonts` enum exists.

## See also

- [Immediate mode](immediate.md)
