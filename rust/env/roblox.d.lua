--!nolint
--[[
Roblox-side declarations for the guest API the environment touches.

Kept local instead of pulling the whole Roblox API dump: only the engine types
rust/env/init.lua actually names are declared, as opaque shapes. Written in the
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
