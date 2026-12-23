---
title: "Console"
---

# Console

The executor's own console window, separate from Roblox's developer console. It
can be created, shown, hidden, titled and printed to, and it accepts
`@@COLOR@@` tokens in printed lines.

Every `rconsole*` function has a `console*` alias; the table lists them per row.

## Reference

### Lifecycle

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `rconsolecreate` | `rconsolecreate(): ()` | Creates the console window. Alias: `consolecreate`. | existing |
| `rconsoledestroy` | `rconsoledestroy(): ()` | Destroys the console window. Alias: `consoledestroy`. | existing |
| `rconsoleshow` | `rconsoleshow(): ()` | Shows the console. | existing |
| `rconsolehide` | `rconsolehide(): ()` | Hides the console. | existing |
| `rconsolehidden` | `rconsolehidden(): ()` | Hides the console; returns nothing rather than a visibility boolean. | partial |
| `rconsoletoggle` | `rconsoletoggle(): ()` | Toggles visibility. | existing |
| `rconsoletop` | `rconsoletop(top?: boolean): ()` | Keeps the console always-on-top. | existing |

### Output

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `rconsoleprint` | `rconsoleprint(data: any): ()` | Prints a line; supports `@@COLOR@@` tokens. Alias: `consoleprint`. | existing |
| `rconsoleinfo` | `rconsoleinfo(data: any): ()` | Prints an info line. Aliases: `consoleinfo`, `consolesinfo`, `rconsole_info`. | existing |
| `rconsolewarn` | `rconsolewarn(data: any): ()` | Prints a warning line. Aliases: `consolewarn`, `rconsole_warn`. | existing |
| `rconsoleerr` | `rconsoleerr(data: any): ()` | Prints an error line. Aliases: `consoleerr`, `consoleerror`, `rconsole_err`, `rconsole_error`, `rconsoleerror`. | existing |
| `rconsolesettitle` | `rconsolesettitle(title: string): ()` | Sets the console title. Aliases: `rconsolename`, `consolesettitle`. | existing |
| `rconsoleclear` | `rconsoleclear(): ()` | Clears console text. Alias: `consoleclear`. | existing |

### Input

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `rconsoleinput` | `rconsoleinput(): string` | Reads a line; yields until Enter and returns `""` when closed. Alias: `consoleinput`. | existing |

**partial** marks a function that is registered but whose contract differs from the documented one; the difference is stated in its description.

## Examples

### Print a few lines

```lua
rconsolecreate()
rconsolesettitle("Synapse X example")
rconsoleprint("hello from the console")
rconsoleinfo("an info line")
rconsolewarn("a warning line")
rconsoleerr("an error line")
```

## Notes

`rconsolehidden` is **partial**: here it hides the console and returns nothing,
where the documented form is a boolean query.

## See also

- [Getting started](../../getting-started/console.md)
