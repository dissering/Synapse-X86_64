--!nolint
--[[
Type definitions for the Synapse X executor environment (sUNC surface).

Feed to luau-lsp / luau-analyze with --definitions so editor completions and type
checks match what rust/env/init.lua publishes. Written in the dialect luau-lsp's
definitions parser accepts: `type` aliases, `declare NAME: TYPE`, and
`declare function NAME(...)`.

Every function below either has an honest implementation in init.lua or raises
"not supported by this executor: <name>" when its native is absent.
]]

type DrawingObject = {
    Visible: boolean,
    ZIndex: number,
    Transparency: number,
    Color: Color3,
    Position: Vector2,
    Size: Vector2,
    Thickness: number,
    Filled: boolean,
    Text: string,
    TextColor: Color3,
    TextSize: number,
    Center: boolean,
    Outline: boolean,
    Remove: (self: DrawingObject) -> (),
    Destroy: (self: DrawingObject) -> (),
}

type RequestOptions = {
    Url: string,
    Method: string?,
    Headers: { [string]: string }?,
    Cookies: { [string]: string }?,
    Body: string?,
}

type RequestResponse = {
    Success: boolean,
    StatusCode: number,
    StatusMessage: string?,
    Headers: { [string]: string }?,
    Cookies: { [string]: string }?,
    Body: string?,
}

type SecureCallOptions = {
    Script: LuaSourceContainer,
    Environment: { [any]: any }?,
    LineNumber: number?,
}

type TrampolineFrame = {
    currentline: number?,
    func: ((...any) -> ...any)?,
    source: string?,
    name: string?,
    numparams: number?,
    is_vararg: boolean?,
}

type TrampolineOptions = {
    script: LuaSourceContainer?,
    identity: number?,
    env: { [any]: any }?,
    thread: thread?,
}

-- Native Instance helpers installed before init.lua runs.
declare function __synapse_cloneref_raw(instance: Instance): Instance
declare function __synapse_compareinstances_raw(a: Instance, b: Instance): boolean
declare crypt: any

declare function identifyexecutor(): (string, string)
declare function getexecutorname(): (string, string)
declare function gethwid(): string
declare function getfps(): number

declare function getgenv(): { [string]: any }
declare function getrenv(): { [string]: any }
declare function getreg(): { [string]: any }
declare function getgc(includeTables: boolean?): { any }
declare function filtergc(kind: string, options: { [string]: any }, returnOne: boolean?): any

declare function checkcaller(): boolean
declare function iscclosure(callback: (...any) -> ...any): boolean
declare function islclosure(callback: (...any) -> ...any): boolean
declare function isexecutorclosure(callback: (...any) -> ...any): boolean
declare function clonefunction(callback: (...any) -> ...any): (...any) -> ...any
declare function newcclosure(callback: (...any) -> ...any): (...any) -> ...any
declare function hookfunction(target: (...any) -> ...any, replacement: (...any) -> ...any): (...any) -> ...any
declare function restorefunction(target: (...any) -> ...any): ()
declare function isfunctionhooked(target: (...any) -> ...any): boolean
declare function hookmetamethod(object: any, method: string, replacement: (...any) -> ...any): (...any) -> ...any
declare function getrawmetatable(object: any): { [any]: any }
declare function setrawmetatable(object: any, metatable: { [any]: any }?): any
declare function isreadonly(object: any): boolean
declare function setreadonly(object: any, readonly: boolean): ()
declare function getnamecallmethod(): string
declare function getfunctionhash(callback: (...any) -> ...any): string
declare function loadstring(source: string, chunkName: string?): (...any) -> ...any

declare function getscripts(): { Instance }
declare function getrunningscripts(): { Instance }
declare function getloadedmodules(): { Instance }
declare function getscriptbytecode(script: Instance): string
declare function dumpstring(script: Instance): string
declare function getscriptclosure(script: Instance): (...any) -> ...any
declare function getscripthash(script: Instance): string
declare function getsenv(script: Instance): { [string]: any }
declare function getcallingscript(): Instance?
declare function getscriptfromthread(thread: thread): Instance?

declare function getconnections(signal: RBXScriptSignal): { any }
declare function firesignal(signal: RBXScriptSignal, ...: any): ()
declare function replicatesignal(signal: RBXScriptSignal, ...: any): ()
declare function fireclickdetector(detector: Instance, distance: number?, event: string?): ()
declare function firetouchinterest(part: BasePart, target: Instance, toggle: boolean?): ()
declare function fireproximityprompt(prompt: ProximityPrompt, amount: number?): boolean

declare function gethui(): Instance
declare function createcommchannel(): (number, BindableEvent)
declare function getcommchannel(id: number): BindableEvent?
declare function getinstances(): { Instance }
declare function getnilinstances(): { Instance }
declare function getcallbackvalue(instance: Instance, property: string): (...any) -> ...any
declare function cloneref(instance: Instance): Instance
declare function compareinstances(a: Instance, b: Instance): boolean

declare function gethiddenproperty(instance: Instance, property: string): (any, boolean)
declare function sethiddenproperty(instance: Instance, property: string, value: any): boolean
declare function isscriptable(instance: Instance, property: string): boolean
declare function setscriptable(instance: Instance, property: string, scriptable: boolean): ()
declare function getthreadidentity(): number
declare function setthreadidentity(identity: number): ()

declare function readfile(path: string): string
declare function writefile(path: string, contents: string): ()
declare function appendfile(path: string, contents: string): ()
declare function isfile(path: string): boolean
declare function isfolder(path: string): boolean
declare function makefolder(path: string): ()
declare function delfile(path: string): ()
declare function delfolder(path: string): ()
declare function listfiles(path: string): { string }
declare function getfilesize(path: string): number
declare function renamefile(old_path: string, new_path: string): ()
declare function movefile(old_path: string, new_path: string): ()
declare function loadfile(path: string): (...any) -> ...any
declare function getcustomasset(path: string): string
declare function getsynasset(path: string): string

declare function base64encode(data: string): string
declare function base64decode(data: string): string
declare function lz4compress(data: string): string
declare function lz4decompress(data: string, size: number): string

declare function request(options: RequestOptions): RequestResponse
declare function http_request(options: RequestOptions): RequestResponse
declare function setclipboard(text: string): ()
declare function toclipboard(text: string): ()
declare function getclipboard(): string

declare function setfflag(name: string, value: string): ()
declare function getfflag(name: string): string
declare function queue_on_teleport(source: string): ()
declare function queueonteleport(source: string): ()
declare function saveinstance(path: string): ()
declare function decompile(script: Instance): string
declare function decompile_bytecode(bytecode: string, script_name: string?, encode_key: number?): string

declare function cleardrawcache(): ()
declare function isrenderobj(object: any): boolean
declare function getrenderproperty(object: any, property: string): any
declare function setrenderproperty(object: any, property: string, value: any): ()

declare Drawing: {
    new: (kind: string) -> DrawingObject,
}

declare elixir: {
    NATIVES: { string },
    native: (name: string, ...any) -> ...any,
    has: (name: string) -> boolean,
}

declare syn: {
    cache_replace: (obj: Instance, replacement: Instance) -> (),
    cache_invalidate: (obj: Instance) -> (),
    set_thread_identity: (identity: number) -> (),
    get_thread_identity: () -> number,
    is_cached: (obj: Instance) -> boolean,
    write_clipboard: (content: string) -> (),
    queue_on_teleport: (code: string) -> (),
    clear_teleport_queue: () -> (),
    protect_gui: (gui: Instance) -> (),
    unprotect_gui: (gui: Instance) -> (),
    is_beta: () -> boolean,
    crypt: any,
    crypto: any,
    request: (options: RequestOptions) -> RequestResponse,
    secure_call: (callback: (...any) -> ...any, scriptOrOptions: (LuaSourceContainer | SecureCallOptions), ...any) -> ...any,
    create_secure_function: (code: string) -> string,
    run_secure_function: (code: string) -> (),
    secrun: (code: string) -> (),
    run_secure_lua: (code: string) -> (),
    trampoline_call: (target: (...any) -> ...any, callstack: { TrampolineFrame }, options: TrampolineOptions, ...any) -> (boolean, ...any),
    run_on_actor: (actor: Instance, source: string, ...any) -> (boolean, any),
    create_comm_channel: () -> (number, BindableEvent),
    get_comm_channel: (id: number) -> BindableEvent?,
}
