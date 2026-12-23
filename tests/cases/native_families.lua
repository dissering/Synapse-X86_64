-- Offline stubs for the reflection, proximity-prompt and closure families.
-- The runtime versions are native now; this keeps the old Lua contracts
-- exercised by the harness.
local passed, failed = 0, 0
local function check(name, condition, detail)
    if condition then passed += 1 else failed += 1; print("FAIL " .. name .. " " .. tostring(detail or "")) end
end

local env = {}
function getgenv() return env end
function typeof(value)
    if type(value) == "table" and value.__instance then return "Instance" end
    return type(value)
end

------------------------------------------------------------------------
-- proximity prompt get/set
------------------------------------------------------------------------
do
    local prompt = { __instance = true, ClassName = "ProximityPrompt", HoldDuration = 4 }
    local function getproximitypromptduration(prompt)
        if typeof(prompt) ~= "Instance" then return 0 end
        if prompt.ClassName ~= "ProximityPrompt" then return 0 end
        local duration = prompt.HoldDuration
        if type(duration) ~= "number" then return 0 end
        return duration
    end
    local function setproximitypromptduration(prompt, duration)
        if typeof(prompt) ~= "Instance" or type(duration) ~= "number" then return end
        if prompt.ClassName ~= "ProximityPrompt" then return end
        prompt.HoldDuration = duration
    end
    check("prompt duration", getproximitypromptduration(prompt) == 4)
    setproximitypromptduration(prompt, 9)
    check("prompt set", prompt.HoldDuration == 9)
    check("prompt rejects non-instance", getproximitypromptduration({}) == 0)
    setproximitypromptduration({ __instance = true, ClassName = "Part" }, 5)
end

------------------------------------------------------------------------
-- reflection conveniences
------------------------------------------------------------------------
do
    local hidden = {
        PhysicalConfigData = "pcd",
        SimulationRadius = 12,
        MaximumSimulationRadius = 34,
    }
    function gethiddenproperty(_, property) return hidden[property] end
    function base64encode(value) return "b64:" .. value end
    local function getpcd(instance)
        assert(typeof(instance) == "Instance", "getpcd expects an Instance")
        return gethiddenproperty(instance, "PhysicalConfigData")
    end
    local function getbspval(instance, property)
        assert(typeof(instance) == "Instance", "getbspval expects an Instance")
        if property ~= nil then assert(type(property) == "string", "getbspval expects a property string") end
        local value, hidden_value = gethiddenproperty(instance, property or "PhysicalConfigData")
        if type(value) == "string" then value = base64encode(value) end
        return value, hidden_value
    end
    local instance = { __instance = true }
    check("getpcd", getpcd(instance) == "pcd")
    local value, hidden_value = getbspval(instance)
    check("getbspval encodes strings", value == "b64:pcd")
    local player = { __instance = true }
    function gethiddenproperty(_, property)
        if property == "SimulationRadius" then return 12 end
        if property == "MaximumSimulationRadius" then return 34 end
    end
    local radius, maximum = 1000, 1000
    local radius_ok, first = pcall(gethiddenproperty, player, "SimulationRadius")
    if radius_ok and type(first) == "number" then radius = first end
    local max_ok, second = pcall(gethiddenproperty, player, "MaximumSimulationRadius")
    if max_ok and type(second) == "number" then maximum = second end
    check("simulation radius", radius == 12 and maximum == 34)
end

------------------------------------------------------------------------
-- thread and closure helpers
------------------------------------------------------------------------
do
    local thread = coroutine.create(function() end)
    function gettenv(target)
        if target == thread then return env end
        return {}
    end
    local script_environment = {}
    function getfenv(level)
        if level == 0 then return script_environment end
        return {}
    end
    local function isexecutorthread(target)
        if target == nil then target = coroutine.running() end
        assert(type(target) == "thread", "isexecutorthread expects a thread")
        local ok, environment = pcall(gettenv, target)
        if not ok or type(environment) ~= "table" then return false end
        return rawequal(environment, getfenv(0)) or rawequal(environment, getgenv())
    end
    check("executor thread by env", isexecutorthread(thread) == true)
    check("executor thread rejects non-thread", not pcall(isexecutorthread, 5))

    local wrapped_originals = setmetatable({}, { __mode = "k" })
    local function previous_newcclosure(callback)
        local wrapper = setmetatable({ original = callback }, { __tostring = function() return "wrapper" end })
        wrapped_originals[wrapper] = callback
        return wrapper
    end
    local function newcclosure(callback, name)
        assert(type(callback) == "function", "newcclosure expects a function")
        local result = previous_newcclosure(callback, name)
        if type(result) == "table" and result ~= callback then
            if type(name) == "string" then result.name = name end
        end
        return result
    end
    local function getwrappedoriginal(value)
        if type(value) ~= "table" then return nil end
        return wrapped_originals[value]
    end
    local function setname(callback, name)
        assert(type(callback) == "table", "setname expects a function")
        assert(type(name) == "string", "setname expects a string name")
        callback.name = name
        return nil
    end
    local callback = function() end
    local wrapped = newcclosure(callback, "named")
    check("newcclosure wraps", wrapped ~= callback and wrapped.name == "named")
    check("getwrappedoriginal", getwrappedoriginal(wrapped) == callback)
    check("getwrappedoriginal rejects", getwrappedoriginal(5) == nil)
    setname(wrapped, "renamed")
    check("setname", wrapped.name == "renamed")
    check("setname validates", not pcall(setname, wrapped, 5))

    local identify = function() return "Synapse X", "1.0" end
    local rewrapped = newcclosure(identify, "identifyexecutor")
    check("rewrap keeps original", getwrappedoriginal(rewrapped) == identify)
    rawset(env, "identifyexecutor", rewrapped)
    check("rewrap published", env.identifyexecutor == rewrapped)
end

------------------------------------------------------------------------
-- event members, hidden UI, current actor
------------------------------------------------------------------------
do
    local signal = { __signal = true }
    local instance = { __instance = true, Changed = signal }
    local previous_typeof = typeof
    typeof = function(value)
        if type(value) == "table" and value.__signal then return "RBXScriptSignal" end
        return previous_typeof(value)
    end
    local function geteventmember(instance, eventName)
        assert(typeof(instance) == "Instance", "geteventmember expects an Instance")
        assert(type(eventName) == "string", "geteventmember expects a property string")
        local value = instance[eventName]
        if typeof(value) ~= "RBXScriptSignal" then error("member is not an event", 2) end
        return value
    end
    check("event member", geteventmember(instance, "Changed") == signal)
    local ok, reason = pcall(geteventmember, instance, "Name")
    check("event member rejects non-event", not ok
        and string.find(reason, "member is not an event", 1, true) ~= nil)
    check("event member validates instance", not pcall(geteventmember, {}, "Changed"))
    typeof = previous_typeof

    local thread = coroutine.create(function() end)
    local actor = { __instance = true }
    local original_running = coroutine.running
    local original_getactor = getactorfromthread
    coroutine.running = function() return thread end
    getactorfromthread = function(target)
        if target == thread then return actor end
        error("bad thread")
    end
    local function getcurrentactor()
        local ok, value = pcall(getactorfromthread, coroutine.running())
        if ok then return value end
        return nil
    end
    check("current actor", getcurrentactor() == actor)
    getactorfromthread = function() error("no actor") end
    check("current actor error is nil", getcurrentactor() == nil)
    coroutine.running = original_running
    getactorfromthread = original_getactor

    local core = { __instance = true, ClassName = "CoreGui" }
    local children = {}
    local function new_instance(class)
        local object = { __instance = true, ClassName = class, Parent = nil }
        children[#children + 1] = object
        return object
    end
    local local_game = { GetService = function(_, name)
        if name == "CoreGui" then return core end
        error("unexpected service")
    end }
    local hidden_ui_holder
    local function gethui()
        local service = local_game:GetService("CoreGui")
        if hidden_ui_holder and hidden_ui_holder.Parent == service then return hidden_ui_holder end
        hidden_ui_holder = new_instance("ScreenGui")
        hidden_ui_holder.Name = "Synapse X Hidden UI"
        hidden_ui_holder.ResetOnSpawn = false
        hidden_ui_holder.Parent = service
        return hidden_ui_holder
    end
    local first = gethui()
    check("hidden ui created", first.ClassName == "ScreenGui" and first.Parent == core
        and first.ResetOnSpawn == false)
    check("hidden ui reused", gethui() == first and #children == 1)
    first.Parent = nil
    local second = gethui()
    check("hidden ui recreated after unparent", second ~= first and #children == 2)
end

print(string.format("RESULT passed=%d failed=%d", passed, failed))
if failed > 0 then error("native family tests failed") end
