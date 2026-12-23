# Immediate mode

`DrawingImmediate` draws without retained objects: `GetPaint` returns a paint
handle, `:Connect(callback)` runs the callback every render frame, and the
primitives draw during that callback only. `:Disconnect(connection)` and
`:Clear()` manage the connections.

The paint callback is where all immediate drawing must happen; calling a
primitive outside it raises.

## Reference

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `DrawingImmediate.GetPaint` | `DrawingImmediate.GetPaint(zIndex?: number): PaintHandle` | A paint handle whose `:Connect(callback)` runs each render frame; `:Disconnect(id)` and `:Clear()` manage connections. | existing |
| `DrawingImmediate` primitives | `Line(from, to, color?, thickness?)`, `Circle(position, radius, color?, thickness?, segments?)`, `FilledCircle(position, radius, color?, segments?)`, `Triangle(a, b, c, color?, filled?, thickness?)`, `FilledTriangle(a, b, c, color?)`, `Rectangle(position, size, color?, filled?, thickness?, rounding?)`, `FilledRectangle(position, size, color?, rounding?)`, `Quad(a, b, c, d, color?, filled?, thickness?)`, `FilledQuad(a, b, c, d, color?)`, `Text(position, text, color?, size?)`, `OutlinedText(position, text, color?, outlineColor?, size?)` | Immediate-mode frame primitives; callable only inside a paint callback. | existing |
| `DrawingImmediate.Fonts` | `DrawingImmediate.Fonts: {Default: 0, SansSerif: 1, Monospace: 2, UI: 3, Code: 4}` | Font ids for immediate text. | existing |

## Examples

### A paint loop

```lua
local paint = DrawingImmediate.GetPaint()

local connection = paint:Connect(function()
    DrawingImmediate.FilledCircle(
        Vector2.new(100, 100), 24, Color3.fromRGB(0, 200, 255))
    DrawingImmediate.Text(
        Vector2.new(80, 140), "hello", Color3.new(1, 1, 1), 16)
end)

task.wait(3)
connection:Disconnect()
```

## Notes

`DrawingImmediate.Fonts` is `{Default, SansSerif, Monospace, UI, Code}`. All
primitives accept an optional colour and thickness where their signature shows
one; segments and rounding are optional too.

## See also

- [Drawing](index.md)
