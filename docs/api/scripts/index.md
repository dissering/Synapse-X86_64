---
title: "Scripts"
---

# Scripts

Discover the scripts the executor knows about, read their bytecode or hash, grab
their closures and environments, and compile or run new code.

`loadstring` compiles in the executor environment and is the usual entry point
for generated code; large sources compile while yielding, so they do not block a
frame.

## Reference

### Discovery

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `getscripts` | `getscripts(): {Instance}` | Every cached script instance. | existing |
| `getrunningscripts` | `getrunningscripts(): {Instance}` | Scripts with a running thread. | existing |
| `getloadedmodules` | `getloadedmodules(include_core?: boolean): {Instance}` | ModuleScripts with a loaded closure environment. | existing |
| `getmodules` | `getmodules(include_core?: boolean): {Instance}` | Every ModuleScript in the DataModel (or only loaded ones when the backend says so). | existing |
| `getscriptfromthread` | `getscriptfromthread(thread: thread): Instance?` | The script that owns a thread. | existing |
| `getscriptthread` | `getscriptthread(script: Instance): thread?` | The first thread running a given script. | existing |
| `getcallingscript` | `getcallingscript(): Instance?` | The script that owns the calling thread. | existing |

### Inspection

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `getscriptbytecode` | `getscriptbytecode(script: Instance): string` | Compiles a script and returns its bytecode. Alias: `dumpstring`. | existing |
| `getscripthash` | `getscripthash(script: Instance): string?` | SHA-384 of a script's source or bytecode. | existing |
| `getscriptclosure` | `getscriptclosure(script: Instance): function` | The main closure of a script, with its environment applied. Alias: `getscriptfunction`. | existing |
| `getsenv` | `getsenv(script: Instance): {[string]: any}?` | Environment of a running LocalScript or Script. | partial |
| `getmenv` | `getmenv(module: ModuleScript): {[string]: any}` | Environment of a loaded ModuleScript; errors when it has none. | existing |

### Loading and compilation

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `loadstring` | `loadstring(source: string, chunkname?: string): (function?, string?)` | Compiles source in the executor environment; large sources compile while yielding. | existing |
| `loadfile` | `loadfile(path: string): (function?, string?)` | Reads and compiles a file. | partial |
| `dofile` | `dofile(path: string): ...any` | Compiles and runs a file, returning its values. Alias: `runfile`. | partial |
| `require` | `require(module: Instance, ...): ...any` | The game's `require`, retried at identity 2 when RobloxScript restrictions block it. | existing |
| `decompile` | `decompile(script: Instance): string` | Decompiles a script to Luau source. | partial |
| `decompile_bytecode` | `decompile_bytecode(bytecode: string, script_name?: string, encode_key?: number): string` | Decompiles raw bytecode, optionally keyed. | existing |

**partial** marks a function that is registered but whose contract differs from the documented one; the difference is stated in its description.

## Examples

### Run a script and read its result

Compile in the executor environment and keep errors local with `pcall`.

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

## Notes

**partial** entries: `getsenv` accepts a running LocalScript or Script only, not
a ModuleScript; `decompile` takes a script instance only; and `loadfile` /
`dofile` raise on a compile error instead of returning `nil, error` (and `dofile`
here also returns the file's values).

The built-in decompiler is the Synapse v2.7 Luau decompiler: `decompile` for a
script instance, `decompile_bytecode` for raw bytecode with an optional script
name and encode key.

## See also

- [Filesystem](../filesystem/index.md)
- [Closures](../closures/index.md)
