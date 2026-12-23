# Synapse X function reference

The executor surface as it is actually registered: the declarations in
`rust/env/api.d.lua`, the bindings `rust/env/init.lua` publishes, and the native
namespaces under `rust/crates/synapse-x-executor/src/native/`. Nothing here is
invented; if a name is not in those files it is not in this list.

Signatures use Luau type notation. `?` marks an optional argument or a value
that can be `nil`. Aliases are grouped in the description instead of repeated as
rows. Methods are written `object:Method(...)`.

Status follows `.build/tmp/volt-gap.md` where an entry overlaps Volt's
documented surface: **existing** means the name is present with an equivalent
contract, **partial** means it is present but a documented name, argument,
return or error behavior differs. Entries Volt does not document are marked
existing when the implementation is registered.

---

## Closures

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `checkcaller` | `checkcaller(): boolean` | True when the current thread was called by executor code rather than by the game. | existing |
| `iscclosure` | `iscclosure(f: function): boolean` | True when the function is a C closure. | existing |
| `islclosure` | `islclosure(f: function): boolean` | True when the function is a Luau closure. | existing |
| `isexecutorclosure` | `isexecutorclosure(f: function): boolean` | True when the function belongs to the executor. Aliases: `checkclosure`, `isourclosure`, `isexecutorfunction`. | existing |
| `clonefunction` | `clonefunction(f: function): function` | Copies a closure; the copy shares the original upvalues. | existing |
| `newcclosure` | `newcclosure(f: function, name: string?): function` | Wraps a Luau function as a yieldable C closure with no exposed upvalues. | existing |
| `newlclosure` | `newlclosure(f: function): function` | Wraps a function as a plain Luau closure. | existing |
| `isnewcclosure` | `isnewcclosure(f: function): boolean` | True when the function is a `newcclosure` wrapper. Aliases: `is_new_cclosure`, `iscustomcclosure`. | existing |
| `hookfunction` | `hookfunction(target: function, replacement: function): function` | Replaces a function's implementation and returns the original to call or restore. | existing |
| `restorefunction` | `restorefunction(target: function): ()` | Removes a `hookfunction` hook; errors when the function is not hooked. | existing |
| `isfunctionhooked` | `isfunctionhooked(target: function): boolean` | True when the function currently carries a hook. | existing |
| `hookmetamethod` | `hookmetamethod(object: any, method: string, replacement: function): function` | Hooks one metamethod on an object and returns the original. Alias: `hook_meta_method`. | existing |
| `hookproto` | `hookproto(proto: ProtoProxy, hook: function): ()` | Hooks a nested prototype handle from `debug.getproto`. | existing |
| `isprotohooked` | `isprotohooked(proto: ProtoProxy): boolean` | True when that prototype is hooked. | existing |
| `restoreproto` | `restoreproto(proto: ProtoProxy): ()` | Removes a prototype hook; errors when it is not hooked. | existing |
| `comparefunctions` | `comparefunctions(a: function, b: function): boolean` | Compares two functions for identity. Aliases: `compareclosures`, `comparefunction`. | existing |
| `getfunctionhash` | `getfunctionhash(f: function): string` | SHA-384 hex hash of a Luau function's bytecode; rejects C closures. | existing |
| `getfunctionbytecode` | `getfunctionbytecode(f: function): string` | Returns a Luau function's bytecode; rejects C closures. | existing |
| `setstackhidden` | `setstackhidden(fnOrLevel: (function \| number), hidden: boolean): ()` | Hides a function or stack level from traces and `debug` output. Aliases: `sethiddenstack`, `set_stack_hidden`. | existing |
| `isstackhidden` | `isstackhidden(fnOrLevel: (function \| number)): boolean` | True when that function or level is hidden. Aliases: `ishiddenstack`, `is_stack_hidden`. | existing |

## Debug

The standard `debug` library is extended in place; the global aliases below are
installed alongside it.

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `debug.info` | `debug.info(target: (function \| number \| ProtoProxy), what: string, ...): ...` | Luau's `debug.info`, kept on the extended library. | existing |
| `debug.traceback` | `debug.traceback(message?: string, level?: number): string` | Extended traceback that hides executor frames. | existing |
| `debug.getinfo` | `debug.getinfo(target: (function \| number \| ProtoProxy)): table` | Returns the info table for a function, level or prototype. Global alias: `getinfo`. | existing |
| `debug.getupvalue` | `debug.getupvalue(target: (function \| number), index: number): any` | Reads one upvalue. Also `debug.getupvalues(target): table`. | existing |
| `debug.setupvalue` | `debug.setupvalue(target: (function \| number), index: number, value: any): ()` | Writes one upvalue. | existing |
| `debug.getconstant` | `debug.getconstant(target: (function \| number \| ProtoProxy), index?: number): any` | Reads one constant, or all with `debug.getconstants`. Luau closures only. | existing |
| `debug.setconstant` | `debug.setconstant(target: (function \| number \| ProtoProxy), index: number, value: any): function` | Replaces one constant. | existing |
| `debug.getstack` | `debug.getstack(level: number, index?: number): any` | Reads one stack slot or the whole frame; throws on C-closure frames. | existing |
| `debug.setstack` | `debug.setstack(level: number, index: number, value: any): ()` | Writes one stack slot. | existing |
| `debug.getproto` | `debug.getproto(target: (function \| number \| ProtoProxy), index?: number, activated?: boolean): (ProtoProxy \| {function} \| {ProtoProxy})` | Returns nested prototypes as handles or functions; `debug.getprotos` returns all. | existing |
| `debug.setinfo` | `debug.setinfo(target: (function \| number \| ProtoProxy), info: table): ()` | Replaces a function's info fields; C closures are rejected. | existing |
| `debug.getcallstack` | `debug.getcallstack(offset?: number): {{source: string, line: number, currentline: number, what: string, name: string, func: function}}` | Returns the current call stack, hiding executor frames. Global alias: `getcallstack`. | existing |
| `debug.validlevel` | `debug.validlevel(level: number): boolean` | True when the level exists on the stack. Aliases: `debug.isvalidlevel`, `isvalidlevel`, `validlevel`. | existing |
| `debug.getregistry` | `debug.getregistry(): table` | Returns the Lua registry. Aliases: `getregistry`. | existing |
| `ProtoProxy` | `type` | Opaque prototype handle returned by `debug.getproto`. | existing |

## Reflection

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `getproperties` | `getproperties(instance: Instance): {[string]: any}` | Every readable property of an instance, including hidden ones. Alias: `get_properties`. | existing |
| `gethiddenproperty` | `gethiddenproperty(instance: Instance, property: string): (any, boolean)` | Reads a hidden (non-scriptable) property and whether it was hidden. Aliases: `gethiddenprop`, `get_hidden_prop`, `get_hidden_property`. | existing |
| `sethiddenproperty` | `sethiddenproperty(instance: Instance, property: string, value: any): boolean` | Writes a hidden property and returns whether it was hidden. | existing |
| `gethiddenproperties` | `gethiddenproperties(instance: Instance): {[string]: any}` | All hidden properties of an instance. Alias: `get_hidden_properties`. | existing |
| `isscriptable` | `isscriptable(instance: Instance, property: string): boolean` | Whether a property is scriptable; an invalid property raises. Alias: `is_scriptable`. | existing |
| `setscriptable` | `setscriptable(instance: Instance, property: string, scriptable: boolean): boolean` | Sets scriptability and returns the previous value. Alias: `set_scriptable`. | existing |
| `isnetworkowner` | `isnetworkowner(part: BasePart): boolean` | True when this client owns the part's physics. | existing |
| `getsimulationradius` | `getsimulationradius(): (number, number)` | Returns the local player's simulation radius and maximum radius. | existing |
| `setsimulationradius` | `setsimulationradius(radius: number, maximum?: number): ()` | Sets both radii through hidden player properties. | existing |
| `getpcd` | `getpcd(instance: Instance): any` | Reads the instance's `PhysicalConfigData` hidden property. | existing |
| `getpcdprop` | `getpcdprop(instance: Instance): any` | Alias of `getpcd`. | existing |
| `getbspval` | `getbspval(instance: Instance, property?: string): any` | Reads a BSP property (default `PhysicalConfigData`) as a string when possible. | existing |
| `getspecialinfo` | `getspecialinfo(instance: Instance): table?` | Returns a table of special instance metadata (name, class, full name, identity). | existing |
| `iscorescript` | `iscorescript(script: Instance): boolean` | True when the script is a Roblox core script. | existing |

## Metatable

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `getrawmetatable` | `getrawmetatable(object: any): table?` | Returns the real metatable, bypassing `__metatable` locks. | existing |
| `setrawmetatable` | `setrawmetatable(object: any, mt: table?): any` | Replaces the real metatable, temporarily unlocking read-only tables, and returns the object. | existing |
| `isreadonly` | `isreadonly(object: table): boolean` | True when the table is frozen/read-only. | existing |
| `setreadonly` | `setreadonly(object: table, readonly: boolean): ()` | Freezes or unfreezes a table. | existing |
| `makereadonly` | `makereadonly(object: table): table` | Freezes a table and returns it. | existing |
| `makewriteable` | `makewriteable(object: table): table` | Unfreezes a table and returns it. | existing |
| `makewritable` | `makewritable(object: table): table` | Native unfreeze. Alias: `iswriteable`/`iswritable` pairs with `iswritable`. | existing |
| `iswritable` | `iswritable(object: table): boolean` | True when the table is not read-only. Alias: `iswriteable`. | existing |
| `getnamecallmethod` | `getnamecallmethod(): string?` | The method name of the current `__namecall` invocation. | existing |
| `setnamecallmethod` | `setnamecallmethod(method: string): ()` | Overrides the method name seen by the current namecall. | existing |

## Environment

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `getgenv` | `getgenv(): {[string]: any}` | The executor's global environment. | existing |
| `getrenv` | `getrenv(): {[string]: any}` | The game's global environment. | existing |
| `getreg` | `getreg(): {[string]: any}` | The Lua registry. | existing |
| `gettenv` | `gettenv(thread?: thread): {[string]: any}` | Environment of a thread, or of the running thread. | existing |
| `getgc` | `getgc(includeTables?: boolean): {any}` | Live GC objects; tables are included only when asked. | existing |
| `filtergc` | `filtergc(kind: string, options: table, returnOne?: boolean): any` | Walks the GC filtering by type and fields (`table`, `function`, `thread`, `userdata`). | existing |
| `getallthreads` | `getallthreads(): {thread}` | Every thread in the process. Alias: `get_all_threads`. | existing |
| `isexecutorthread` | `isexecutorthread(thread?: thread): boolean` | True when the thread's environment is the executor's. | existing |
| `getthreadidentity` | `getthreadidentity(): number` | Current thread identity level. Aliases: `getidentity`, `getthreadcontext`. | existing |
| `setthreadidentity` | `setthreadidentity(identity: number): boolean` | Sets the identity level (0-8, not 1); false for invalid values. Aliases: `setidentity`, `setthreadcontext`. | existing |
| `isparallel` | `isparallel(): boolean` | True when running in a parallel (Actor) context. Aliases: `is_parallel`, `checkparallel`. | existing |

## Bit

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `bit.badd` | `bit.badd(...: number): number` | Adds with 32-bit wrap-around. | existing |
| `bit.bsub` | `bit.bsub(...: number): number` | Subtracts with 32-bit wrap-around. | existing |
| `bit.bmul` | `bit.bmul(...: number): number` | Multiplies with 32-bit wrap-around. | existing |
| `bit.bdiv` | `bit.bdiv(...: number): number` | Divides with 32-bit wrap-around. | existing |
| `bit.band` | `bit.band(...: number): number` | Bitwise AND. | existing |
| `bit.bor` | `bit.bor(...: number): number` | Bitwise OR. | existing |
| `bit.bxor` | `bit.bxor(...: number): number` | Bitwise XOR. | existing |
| `bit.bnot` | `bit.bnot(value: number): number` | Bitwise NOT. | existing |
| `bit.bswap` | `bit.bswap(value: number): number` | Reverses the byte order. | existing |
| `bit.ror` | `bit.ror(value: number, count: number): number` | Rotate right. | existing |
| `bit.rol` | `bit.rol(value: number, count: number): number` | Rotate left. | existing |
| `bit.lshift` | `bit.lshift(value: number, count: number): number` | Logical shift left. | existing |
| `bit.rshift` | `bit.rshift(value: number, count: number): number` | Logical shift right. | existing |
| `bit.arshift` | `bit.arshift(value: number, count: number): number` | Arithmetic shift right. | existing |
| `bit.tohex` | `bit.tohex(value: number): string` | Formats as eight hex digits. | existing |
| `bit.tobit` | `bit.tobit(value: number): number` | Normalizes to a signed 32-bit integer. | existing |

## Scripts

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `getscripts` | `getscripts(): {Instance}` | Every cached script instance. | existing |
| `getrunningscripts` | `getrunningscripts(): {Instance}` | Scripts with a running thread. | existing |
| `getloadedmodules` | `getloadedmodules(include_core?: boolean): {Instance}` | ModuleScripts with a loaded closure environment. | existing |
| `getmodules` | `getmodules(include_core?: boolean): {Instance}` | Every ModuleScript in the DataModel (or only loaded ones when the backend says so). | existing |
| `getscriptbytecode` | `getscriptbytecode(script: Instance): string` | Compiles a script and returns its bytecode. Alias: `dumpstring`. | existing |
| `getscripthash` | `getscripthash(script: Instance): string?` | SHA-384 of a script's source or bytecode. | existing |
| `getscriptclosure` | `getscriptclosure(script: Instance): function` | The main closure of a script, with its environment applied. Alias: `getscriptfunction`. | existing |
| `getsenv` | `getsenv(script: Instance): {[string]: any}?` | Environment of a running LocalScript or Script. | partial |
| `getmenv` | `getmenv(module: ModuleScript): {[string]: any}` | Environment of a loaded ModuleScript; errors when it has none. | existing |
| `getcallingscript` | `getcallingscript(): Instance?` | The script that owns the calling thread. | existing |
| `getscriptfromthread` | `getscriptfromthread(thread: thread): Instance?` | The script that owns a thread. | existing |
| `getscriptthread` | `getscriptthread(script: Instance): thread?` | The first thread running a given script. | existing |
| `loadstring` | `loadstring(source: string, chunkname?: string): (function?, string?)` | Compiles source in the executor environment; large sources compile while yielding. | existing |
| `loadfile` | `loadfile(path: string): (function?, string?)` | Reads and compiles a file. | partial |
| `dofile` | `dofile(path: string): ...any` | Compiles and runs a file, returning its values. Alias: `runfile`. | partial |
| `decompile` | `decompile(script: Instance): string` | Decompiles a script to Luau source. | partial |
| `decompile_bytecode` | `decompile_bytecode(bytecode: string, script_name?: string, encode_key?: number): string` | Decompiles raw bytecode, optionally keyed. | existing |
| `require` | `require(module: Instance, ...): ...any` | The game's `require`, retried at identity 2 when RobloxScript restrictions block it. | existing |

## LuaStateProxy

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `LuaStateProxy.new` | `LuaStateProxy.new(): LuaStateProxy?` | A handle for the current Lua state. | existing |
| `LuaStateProxy:Execute` | `proxy:Execute(source: string, ...: any): ()` | Runs source in the proxy's state (through the actor when it is an actor state). | existing |
| `LuaStateProxy:GetActors` | `proxy:GetActors(): {Actor}` | Actors behind the state; empty for non-actor proxies. | existing |
| `LuaStateProxy.Id` | `proxy.Id: number` | Sequence id of the proxy. | existing |
| `LuaStateProxy.IsActorState` | `proxy.IsActorState: boolean` | Whether the proxy wraps an Actor. | existing |
| `LuaStateProxy.Event` | `proxy.Event: Signal` | Cross-state event (a plain `Signal`). | existing |
| `getluastate` | `getluastate(target?: Instance): LuaStateProxy?` | State for an Actor target, or the current state. | existing |
| `getgamestate` | `getgamestate(): LuaStateProxy` | Proxy for the game state. | existing |
| `getactorstates` | `getactorstates(): {LuaStateProxy}` | One proxy per known Actor. | existing |

## Instances

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `gethui` | `gethui(): Instance` | A hidden ScreenGui under CoreGui for protected UI. Aliases: `get_hidden_ui`, `get_hidden_gui`, `gethiddengui`, `get_hui`. | existing |
| `getinstances` | `getinstances(): {Instance}` | Every live instance, including detached ones. | existing |
| `getnilinstances` | `getnilinstances(): {Instance}` | Instances whose parent is `nil`. | existing |
| `getinstancecache` | `getinstancecache(): table` | The instance cache map. | existing |
| `getinstancesbyclass` | `getinstancesbyclass(className: string): {Instance}` | Live instances of one class. | existing |
| `cloneref` | `cloneref(instance: Instance): Instance` | A distinct reference to the same instance. Alias: `clonereference`. | existing |
| `compareinstances` | `compareinstances(a: Instance, b: Instance): boolean` | True when both references point at the same instance. | existing |
| `getcallbackvalue` | `getcallbackvalue(instance: Instance, property: string, returnRaw?: boolean): function?` | The callback behind a property; `nil` when there is none. Aliases: `getcallbackmember`, `get_callback_value`, `get_callback_member`. | existing |
| `setcallbackvalue` | `setcallbackvalue(instance: Instance, property: string, callback: function): ()` | Replaces a property callback. Aliases: `setcallbackmember`, `set_callback_value`, `set_callback_member`. | existing |
| `getcallbackthread` | `getcallbackthread(instance: Instance, property: string): thread?` | The thread that registered a callback. Alias: `get_callback_thread`. | existing |
| `geteventmember` | `geteventmember(instance: Instance, event: string): any` | The event member of an instance by name. Alias: `get_event_member`. | existing |
| `getobjects` | `getobjects(asset: (string \| number)): {Instance}` | Inserts an asset and returns its children. Also `GetObjects(instance, asset)`. | existing |
| `getrendersteppedlist` | `getrendersteppedlist(): {function}` | Functions bound with `RunService:BindToRenderStep`. | existing |
| `fireclickdetector` | `fireclickdetector(detector: ClickDetector, distance?: number, event?: string): ()` | Fires a ClickDetector event (`MouseClick`, `RightMouseClick`, `MouseHoverEnter`, `MouseHoverLeave`). | existing |
| `firetouchinterest` | `firetouchinterest(part: BasePart, target: Instance, toggle?: boolean): ()` | Starts (`false`/`0`) or ends (`true`/`1`) a touch between two parts. | existing |
| `fireproximityprompt` | `fireproximityprompt(prompt: ProximityPrompt, amount?: number): boolean` | Activates a ProximityPrompt. | existing |

## Cache

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `cache.iscached` | `cache.iscached(instance: Instance): boolean` | True when the instance is in the reference cache. | existing |
| `cache.invalidate` | `cache.invalidate(instance: Instance): ()` | Drops the instance (and aliases of it) from the cache. | existing |
| `cache.replace` | `cache.replace(instance: Instance, replacement: Instance): ()` | Points the cached entry at another instance. | existing |

## Signals

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `getconnections` | `getconnections(signal: RBXScriptSignal): {Connection}` | Every connection of a signal; each entry exposes `Function`, `Enabled`, `ForeignState`, `LuaConnection` and `:Enable()`/`:Disable()`. Aliases: `getfriends`, `get_signal_cons`. | existing |
| `firesignal` | `firesignal(signal: RBXScriptSignal, ...: any): ()` | Runs every enabled connection of a signal. | existing |
| `replicatesignal` | `replicatesignal(signal: RBXScriptSignal, ...: any): ()` | Replicates a signal firing through the engine. | existing |
| `cansignalreplicate` | `cansignalreplicate(signal: RBXScriptSignal): boolean` | Whether the signal can be replicated. Alias: `can_signal_replicate`. | existing |
| `getsignalargumentsinfo` | `getsignalargumentsinfo(signal: RBXScriptSignal): table` | Argument types the signal carries. Alias: `get_signal_arguments_info`. | existing |
| `getsignalarguments` | `getsignalarguments(signal: RBXScriptSignal): table` | Current argument values of the signal. Alias: `get_signal_arguments`. | existing |
| `getsignalwhitelist` | `getsignalwhitelist(signal: RBXScriptSignal): table` | Signals the engine allows this signal to replicate to. | existing |
| `hooksignal` | `hooksignal(signal: RBXScriptSignal, hook: function): ()` | Interposes on every Luau connection of a signal; the hook may return `false` to skip the original. Alias: `hook_signal`. | existing |
| `restoresignal` | `restoresignal(signal: RBXScriptSignal): ()` | Undoes `hooksignal`. Alias: `restore_signal`. | existing |
| `issignalhooked` | `issignalhooked(signal: RBXScriptSignal): boolean` | True when the signal is hooked. Alias: `is_signal_hooked`. | existing |
| `Signal.new` | `Signal.new(): Signal` | A pure-Lua event with `:Connect`, `:Once`, `:Wait` and `:Fire`. | existing |

## Actors

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `getactors` | `getactors(): {Actor}` | Every Actor in the DataModel. | existing |
| `getcurrentactor` | `getcurrentactor(): Actor?` | The Actor of the running thread. Alias: `get_current_actor`. | existing |
| `getactorfromthread` | `getactorfromthread(thread: thread): Actor?` | The Actor that owns a thread. | existing |
| `getactorthreads` | `getactorthreads(): {thread}` | Threads started by actor jobs. | existing |
| `getdeletedactors` | `getdeletedactors(): {Actor}` | Actors destroyed since the last query. Alias: `get_deleted_actors`. | existing |
| `runonactor` | `runonactor(actor: Actor, source: string, ...: any): boolean` | Runs source on an Actor with serialized arguments. Aliases: `run_on_actor`. | existing |
| `runonthread` | `runonthread(thread: thread, source: string, ...: any): ()` | Runs source on a yielded thread in this VM (up to 64 arguments). Alias: `run_on_thread`. | existing |
| `createcommchannel` | `createcommchannel(): (number, BindableEvent)` | Creates a cross-context communication channel. Aliases: `create_comm_channel`. | existing |
| `getcommchannel` | `getcommchannel(id: number): BindableEvent?` | Looks up a channel by id. Aliases: `get_comm_channel`. | existing |

## System

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `identifyexecutor` | `identifyexecutor(): (string, string)` | Returns `"Synapse X"` and the version. | existing |
| `getexecutorname` | `getexecutorname(): (string, string)` | Alias of `identifyexecutor`. | existing |
| `getexecutorversion` | `getexecutorversion(): string?` | The version string alone. | existing |
| `gethwid` | `gethwid(): string` | Hardware identifier of this machine. | existing |
| `getfps` | `getfps(): number` | Current frame rate. | existing |
| `getfpscap` | `getfpscap(): number` | Current frame-rate cap (60 when uncapped). | existing |
| `setfpscap` | `setfpscap(fps: number): ()` | Sets the cap; `0` removes it. | existing |
| `get_process_identifier` | `get_process_identifier(): number` | Windows process id of the game client. | existing |
| `getfflag` | `getfflag(name: string): string` | Reads a FastFlag; errors when unknown. | existing |
| `setfflag` | `setfflag(name: string, value: string): ()` | Writes a FastFlag; errors when unknown or invalid. | existing |
| `getfflagtype` | `getfflagtype(name: string): string` | The storage type of a FastFlag. | existing |
| `setclipboard` | `setclipboard(text: any): ()` | Writes the Windows clipboard. Aliases: `toclipboard`, `set_clipboard`, `to_clipboard`. | existing |
| `setrbxclipboard` | `setrbxclipboard(value: any): ()` | Alias of `setclipboard` (Volt documents a separate Studio clipboard). | partial |
| `getclipboard` | `getclipboard(): string` | Reads the Windows clipboard. Alias: `get_clipboard`. | existing |
| `messagebox` | `messagebox(text: any, title?: string, flags?: number): number` | Native message box; yields and returns the chosen button. | existing |
| `queue_on_teleport` | `queue_on_teleport(source: string): ()` | Queues a script to run after the next teleport. Aliases: `queueonteleport`, `queue_teleport`, `queueteleport`. | existing |
| `clearqueueonteleport` | `clearqueueonteleport(): ()` | Clears the teleport queue. Aliases: `clear_teleport_queue`, `clearteleportqueue`. | existing |
| `saveinstance` | `saveinstance(path: string): ()` | Serializes the game to an `.rbxlx` file at a workspace path. | partial |
| `saveplace` | `saveplace(path: string): ()` | Saves the place; forwards to `saveinstance`. | partial |
| `getthreads` | `getthreads(): {thread}` | Native thread snapshot. | existing |
| `getscriptglobals` | `getscriptglobals(): table` | Globals visible to scripts. | existing |

## Memory

The native `memory` namespace; `mem` is the same table. All addresses and sizes
are numbers, and functions return `nil`/`false` instead of raising on bad input.

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `memory.read` | `memory.read(address: number, kind: string): number?` | Reads a typed value (integer/float kinds by name). | existing |
| `memory.write` | `memory.write(address: number, value: number, kind: string): boolean` | Writes a typed value. | existing |
| `memory.readstring` | `memory.readstring(address: number, length: number): string?` | Reads a NUL-terminated or length-bounded string. | existing |
| `memory.writestring` | `memory.writestring(address: number, text: string): boolean` | Writes a string. | existing |
| `memory.readbytes` | `memory.readbytes(address: number, length: number): string?` | Reads raw bytes. | existing |
| `memory.writebytes` | `memory.writebytes(address: number, data: string): boolean` | Writes raw bytes. | existing |
| `memory.deref` | `memory.deref(address: number): number?` | Follows one pointer. | existing |
| `memory.resolve` | `memory.resolve(base: number, offsets: {number}): number?` | Follows a pointer chain. | existing |
| `memory.scan` | `memory.scan(pattern: string, start?: number, size?: number): {number}?` | Scans for a byte pattern (`??` wildcards). | existing |
| `memory.scan_one` | `memory.scan_one(pattern: string, start?: number, size?: number): number?` | First match of a pattern. | existing |
| `memory.scan_string` | `memory.scan_string(text: string, start?: number, size?: number): {number}?` | Scans for literal text. | existing |
| `memory.scan_pointer` | `memory.scan_pointer(value: number, start?: number, size?: number): {number}?` | Scans for a pointer value. | existing |
| `memory.regions` | `memory.regions(): {{base: number, size: number, protect: string, state: string, type: string}}` | All module memory regions. | existing |
| `memory.alloc` | `memory.alloc(size: number, protect?: string): number?` | Allocates executable-capable memory. | existing |
| `memory.alloc_near` | `memory.alloc_near(near: number, size: number, protect?: string): number?` | Allocates near an address. | existing |
| `memory.free` | `memory.free(address: number): boolean` | Releases an allocation. | existing |
| `memory.protect` | `memory.protect(address: number, size: number, protect: string): string?` | Changes page protection; returns the previous one. | existing |
| `memory.getprotect` | `memory.getprotect(address: number): string?` | Current protection of an address. | existing |
| `memory.query` | `memory.query(address: number): {base: number, size: number, protect: string, state: string, type: string}?` | Region information for an address. | existing |
| `memory.valid` | `memory.valid(address: number): boolean` | True when the address is readable. | existing |
| `memory.patch_pointer` | `memory.patch_pointer(slot: number, replacement: function): number?` | Redirects a function pointer slot and returns a restore token. | existing |
| `memory.restore_pointer` | `memory.restore_pointer(token: number): boolean` | Undoes a `patch_pointer` by token. | existing |

## Filesystem

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `readfile` | `readfile(path: string): string` | Reads a whole workspace file. | existing |
| `writefile` | `writefile(path: string, data: string): ()` | Writes a workspace file. | existing |
| `appendfile` | `appendfile(path: string, data: string): ()` | Appends to a workspace file. | existing |
| `isfile` | `isfile(path: string): boolean` | True when the path is a file. | existing |
| `isfolder` | `isfolder(path: string): boolean` | True when the path is a folder. | existing |
| `makefolder` | `makefolder(path: string): ()` | Creates a folder (and parents). | existing |
| `delfile` | `delfile(path: string): ()` | Deletes a file. | existing |
| `delfolder` | `delfolder(path: string): ()` | Deletes a folder tree. | existing |
| `listfiles` | `listfiles(path: string, recursive?: boolean): {string}` | Lists a directory, optionally recursively. | existing |
| `getfilesize` | `getfilesize(path: string): number` | Size of a file in bytes. | existing |
| `renamefile` | `renamefile(old: string, new: string): ()` | Renames within the same folder. | existing |
| `movefile` | `movefile(old: string, new: string): ()` | Moves a file. | existing |
| `copyfile` | `copyfile(old: string, new: string): ()` | Copies a file. | existing |
| `getcustomasset` | `getcustomasset(path: string): string` | Stages a workspace file and returns its `rbxasset://` content URL. Alias: `getsynasset`. | existing |
| `writecustomasset` | `writecustomasset(path: string, data: string): string` | Writes a file then returns its content URL. Alias: `write_custom_asset`. | existing |
| `appendfileasync` | `appendfileasync(path: string, data: string): ()` | `appendfile` after a frame yield. | existing |
| `readfileasync` | `readfileasync(path: string): string` | `readfile` after a frame yield. | existing |
| `writefileasync` | `writefileasync(path: string, data: string): ()` | `writefile` after a frame yield. | existing |
| `loadfileasync` | `loadfileasync(path: string): function` | `loadfile` after a frame yield. | existing |
| `openfiledialog` | `openfiledialog(options?: table): string?` | Native open-file dialog; returns a path or `MadiumFileDialogItem` when options are given. Alias: `open_file_dialog`. | existing |
| `openfilesdialog` | `openfilesdialog(options?: table): {string}` | Multi-select open dialog. Alias: `open_files_dialog`. | existing |
| `openfolderdialog` | `openfolderdialog(options?: table): string?` | Folder picker. Alias: `open_folder_dialog`. | existing |
| `savefiledialog` | `savefiledialog(content?: string, options?: table): string?` | Save dialog, optionally writing content. Alias: `save_file_dialog`. | existing |
| `DirectoryWatcher.new` | `DirectoryWatcher.new(path: string): DirectoryWatcher` | Watches a folder; `OnChanged` fires per changed file and `:Destroy()` stops it. Also `DirectoryWatcher.New`. | existing |

## HTTP and WebSocket

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `request` | `request(options: {Url: string, Method?: string, Headers?: {[string]: string}, Cookies?: {[string]: string}, Body?: string}): {Success: boolean, StatusCode: number, StatusMessage: string?, Headers?: table, Cookies?: table, Body?: string}` | HTTP(S) request through WinHTTP; yields, and a bare URL string is accepted. Aliases: `http_request`, `http.request`. | existing |
| `WebSocket.connect` | `WebSocket.connect(url: string): WebSocket` | Opens a WebSocket; yields and raises on failure. Alias: `websocket`. | existing |

`WebSocket` methods: `socket:Send(message: string, isBinary?: boolean)`,
`socket:Close()`, `socket.OnMessage:Connect(callback(message, isBinary))`,
`socket.OnClose:Connect(callback())`.

## Crypt

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `base64encode` | `base64encode(data: string): string` | Base64 encode. Also `crypt.base64encode`, `crypt.base64.encode`, `base64.encode`, `base64_encode`. | existing |
| `base64decode` | `base64decode(data: string): string` | Base64 decode. Also `crypt.base64decode`, `crypt.base64.decode`, `base64.decode`, `base64_decode`. | existing |
| `lz4compress` | `lz4compress(data: string): string` | LZ4 compress. | existing |
| `lz4decompress` | `lz4decompress(data: string, size: number): string` | LZ4 decompress to a known size. | existing |
| `zstdcompress` | `zstdcompress(data: string, level?: number): string` | Zstandard compress. | existing |
| `zstddecompress` | `zstddecompress(data: string): string` | Zstandard decompress. | existing |
| `crypt.hash` | `crypt.hash(data: string, algorithm?: string): string` | Hex digest (default SHA-384). | existing |
| `crypt.hmac` | `crypt.hmac(key: string, text: string, algorithm?: string): string` | Base64 HMAC (default SHA-256). | existing |
| `crypt.generatebytes` | `crypt.generatebytes(size: number): string` | Base64 of `size` random bytes. | existing |
| `crypt.generatekey` | `crypt.generatekey(): string` | Base64 of 32 random bytes. | existing |
| `crypt.random` | `crypt.random(size: number): string` | Raw random bytes, size 0-1024. | existing |
| `crypt.encrypt` | `crypt.encrypt(data: string, key: string, iv?: string, mode?: string): (string, string)` | AES-CBC (default) or AES-CTR; returns ciphertext and IV, both base64. | existing |
| `crypt.decrypt` | `crypt.decrypt(data: string, key: string, iv: string, mode?: string): string` | Inverse of `crypt.encrypt`; CBC/CTR only. | partial |
| `crypt.custom.hash` | `crypt.custom.hash(algorithm: string, data: string): string` | Hash with an explicitly named algorithm. | existing |
| `crypt.custom.hmac` | `crypt.custom.hmac(algorithm: string, data: string, key: string): string` | HMAC with an explicitly named algorithm. | existing |
| `crypt.custom.encrypt` | `crypt.custom.encrypt(cipher: string, data: string, key: string, iv: string): string` | Cipher by name (`aes-cbc`, `aes-gcm`, `bf-cbc`, ...); returns base64. | existing |
| `crypt.custom.decrypt` | `crypt.custom.decrypt(cipher: string, data: string, key: string, iv: string): string` | Inverse of `crypt.custom.encrypt`. | existing |

## Syn (`syn`)

The V3 compatibility namespace. `syn.crypt` and `syn.crypto` are the same table
as `__synx_v3_crypt`.

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `syn.cache_replace` | `syn.cache_replace(instance: Instance, replacement: Instance): ()` | Same as `cache.replace`. | existing |
| `syn.cache_invalidate` | `syn.cache_invalidate(instance: Instance): ()` | Same as `cache.invalidate`. | existing |
| `syn.is_cached` | `syn.is_cached(instance: Instance): boolean` | Same as `cache.iscached`. | existing |
| `syn.set_thread_identity` | `syn.set_thread_identity(identity: number): boolean` | Same as `setthreadidentity`. | existing |
| `syn.get_thread_identity` | `syn.get_thread_identity(): number` | Same as `getthreadidentity`. | existing |
| `syn.write_clipboard` | `syn.write_clipboard(content: string): ()` | Same as `setclipboard`. | existing |
| `syn.queue_on_teleport` | `syn.queue_on_teleport(source: string): ()` | Same as `queue_on_teleport`. | existing |
| `syn.clear_teleport_queue` | `syn.clear_teleport_queue(): ()` | Same as `clearqueueonteleport`. | existing |
| `syn.request` | `syn.request(options: table): table` | Same as `request`. | existing |
| `syn.is_beta` | `syn.is_beta(): boolean` | Always `false` in this build. | existing |
| `syn.crypt` | `syn.crypt: table` | V3 crypto namespace (below); `syn.crypto` is the same table. | existing |
| `syn.secure_call` | `syn.secure_call(callback: function, scriptOrOptions: (Instance \| SecureCallOptions), ...: any): ...any` | Calls a function as the given script, with its environment and identity 2. | existing |
| `syn.protect_gui` | `syn.protect_gui(gui: Instance): ()` | Keeps a GUI alive and hides it from game namecalls. | existing |
| `syn.unprotect_gui` | `syn.unprotect_gui(gui: Instance): ()` | Releases a protected GUI; errors when it is not protected. | existing |
| `syn.create_secure_function` | `syn.create_secure_function(code: string): string` | Wraps source into a secure function body. | existing |
| `syn.run_secure_function` | `syn.run_secure_function(code: string): ()` | Compiles and runs secure source. Aliases: `syn.secrun`, `syn.run_secure_lua`. | existing |
| `syn.trampoline_call` | `syn.trampoline_call(target: function, callstack: {TrampolineFrame}, options: TrampolineOptions, ...: any): (boolean, ...any)` | Calls a function with a spoofed stack and thread options. Alias: `syn.trampolinecall`. | existing |
| `syn.run_on_actor` | `syn.run_on_actor(actor: Actor, source: string, ...: any): boolean` | Same as `runonactor`. | existing |
| `syn.create_comm_channel` | `syn.create_comm_channel(): (number, BindableEvent)` | Same as `createcommchannel`. | existing |
| `syn.get_comm_channel` | `syn.get_comm_channel(id: number): BindableEvent?` | Same as `getcommchannel`. | existing |

### `syn.crypt` (V3 crypto)

| Member | Signature | Description | Status |
| --- | --- | --- | --- |
| `syn.crypt.base64` | `{encode, decode}` | Base64 helpers; also `base64encode`/`base64decode` and the `_` spellings. | existing |
| `syn.crypt.hex` | `hex.encode(data)`, `hex.decode(hex)` | Hex encoding and strict decoding. | existing |
| `syn.crypt.url` | `url.encode(text)`, `url.decode(text)` | URL percent-encoding. | existing |
| `syn.crypt.lz4` | `lz4.compress(data)`, `lz4.decompress(data, size)` | LZ4 shortcuts. | existing |
| `syn.crypt.zstd` | `zstd.compress(data, level?)`, `zstd.decompress(data)` | Zstandard shortcuts. | existing |
| `syn.crypt.generatebytes` | `generatebytes(size: number): string` | Base64 random bytes. | existing |
| `syn.crypt.generatekey` | `generatekey(): string` | Base64 32-byte key. | existing |
| `syn.crypt.random` | `random(size: number): string` | Raw random bytes, 0-1024. | existing |
| `syn.crypt.encrypt` | `encrypt(data: string, key: string, additionalData?: string): string` | Authenticated encryption. | existing |
| `syn.crypt.decrypt` | `decrypt(ciphertext: string, key: string, additionalData?: string): string` | Inverse of `syn.crypt.encrypt`. | existing |
| `syn.crypt.hash` | `hash(data: string, key?: string): string` | BLAKE2b-256, optionally keyed. | existing |
| `syn.crypt.hmac` | `hmac(data: string, key: string): string` | Base64 HMAC-SHA256. | existing |
| `syn.crypt.derive.key` | `derive.key(length: number, key: string, idOrSubkey: (string \| number), context?: string): string` | Key derivation, 1-1024 bytes. | existing |
| `syn.crypt.derive.password` | `derive.password(length: number, password: string, salt: string, modeOrOps: (string \| number), memLimit?: number): string` | PBKDF2 from a password and 16-byte salt. | existing |
| `syn.crypt.user` | `user.encrypt(data, mode, key?)`, `user.decrypt(ciphertext, key?)`, `user.sign(data)`, `user.verify(data, signature)` | Machine/account-bound encryption and signatures; `user.prompt.*` are yielding variants. | existing |
| `syn.crypt.seal` | `seal.keygen()`, `seal.derive(key)`, `seal.encrypt(data, publicKey)`, `seal.decrypt(data, publicKey, secretKey)` | Public-key sealing. | existing |
| `syn.crypt.sign` | `sign.keygen()`, `sign.derive(key)`, `sign.create(data, secretKey)`, `sign.open(data, publicKey)`, `sign.detached.create(data, secretKey)`, `sign.detached.verify(data, signature, publicKey)` | Signed envelopes and detached signatures. | existing |

## Synx (`synx`)

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `synx.NATIVES` | `synx.NATIVES: {string}` | Names of the native functions this build can resolve. | existing |
| `synx.native` | `synx.native(name: string, ...: any): ...any` | Calls a native by name; raises `not supported by this executor: <name>` when unavailable. | existing |
| `synx.has` | `synx.has(name: string): boolean` | True when a native name resolves. | existing |

`synx` also mirrors the debug helpers (`getupvalue`, `getupvalues`, `setupvalue`,
`getconstant`, `getconstants`, `setconstant`, `getproto`, `getprotos`, `getstack`,
`setstack`, `getinfo`).

## Console

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `rconsolecreate` | `rconsolecreate(): ()` | Creates the console window. Alias: `consolecreate`. | existing |
| `rconsoledestroy` | `rconsoledestroy(): ()` | Destroys the console window. Alias: `consoledestroy`. | existing |
| `rconsoleclear` | `rconsoleclear(): ()` | Clears console text. Alias: `consoleclear`. | existing |
| `rconsoleprint` | `rconsoleprint(data: any): ()` | Prints a line; supports `@@COLOR@@` tokens. Alias: `consoleprint`. | existing |
| `rconsolesettitle` | `rconsolesettitle(title: string): ()` | Sets the console title. Aliases: `rconsolename`, `consolesettitle`. | existing |
| `rconsoleinfo` | `rconsoleinfo(data: any): ()` | Prints an info line. Aliases: `consoleinfo`, `consolesinfo`, `rconsole_info`. | existing |
| `rconsolewarn` | `rconsolewarn(data: any): ()` | Prints a warning line. Aliases: `consolewarn`, `rconsole_warn`. | existing |
| `rconsoleerr` | `rconsoleerr(data: any): ()` | Prints an error line. Aliases: `consoleerr`, `consoleerror`, `rconsole_err`, `rconsole_error`, `rconsoleerror`. | existing |
| `rconsoleinput` | `rconsoleinput(): string` | Reads a line; yields until Enter and returns `""` when closed. Alias: `consoleinput`. | existing |
| `rconsoleshow` | `rconsoleshow(): ()` | Shows the console. | existing |
| `rconsolehide` | `rconsolehide(): ()` | Hides the console. | existing |
| `rconsolehidden` | `rconsolehidden(): ()` | Hides the console; Volt documents a boolean query. | partial |
| `rconsoletoggle` | `rconsoletoggle(): ()` | Toggles visibility. | existing |
| `rconsoletop` | `rconsoletop(top?: boolean): ()` | Keeps the console always-on-top. | existing |

## Input

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `keypress` | `keypress(code: number): ()` | Presses a Windows virtual-key code. Aliases: `key_press`. | existing |
| `keyrelease` | `keyrelease(code: number): ()` | Releases a key. Alias: `key_release`. | existing |
| `keyclick` | `keyclick(code: number): ()` | Presses and releases a key. Aliases: `key_click`, `keytap`, `key_tap`. | existing |
| `mouse1press` | `mouse1press(x?: number, y?: number): ()` | Presses the left mouse button. | existing |
| `mouse1click` | `mouse1click(): ()` | Clicks the left button. | existing |
| `mouse1release` | `mouse1release(x?: number, y?: number): ()` | Releases the left button. | existing |
| `mouse2press` | `mouse2press(x?: number, y?: number): ()` | Presses the right button. | existing |
| `mouse2click` | `mouse2click(): ()` | Clicks the right button. | existing |
| `mouse2release` | `mouse2release(x?: number, y?: number): ()` | Releases the right button. | existing |
| `mousemoveabs` | `mousemoveabs(x: number, y: number): ()` | Moves the cursor to absolute coordinates. Alias: `mouse_move_abs`. | existing |
| `mousemoverel` | `mousemoverel(dx: number, dy: number): ()` | Moves the cursor relatively. Alias: `mouse_move_rel`. | existing |
| `mousescroll` | `mousescroll(delta: (number \| boolean), x?: number, y?: number): ()` | Scrolls the wheel; a boolean means forward/back one notch. Alias: `mouse_scroll`. | existing |
| `isrbxactive` | `isrbxactive(): boolean` | True when the game window is focused. Alias: `isgameactive`. | existing |
| `iswindowactive` | `iswindowactive(): boolean` | Native alias of the same window-focus check; volt-gap marks the alias coverage partial. | partial |

## Drawing

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `Drawing.new` | `Drawing.new(kind: string): DrawingObject` | Creates a drawing object (`Square`, `Rectangle`, `Line`, `Circle`, `Text`, `Image`, `Triangle`, `Quad`). | existing |
| `Drawing.Fonts` | `Drawing.Fonts: {UI: 0, System: 1, Plex: 2, Monospace: 3}` | Font ids for text drawings. | existing |
| `DrawingObject:Destroy` | `object:Destroy(): ()` | Removes the drawing. Alias: `Remove`. | existing |
| `isrenderobj` | `isrenderobj(object: any): boolean` | True when the value is a live drawing object. Aliases: `isrenderobject`, `is_render_obj`. | existing |
| `getrenderproperty` | `getrenderproperty(object: DrawingObject, property: string): any` | Reads a drawing property. Alias: `get_render_property`. | existing |
| `setrenderproperty` | `setrenderproperty(object: DrawingObject, property: string, value: any): ()` | Writes a drawing property. Alias: `set_render_property`. | existing |
| `cleardrawcache` | `cleardrawcache(): ()` | Removes every drawing. Alias: `clear_draw_cache`. | existing |
| `DrawingImmediate.GetPaint` | `DrawingImmediate.GetPaint(zIndex?: number): PaintHandle` | A paint handle whose `:Connect(callback)` runs each render frame; `:Disconnect(id)` and `:Clear()` manage connections. | existing |
| `DrawingImmediate` primitives | `Line(from, to, color?, thickness?)`, `Circle(position, radius, color?, thickness?, segments?)`, `FilledCircle(position, radius, color?, segments?)`, `Triangle(a, b, c, color?, filled?, thickness?)`, `FilledTriangle(a, b, c, color?)`, `Rectangle(position, size, color?, filled?, thickness?, rounding?)`, `FilledRectangle(position, size, color?, rounding?)`, `Quad(a, b, c, d, color?, filled?, thickness?)`, `FilledQuad(a, b, c, d, color?)`, `Text(position, text, color?, size?)`, `OutlinedText(position, text, color?, outlineColor?, size?)` | Immediate-mode frame primitives; callable only inside a paint callback. | existing |
| `DrawingImmediate.Fonts` | `DrawingImmediate.Fonts: {Default: 0, SansSerif: 1, Monospace: 2, UI: 3, Code: 4}` | Font ids for immediate text. | existing |

Drawing properties (read/write on the object): `Visible`, `ZIndex`,
`Transparency`, `Color`, `Position`, `Size`, `Thickness`, `Filled`, `Text`,
`TextColor`, `TextSize`, `TextBounds`, `Center`, `Outline`, `OutlineColor`,
`Font`, `From`, `To`, `Radius`, `NumSides`, `PointA`, `PointB`, `PointC`,
`PointD`, `Data`, plus the read-only `__OBJECT_EXISTS`.

## Regex

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `Regex.new` | `Regex.new(pattern: string): Regex` | Compiles a pattern; invalid patterns raise. |
| `Regex:Match` | `regex:Match(text: string): {Captures: {string}}?` | First match and captures, or `nil`. |
| `Regex:Replace` | `regex:Replace(text: string, replacement: string): string` | Replaces every match. |
| `Regex.Escape` | `Regex.Escape(text: string): string` | Escapes a literal string for use as a pattern. |

## MessageBox

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `MessageBox.new` | `MessageBox.new(options?: {Title?: string, Text?: string, Icon?: string, Buttons?: table, Callback?: function, Yield?: boolean, Duration?: number}): MessageBox` | Creates a message box object. Also `MessageBox.New`. |
| `MessageBox:OnChoice` | `box:OnChoice(callback: function): ()` | Registers the choice callback. |
| `MessageBox:Show` | `box:Show(): ()` | Shows the box; yields unless `Yield = false`. |
| `MessageBox:Close` | `box:Close(): ()` | Delivers `"ForceClosed"` once. |
| `MessageBox.Icons` | `MessageBox.Icons: {Error, Question, Warning, Information}` | Icon names accepted by `Icon`. |

---

## Not exposed

Per `.build/tmp/volt-gap.md`, these Volt surfaces have no implementation here:
`oth.hook`/`oth.unhook` and the hook-thread helpers, `net.is_available`/`net.send`/
`net.receive`/`ChannelId:GetEnumItems`, actor state events
(`on_actor_added`, `on_actor_state_created`), and `DrawFont.Register` /
`font:GetTextBounds`. They are absent, not stubs.
