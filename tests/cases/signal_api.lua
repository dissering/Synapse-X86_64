-- signal.WRAPPER contract. The connection functions moved to native::signal;
-- this stub keeps the remaining namecall guard block exercised offline.
local passed, failed = 0, 0
local function check(name, condition, detail)
    if condition then passed += 1 else failed += 1; print("FAIL " .. name .. " " .. tostring(detail or "")) end
end

local env = {}
function getgenv() return env end

local reported = {}
env.__synx_report_error_raw = function(kind, source, message, trace)
    reported[#reported + 1] = { kind = kind, source = source, message = message, trace = trace }
end

local guarded_callbacks = setmetatable({}, { __mode = "k" })
local original_callbacks = setmetatable({}, { __mode = "k" })
local executor = false

local function report_callback(failure)
    local text_ok, text = pcall(tostring, failure)
    local message = text_ok and text or "unknown error"
    local trace = message
    if type(debug) == "table" and type(debug.traceback) == "function" then
        local ok, traced = pcall(debug.traceback, message, 2)
        if ok and type(traced) == "string" and #traced > 0 then trace = traced end
    end
    local report = rawget(getgenv(), "__synx_report_error_raw")
    if type(report) == "function" then
        pcall(report, "runtime", "Synapse X User Script", message, trace)
    else
        pcall(warn, "[Synapse X] Runtime Error\n" .. trace)
    end
    return message
end

function __synx_signal_executor_caller_raw()
    return executor and checkcaller() == true
end

function __synx_signal_guard_callback_raw(callback)
    if type(callback) ~= "function" then return callback end
    local guarded = guarded_callbacks[callback]
    if guarded ~= nil then return guarded end
    guarded = function(...)
        return xpcall(callback, report_callback, ...)
    end
    guarded_callbacks[callback] = guarded
    original_callbacks[guarded] = callback
    return guarded
end

-- The do-block resolves checkcaller dynamically.
local caller = false
function checkcaller() return caller end

local heartbeat_metatable = { __namecall = function() end }
local heartbeat = setmetatable({}, heartbeat_metatable)
local run_service = { Heartbeat = heartbeat }
game = {
    GetService = function(_, name)
        if name == "RunService" then return run_service end
        error("unexpected service " .. tostring(name))
    end,
}
function getrawmetatable(object) return getmetatable(object) end

local current_method = nil
function getnamecallmethod() return current_method end
local installed = nil
local dispatched = {}
function hookmetamethod(object, method, replacement)
    installed = { object = object, method = method, replacement = replacement }
    return function(self, ...)
        dispatched[#dispatched + 1] = { self = self, arguments = table.pack(...) }
        return "original", ...
    end
end

-- Lua stub of the signal __namecall guard install block that now lives in
-- native/signal.rs. The signal_api case injects this so the old contract
-- stays exercised offline.
local guard_signal_callback = __synx_signal_guard_callback_raw
local executor_caller = __synx_signal_executor_caller_raw
do
    local sample_ok, sample = pcall(function() return game:GetService("RunService").Heartbeat end)
    local sample_metatable
    if sample_ok then
        pcall(function() sample_metatable = getrawmetatable(sample) end)
    end
    if type(sample_metatable) == "table"
        and type(rawget(sample_metatable, "__namecall")) == "function"
        and type(hookmetamethod) == "function" and type(getnamecallmethod) == "function" then
        local original
        local hooked, previous = pcall(hookmetamethod, sample, "__namecall", function(self, ...)
            local method = getnamecallmethod()
            if (method == "Connect" or method == "Once" or method == "ConnectParallel")
                and executor_caller() then
                local arguments = table.pack(...)
                if type(arguments[1]) == "function" then
                    arguments[1] = guard_signal_callback(arguments[1])
                end
                return original(self, table.unpack(arguments, 1, arguments.n))
            end
            return original(self, ...)
        end)
        if hooked and type(previous) == "function" then
            original = previous
        else
            local report = rawget(getgenv(), "__synx_report_error_raw")
            if type(report) == "function" then
                pcall(report, "internal", "Synapse X Executor",
                    "signal callback guard unavailable: " .. tostring(previous), "")
            end
        end
    end
end

check("hook installed", installed ~= nil and installed.object == heartbeat
    and installed.method == "__namecall" and type(installed.replacement) == "function")

local function namecall(method, ...)
    current_method = method
    local replacement = installed.replacement
    local results = table.pack(replacement(heartbeat, ...))
    current_method = nil
    return table.unpack(results, 1, results.n)
end

-- Executor Connect calls get their callback guarded exactly once.
caller, executor = true, true
local callback = function(value) return "callback", value end
namecall("Connect", callback)
local first = dispatched[#dispatched]
check("connect dispatched", first ~= nil and first.arguments.n == 1)
local guarded = first and first.arguments[1]
check("callback guarded", type(guarded) == "function" and guarded ~= callback)
check("guarded is cached", guarded_callbacks[callback] == guarded)
check("guarded maps back", original_callbacks[guarded] == callback)
namecall("Once", callback)
check("same guarded closure reused", dispatched[#dispatched].arguments[1] == guarded)

-- The guarded closure reports errors and returns xpcall's shape.
local guarded_error = __synx_signal_guard_callback_raw(function() error("boom-callback") end)
local ok, message = guarded_error()
check("guarded reports failure", ok == false and string.find(message, "boom-callback", 1, true) ~= nil,
    message)
check("error ring got the report", #reported == 1 and reported[1].kind == "runtime"
    and string.find(reported[1].message, "boom-callback", 1, true) ~= nil, reported[1] and reported[1].message)
local guarded_value = __synx_signal_guard_callback_raw(function(v) return v end)
local ok2, value = guarded_value(7)
check("guarded forwards results", ok2 == true and value == 7)

-- Non-executor callers and non-Connect methods pass through untouched.
caller, executor = false, true
namecall("Connect", callback)
check("foreign caller not guarded", dispatched[#dispatched].arguments[1] == callback)
caller, executor = true, false
namecall("Connect", callback)
check("non-executor caller not guarded", dispatched[#dispatched].arguments[1] == callback)
caller, executor = true, true
namecall("Fire", callback)
check("non-connect method not guarded", dispatched[#dispatched].arguments[1] == callback)
namecall("ConnectParallel", callback)
check("connect parallel is guarded", dispatched[#dispatched].arguments[1] == guarded)

-- Non-function arguments are left alone.
namecall("Connect", "not a function")
check("non-function argument untouched", dispatched[#dispatched].arguments[1] == "not a function")

print(string.format("RESULT passed=%d failed=%d", passed, failed))
if failed > 0 then error("signal tests failed") end
