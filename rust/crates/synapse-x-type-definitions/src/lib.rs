//! Lua type definitions for the executor surface, owned by Rust.
//!
//! These were checked in as `.d.lua` files (`rust/env/api.d.lua`,
//! `rust/env/roblox.d.lua`, `tests/luau/roblox_stubs.d.lua`). Tooling that
//! needs the files - luau-lsp strict analysis, editor completion sync - calls
//! [`materialize`] or runs the `materialize-definitions` binary, which writes
//! them under `.build/generated-definitions/`, an ignored directory.
//!
//! The text is stored with LF line endings. `api.d.lua` was checked out with
//! CRLF, so [`materialize`] restores it; the generated files are byte-identical
//! to the retired ones and the test below pins their SHA-256.

use std::borrow::Cow;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// `api.d.lua`: the executor environment's declared surface (sUNC).
pub const API_DEFINITIONS: &str = r#"--!nolint
--[[
Type definitions for the Synapse X executor environment (sUNC surface).

Feed to luau-lsp / luau-analyze with --definitions so editor completions and type
checks match the executor surface. Written in the dialect luau-lsp's
definitions parser accepts: `type` aliases, `declare NAME: TYPE`, and
`declare function NAME(...)`.

Every function below either has an honest implementation in the executor
environment or raises "not supported by this executor: <name>" when its native
is absent.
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

-- Native Instance helpers installed before the environment runs.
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

-- Deprecated compatibility alias for syn; use syn.native / syn.has.
declare synx: {
    NATIVES: { string },
    native: (name: string, ...any) -> ...any,
    has: (name: string) -> boolean,
}

declare syn: {
    native: (name: string, ...any) -> ...any,
    has: (name: string) -> boolean,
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

-- The executor-owned memory namespace (also reachable as `mem`). Addresses
-- must belong to committed pages of the game module or of an allocation made
-- through memory.alloc / memory.alloc_near. Failures return nil or false.
type MemoryRegion = {
    base: number,
    size: number,
    protect: string,
    state: string,
    type: string,
}

type MemoryProperty = {
    address: number,
    offset: number,
    size: number,
    type: string,
    writable: boolean,
}

type MemoryApi = {
    read: (address: number, kind: string) -> number?,
    write: (address: number, value: number, kind: string) -> boolean,
    readstring: (address: number, length: number?) -> string?,
    writestring: (address: number, text: string) -> boolean,
    readbytes: (address: number, length: number) -> string?,
    writebytes: (address: number, data: string) -> boolean,
    readbool: (address: number) -> boolean?,
    readfloat: (address: number) -> number?,
    readvector2: (address: number) -> Vector2?,
    readvector3: (address: number) -> Vector3?,
    deref: (address: number) -> number?,
    resolve: (base: number, offsets: { number }) -> number?,
    scan: (pattern: string, start: number?, size: number?, range_end: number?) -> { number }?,
    scan_one: (pattern: string, start: number?, size: number?, range_end: number?) -> number?,
    scan_string: (text: string, start: number?, size: number?, range_end: number?) -> { number }?,
    scan_pointer: (value: number, start: number?, size: number?, range_end: number?) -> { number }?,
    parse_pattern: (pattern: string) -> number?,
    regions: () -> { MemoryRegion },
    alloc: (size: number, protection: string?) -> number?,
    alloc_near: (address: number, size: number, protection: string?) -> number?,
    free: (address: number) -> boolean,
    protect: (address: number, size: number, protection: string) -> string?,
    getprotect: (address: number) -> string?,
    query: (address: number) -> MemoryRegion?,
    valid: (address: number) -> boolean,
    flush: (address: number, size: number) -> boolean,
    patch_pointer: (slot: number, replacement: (...any) -> ...any) -> number?,
    restore_pointer: (token: number) -> boolean,
    patch_bytes: (address: number, values: { number }) -> boolean,
    nop: (address: number, count: number) -> boolean,
    mark_cfg: (address: number) -> boolean,
    getaddress: (instance: Instance) -> number?,
    getproperty: (instance: Instance, name: string) -> MemoryProperty?,
    classof: (address: number) -> string?,
    parent: (address: number) -> number?,
    align: (address: number, alignment: number) -> number?,
    hexdump: (address: number, length: number) -> string?,
    tohex: (values: { number }) -> string?,
    fromhex: (text: string) -> { number }?,
}

declare memory: MemoryApi
declare mem: MemoryApi
"#;

/// `roblox.d.lua`: Roblox engine types the guest API touches.
pub const ROBLOX_DEFINITIONS: &str = r#"--!nolint
--[[
Roblox-side declarations for the guest API the environment touches.

Kept local instead of pulling the whole Roblox API dump: only the engine types
the executor environment actually names are declared, as opaque shapes. Written in the
dialect luau-lsp's definitions parser accepts (`type` aliases, `declare NAME: TYPE`,
`declare function NAME(...)`, variadic parameters as `...: any`).
]]

type Vector2 = { X: number, Y: number }
type Vector3 = { X: number, Y: number, Z: number }
type Color3 = { R: number, G: number, B: number }
type CFrame = { X: number, Y: number, Z: number }

type Instance = {
    Name: string,
    ClassName: string,
    Parent: Instance?,
    IsA: (self: Instance, className: string) -> boolean,
    FindFirstChild: (self: Instance, name: string) -> Instance?,
    GetChildren: (self: Instance) -> { Instance },
    GetDescendants: (self: Instance) -> { Instance },
    Destroy: (self: Instance) -> (),
}

type RBXScriptSignal = {
    Connect: (self: RBXScriptSignal, callback: (...any) -> ...any) -> any,
    Once: (self: RBXScriptSignal, callback: (...any) -> ...any) -> any,
    Wait: (self: RBXScriptSignal) -> ...any,
}

type BasePart = {
    Position: Vector3,
    CFrame: CFrame,
    Anchored: boolean,
}

type ProximityPrompt = {
    HoldDuration: number,
    Enabled: boolean,
    Triggered: RBXScriptSignal,
    InputHoldBegin: (self: ProximityPrompt) -> (),
    InputHoldEnd: (self: ProximityPrompt) -> (),
}

type DataModel = {
    PlaceId: number,
    GameId: number,
    GetService: (self: DataModel, name: string) -> any,
    FindService: (self: DataModel, name: string) -> any?,
    FindFirstChild: (self: DataModel, name: string) -> Instance?,
    GetDescendants: (self: DataModel) -> { Instance },
}

type Workspace = {
    Gravity: number,
}

declare game: DataModel
declare workspace: Workspace
declare Instance: { new: (className: string, parent: Instance?) -> Instance }
declare typeof: (value: any) -> string
declare load: (source: string, chunkName: string?) -> ((...any) -> ...any)?

declare task: {
    wait: (duration: number?) -> number,
    spawn: (callback: (...any) -> ...any, ...any) -> thread,
    defer: (callback: (...any) -> ...any, ...any) -> thread,
    delay: (duration: number, callback: (...any) -> ...any, ...any) -> thread,
}
"#;

/// `roblox_stubs.d.lua`: minimal Roblox stubs for offline strict analysis.
pub const ROBLOX_STUBS: &str = r#"-- Minimal Roblox type stubs for offline strict analysis of rust/env/api.d.lua.
type Instance = any
type LuaSourceContainer = any
type RBXScriptSignal = any
type BasePart = any
type ProximityPrompt = any
type BindableEvent = any
type Color3 = any
type Vector2 = any
type Vector3 = any
"#;

/// File name, LF-stored text, and whether the retired file used CRLF.
const FILES: [(&str, &str, bool); 3] = [
    ("api.d.lua", API_DEFINITIONS, true),
    ("roblox.d.lua", ROBLOX_DEFINITIONS, false),
    ("roblox_stubs.d.lua", ROBLOX_STUBS, false),
];

fn contents(text: &'static str, crlf: bool) -> Cow<'static, str> {
    if crlf {
        Cow::Owned(text.replace('\n', "\r\n"))
    } else {
        Cow::Borrowed(text)
    }
}

/// The text of `api.d.lua`, byte-identical to the retired file.
pub fn api_definitions() -> Cow<'static, str> {
    contents(API_DEFINITIONS, true)
}

/// The text of `roblox.d.lua`, byte-identical to the retired file.
pub fn roblox_definitions() -> Cow<'static, str> {
    contents(ROBLOX_DEFINITIONS, false)
}

/// The text of `roblox_stubs.d.lua`, byte-identical to the retired file.
pub fn roblox_stubs() -> Cow<'static, str> {
    contents(ROBLOX_STUBS, false)
}

/// The ignored build directory tooling reads the generated files from.
pub fn default_directory() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .join(".build/generated-definitions")
}

/// Writes every definition into `directory`, creating it when needed.
pub fn materialize(directory: impl AsRef<Path>) -> io::Result<()> {
    let directory = directory.as_ref();
    fs::create_dir_all(directory)?;
    for (file_name, text, crlf) in FILES {
        fs::write(directory.join(file_name), contents(text, crlf).as_bytes())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};

    /// SHA-256 of the files as they were checked in. A changed definition is a
    /// deliberate act: update the text and this pin together.
    const EXPECTED: [(&str, &str); 3] = [
        ("api.d.lua", "14b21859e5f3cdb6ed32d7e5b9f3d0ea1e0db98bcff81b19bfd032ab94b39ca2"),
        ("roblox.d.lua", "8f1bcc7ad58aef4518ea87bb7b366e28fe60bcd18863f328c2b35220086c0566"),
        ("roblox_stubs.d.lua", "b024ecf0eb1106ded5bd31f8c8a038cc0cd07586c61c254ab15019501758f45a"),
    ];

    fn sha256(bytes: &[u8]) -> String {
        Sha256::digest(bytes)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect()
    }

    #[test]
    fn materialized_definitions_are_byte_identical() {
        let directory = default_directory();
        materialize(&directory).expect("materialize definitions");
        for (file_name, expected) in EXPECTED {
            let bytes = fs::read(directory.join(file_name)).expect("read generated definition");
            assert_eq!(sha256(&bytes), expected, "{file_name} is not byte-identical");
        }
    }

    #[test]
    fn accessors_match_the_materialized_files() {
        let directory = default_directory();
        materialize(&directory).expect("materialize definitions");
        for (file_name, text, crlf) in FILES {
            let generated = fs::read_to_string(directory.join(file_name)).expect("read generated definition");
            assert_eq!(generated, contents(text, crlf));
        }
    }
}