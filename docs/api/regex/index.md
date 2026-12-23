---
title: "Regex"
---

# Regex

Compiled regular expressions as objects: `Regex.new(pattern)` compiles once and
the object matches or replaces many texts. Invalid patterns raise at compile
time.

`Regex:Match` returns the capture table `{Captures = {...}}` or `nil` when there
is no match; `Regex:Replace` replaces every match.

## Reference

### Regular expressions

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `Regex.new` | `Regex.new(pattern: string): Regex` | Compiles a pattern; invalid patterns raise. |
| `Regex:Match` | `regex:Match(text: string): {Captures: {string}}?` | First match and captures, or `nil`. |
| `Regex:Replace` | `regex:Replace(text: string, replacement: string): string` | Replaces every match. |
| `Regex.Escape` | `Regex.Escape(text: string): string` | Escapes a literal string for use as a pattern. |

## Examples

### Match and replace

```lua
local numbers = Regex.new("(%d+)")

local found = numbers:Match("abc 123")
print(found ~= nil, found and found.Captures[1]) -- true 123

print(numbers:Replace("a1b22", "#")) -- a#b#
print(Regex.Escape("a.b")) -- a%.b
```
