---
title: "Memory"
---

# Memory

The native `memory` namespace, also reachable as `mem`. Addresses passed in
must belong to the game module or to an allocation this library made.

## Reference

The native `memory` namespace; `mem` is the same table. All addresses and sizes
are numbers, and functions return `nil`/`false` instead of raising on bad input.

### Reading and writing

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `memory.read` | `memory.read(address: number, kind: string): number?` | Reads a typed value (integer/float kinds by name). | existing |
| `memory.write` | `memory.write(address: number, value: number, kind: string): boolean` | Writes a typed value. | existing |
| `memory.readstring` | `memory.readstring(address: number, length: number): string?` | Reads a NUL-terminated or length-bounded string. | existing |
| `memory.writestring` | `memory.writestring(address: number, text: string): boolean` | Writes a string. | existing |
| `memory.readbytes` | `memory.readbytes(address: number, length: number): string?` | Reads raw bytes. | existing |
| `memory.writebytes` | `memory.writebytes(address: number, data: string): boolean` | Writes raw bytes. | existing |

### Pointers

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `memory.deref` | `memory.deref(address: number): number?` | Follows one pointer. | existing |
| `memory.resolve` | `memory.resolve(base: number, offsets: {number}): number?` | Follows a pointer chain. | existing |
| `memory.patch_pointer` | `memory.patch_pointer(slot: number, replacement: function): number?` | Redirects a function pointer slot and returns a restore token. | existing |
| `memory.restore_pointer` | `memory.restore_pointer(token: number): boolean` | Undoes a `patch_pointer` by token. | existing |

### Scanning

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `memory.scan` | `memory.scan(pattern: string, start?: number, size?: number): {number}?` | Scans for a byte pattern (`??` wildcards). | existing |
| `memory.scan_one` | `memory.scan_one(pattern: string, start?: number, size?: number): number?` | First match of a pattern. | existing |
| `memory.scan_string` | `memory.scan_string(text: string, start?: number, size?: number): {number}?` | Scans for literal text. | existing |
| `memory.scan_pointer` | `memory.scan_pointer(value: number, start?: number, size?: number): {number}?` | Scans for a pointer value. | existing |

### Regions and allocation

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `memory.regions` | `memory.regions(): {{base: number, size: number, protect: string, state: string, type: string}}` | All module memory regions. | existing |
| `memory.alloc` | `memory.alloc(size: number, protect?: string): number?` | Allocates executable-capable memory. | existing |
| `memory.alloc_near` | `memory.alloc_near(near: number, size: number, protect?: string): number?` | Allocates near an address. | existing |
| `memory.free` | `memory.free(address: number): boolean` | Releases an allocation. | existing |
| `memory.protect` | `memory.protect(address: number, size: number, protect: string): string?` | Changes page protection; returns the previous one. | existing |
| `memory.getprotect` | `memory.getprotect(address: number): string?` | Current protection of an address. | existing |
| `memory.query` | `memory.query(address: number): {base: number, size: number, protect: string, state: string, type: string}?` | Region information for an address. | existing |
| `memory.valid` | `memory.valid(address: number): boolean` | True when the address is readable. | existing |

## The memory library

Scripts get an executor-owned `memory` table, also reachable as `mem`. It reads and writes the game's own memory: the main module of the game process plus memory the script allocated through it. Every function is a native callback, checks its addresses against committed pages before touching them, and returns `nil` or `false` on a bad address, bad argument or failed protection change instead of raising.

Addresses outside the game module and outside allocations made by `memory.alloc`/`memory.alloc_near` are refused. There is no `getmodule`: the module base is resolved internally, and `memory.regions()` lists it.

### Values

| Kind | Width | Notes |
| --- | --- | --- |
| `u8` `u16` `u32` `u64` | 1, 2, 4, 8 | Unsigned integers |
| `i8` `i16` `i32` `i64` | 1, 2, 4, 8 | Signed integers |
| `f32` `f64` | 4, 8 | IEEE floats |

Aliases: `byte`, `word`, `dword`, `qword`, `ptr`/`pointer`, `uint`, `int`, `float`, `double`. Integer writes truncate toward zero and keep the low bits of the two's complement value, so `-1` written as `u8` is `0xff`. 64-bit values travel through Lua doubles, so values above 2^53 lose precision on the way in and out.

### Functions

| Function | Returns | Description |
| --- | --- | --- |
| `memory.read(address, kind)` | `number?` | Typed read |
| `memory.write(address, value, kind)` | `boolean` | Typed write; raises page protection for the copy and restores it |
| `memory.readstring(address, length?)` | `string?` | With a length: exactly that many bytes. Without: up to the first NUL, capped at 4096 bytes |
| `memory.writestring(address, text)` | `boolean` | Writes the bytes as-is, no terminator |
| `memory.readbytes(address, length)` | `string?` | Exact byte read, at most 1 MiB |
| `memory.writebytes(address, data)` | `boolean` | Exact byte write, at most 1 MiB |
| `memory.deref(address)` | `number?` | Pointer-sized unsigned read |
| `memory.resolve(base, offsets)` | `number?` | Pointer chain: read at `base + offsets[1]`, then at that pointer + `offsets[2]`, and so on (at most 32 steps) |
| `memory.scan(pattern, start?, size?)` | `{number}?` | AOB scan with `??` wildcards. With no range it scans the game module; at most 4096 hits |
| `memory.scan_one(pattern, start?, size?)` | `number?` | First AOB hit |
| `memory.scan_string(text, start?, size?)` | `{number}?` | Literal string scan |
| `memory.scan_pointer(value, start?, size?)` | `{number}?` | Finds where a pointer value is stored |
| `memory.regions()` | `{MemoryRegion}` | Committed regions of the game module |
| `memory.alloc(size, protection?)` | `number?` | Tracked allocation, at most 64 MiB, `rw` by default |
| `memory.alloc_near(address, size, protection?)` | `number?` | Allocation within 2 GB of an existing address |
| `memory.free(address)` | `boolean` | Releases an allocation this library made |
| `memory.protect(address, size, protection)` | `string?` | Changes protection and returns the previous one |
| `memory.getprotect(address)` | `string?` | Protection of the region holding the address |
| `memory.query(address)` | `MemoryRegion?` | `{base, size, protect, state, type}` |
| `memory.valid(address)` | `boolean` | Address is committed, accessible and managed |
| `memory.patch_pointer(slot, replacement)` | `number?` | Writes a function pointer into an 8-byte-aligned slot; returns a restore token. The replacement is rooted until restored |
| `memory.restore_pointer(token)` | `boolean` | Puts the original pointer back and releases the token |

### Protection strings

`n` (no access), `r`, `rw`, `rwc`, `x`, `rx`, `rwx`, `rwxc`, optionally with a trailing `g` for guard. `memory.query` also reports the Windows state (`commit`, `reserve`, `free`) and type (`image`, `mapped`, `private`, `none`).

### Limits

These are fixed in the executor, not configurable from a script: scan range 256 MiB, 4096 scan hits, 256-byte patterns, 1 MiB reads and writes, 64 MiB allocations, 32-step pointer chains, 1024 live pointer patches. Scans read in 64 KiB chunks, so a match spanning a chunk boundary is still reported once.

### Example

More snippets are in the examples below.

```lua
local base = memory.regions()[1].base
local hits = memory.scan("48 8B ?? E8", base, 0x100000)
if hits and #hits > 0 then
    local target = memory.resolve(hits[1], { 0x3, 0x8 })
    if target then
        print(("target %x"):format(target))
    end
end
```

## Examples

### Typed reads and writes

Allocation first, so the writes never touch game memory.

```lua
local buffer = assert(memory.alloc(0x100), "memory.alloc failed")

memory.write(buffer, 0x1234, "u32")
print(memory.read(buffer, "u32"))      -- 4660
memory.write(buffer + 4, -1, "i8")
print(memory.read(buffer + 4, "i8"))   -- -1
memory.write(buffer + 8, 1.5, "f32")
print(memory.read(buffer + 8, "f32"))  -- 1.5
memory.write(buffer + 16, 0xDEADBEEF, "u64")
print(memory.read(buffer + 16, "u64")) -- 3735928559
print(mem.read(buffer, "byte"))        -- 52, the low byte of 0x1234

memory.free(buffer)
```

### Strings and raw bytes

Strings are written without a terminator, so the zeroed tail bounds `readstring`.

```lua
-- Strings and bytes, again on an allocation.
local buffer = mem.alloc(0x100)
assert(buffer)

mem.writestring(buffer, "hello, synapse") -- no NUL terminator is written
print(mem.readstring(buffer))             -- hello, synapse (stops at the zeroed tail)
print(mem.readstring(buffer, 5))          -- hello
print(#mem.readbytes(buffer, 5))          -- 5

local blob = string.char(0x00, 0x01, 0xFE, 0xFF)
mem.writebytes(buffer + 0x40, blob)
print(mem.readbytes(buffer + 0x40, 4) == blob) -- true

mem.free(buffer)
```

### Pointer chains with deref and resolve

`resolve` is `deref` repeated along a chain of offsets.

```lua
-- deref follows one pointer; resolve follows an offset chain.
local root = mem.alloc(0x100)
local middle = mem.alloc(0x100)
local leaf = mem.alloc(0x100)
assert(root and middle and leaf)

mem.write(root + 0x10, middle, "ptr") -- root + 0x10 holds middle
mem.write(middle + 0x8, leaf, "ptr")  -- middle + 0x8 holds leaf

print(mem.deref(root + 0x10) == middle)         -- true
print(mem.resolve(root, { 0x10, 0x8 }) == leaf) -- true

mem.free(root)
mem.free(middle)
mem.free(leaf)
```

### AOB scans with scan and scan_one

Scan a scoped range and read the result back.

```lua
-- Hex bytes with ?? wildcards. With no range the whole game module is
-- scanned; a range keeps it quick.
local header = memory.regions()[1]
local mz = memory.scan_one("4D 5A ?? ??", header.base, header.size)
print(mz == header.base) -- true: the DOS header starts the module

local pe_hits = memory.scan("50 45 00 00", header.base, header.size)
print(pe_hits and #pe_hits) -- at least 1: the PE signature
if pe_hits and pe_hits[1] then
    print(memory.read(pe_hits[1] + 4, "u16")) -- machine type, 34404 on x86-64
end
```

### Walk the module regions

`regions()` is the map of the game module's committed memory.

```lua
-- The committed regions of the game module, with protection and type.
local base = memory.regions()[1].base
print(memory.read(base, "u16")) -- 23117, the "MZ" signature

for index, region in ipairs(memory.regions()) do
    print(index, region.base, region.size, region.protect, region.state, region.type)
end

print(memory.query(base).protect) -- protection string of the first region
print(memory.valid(base))         -- true
```

### Allocate, protect and free

Change protection, write, then put the old protection back.

```lua
-- Allocation, protection changes and release.
local buffer = memory.alloc(0x2000) -- "rw" by default
assert(buffer, "memory.alloc failed")

print(memory.getprotect(buffer)) -- rw
local previous = memory.protect(buffer, 0x1000, "rx")
print(previous, memory.getprotect(buffer)) -- rw rx
-- write raises the page to rwx for the copy and restores rx afterwards
print(memory.write(buffer, 0x90, "u8")) -- true

local near = memory.alloc_near(buffer, 0x1000) -- within 2 GB of buffer
print(near ~= nil)

print(memory.protect(buffer, 0x1000, "rw")) -- rx
print(memory.free(buffer))                  -- true
if near then memory.free(near) end
print(memory.valid(buffer))                 -- false
```

### Patch and restore a function pointer

A pointer patch is a token you can restore.

```lua
-- patch_pointer writes a function pointer into an 8-byte aligned slot and
-- roots the replacement until the token is restored. The slot is ours.
local slot = memory.alloc(0x10)
assert(slot)
local function replacement() return "patched" end

print(memory.deref(slot)) -- 0: a fresh allocation is zeroed
local token = memory.patch_pointer(slot, replacement)
assert(token, "memory.patch_pointer failed")
print(memory.deref(slot) ~= 0) -- true: the slot now points at replacement

print(memory.restore_pointer(token)) -- true
print(memory.deref(slot))            -- 0: the original pointer is back
memory.free(slot)
```
