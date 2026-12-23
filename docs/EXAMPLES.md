# Synapse X examples

Runnable snippets for the executor APIs. Every function used here exists in
[FUNCTIONS.md](FUNCTIONS.md), which tracks `rust/env/api.d.lua`; attach to a game
client before running them.

The memory examples never write to the game module. Reads may point at the
module, but every write goes to a buffer from `memory.alloc` or
`memory.alloc_near`.

## Memory

`memory` and `mem` are the same table. Addresses are plain numbers, kinds are
strings (`u8`, `i32`, `f32`, `ptr`, ...), and bad input returns `nil` or `false`
instead of raising.

### 1. Typed reads and writes

```lua
-- Scalar kinds on an allocation: no game memory is modified.
local buffer = memory.alloc(0x100)
assert(buffer, "memory.alloc failed")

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

### 2. Strings and raw bytes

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

### 3. Pointer chains with deref and resolve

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

### 4. AOB scans with scan and scan_one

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

### 5. Walk the module regions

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

### 6. Allocate, protect and free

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

### 7. Patch and restore a function pointer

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

## Common tasks

### 8. Run a script and read its result

```lua
-- loadstring compiles in the executor environment; pcall keeps errors local.
local function run(source, chunkname)
    local chunk, compile_error = loadstring(source, chunkname or "example")
    if not chunk then return nil, compile_error end
    local ok, result = pcall(chunk)
    if not ok then return nil, result end
    return result
end

print(run("return 1 + 1"))        -- 2
print(run("return ('x'):rep(3)")) -- xxx
print(run("error('boom')"))       -- nil boom
print(run("not lua at all"))      -- nil, compile error text

-- print() output from a running script goes to the Synapse X console window.
```

### 9. Hook and restore a function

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

### 10. Inspect connections and fire a signal

```lua
-- A detached folder has no game listeners, so this is safe to fire.
local folder = Instance.new("Folder")
local signal = folder.ChildAdded
local fired = 0
signal:Connect(function() fired += 1 end)

firesignal(signal, Instance.new("Part")) -- runs every enabled connection
print(fired) -- 1

for _, connection in ipairs(getconnections(signal)) do
    print(connection.Function, connection.Enabled)
    connection:Disable()
end
firesignal(signal, Instance.new("Part"))
print(fired) -- still 1: the connection is disabled
folder:Destroy()
```

### 11. Hook a metamethod

```lua
-- Hook a metamethod on a table you own; always call the original through.
local object = setmetatable({}, {
    __index = function(_, key) return "missing: " .. key end,
})
local original
original = hookmetamethod(object, "__index", function(self, key)
    if key == "hello" then return "world" end
    return original(self, key)
end)

print(object.hello) -- world
print(object.other) -- missing: other
```

### 12. Persist state with getgenv

```lua
-- getgenv is shared by every script in this executor session.
local state = getgenv().ExampleState
if not state then
    state = { runs = 0 }
    getgenv().ExampleState = state
end
state.runs += 1
print(state.runs) -- 1 on the first run, 2 on the next

-- Anything that must survive GC goes here too.
local connection = game:GetService("RunService").Heartbeat:Connect(function() end)
getgenv().ExampleConnection = connection
getgenv().ExampleConnection:Disconnect()
```

### 13. Draw on screen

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

### 14. HTTP with request

```lua
-- request yields until the response arrives; a bare URL string also works.
local response = request({
    Url = "https://httpbin.org/json",
    Method = "GET",
    Headers = { ["User-Agent"] = "Synapse-X example" },
})
print(response.Success, response.StatusCode)
if response.Body then print(#response.Body) end

local posted = http_request({
    Url = "https://httpbin.org/post",
    Method = "POST",
    Headers = { ["Content-Type"] = "application/json" },
    Body = '{"hello":"synapse"}',
})
print(posted.StatusCode)
```

### 15. Read and write files

```lua
-- Paths are relative to the Synapse X workspace folder.
local folder = "examples"
if not isfolder(folder) then makefolder(folder) end
local path = folder .. "/notes.txt"

writefile(path, "first line\n")
appendfile(path, "second line\n")
print(readfile(path)) -- both lines
print(isfile(path), getfilesize(path))
for _, file in ipairs(listfiles(folder)) do print(file) end

delfile(path) -- tidy up
```

### 16. Drive the executor over MCP

`Synapse X.exe --mcp` speaks JSON-RPC 2.0 over stdio, one JSON object per line;
see [MCP.md](MCP.md) for host configuration and the full tool list.

```powershell
# initialize, run a script, then read its console output
@(
  '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"example","version":"1"}}}'
  '{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"execute_script","arguments":{"code":"print(2 + 2)"}}}'
  '{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"get_console_output","arguments":{}}}'
) | & "C:\Path\To\Synapse X.exe" --mcp
```

`execute_script` returns the script's output directly; `get_console_output` and
`get_script_errors` take an `after_id` to follow new entries.
