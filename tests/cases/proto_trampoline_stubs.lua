-- Lua stub of the trampoline block that now lives in native/proto_hook_env.rs.
-- The trampoline_api case injects this so the old contract stays exercised.
local raw_getthreadidentity = getthreadidentity
local raw_setthreadidentity = setthreadidentity
local raw_checkcaller = checkcaller
local raw_getcallingscript = getcallingscript
local raw_getscriptfromthread = getscriptfromthread
local raw_gettenv = gettenv
local raw_get_thread_identity_thread = rawget(getgenv(), "__synapse_getthreadidentity_thread_raw")
local raw_coroutine_running = coroutine.running
function __synx_bind_trampoline_raw(shared)
    local bind = rawget(getgenv(), "__synx_bind_getfenv_trampoline_raw")
    if type(bind) == "function" then bind(shared) end
    if type(shared.threads) ~= "table" then
        shared.threads = setmetatable({}, { __mode = "k" })
    end
    if type(shared.active_for_thread) ~= "function" then
        shared.active_for_thread = function()
            local thread = raw_coroutine_running()
            if thread ~= nil then return rawget(shared.threads, thread) end
            return rawget(shared, "active")
        end
    end
end
local trampoline_shared = rawget(getgenv(), "__synx_trampoline_shared")
if type(trampoline_shared) ~= "table" then
    trampoline_shared = {}
    rawset(getgenv(), "__synx_trampoline_shared", trampoline_shared)
end
__synx_bind_trampoline_raw(trampoline_shared)
local current_trampoline_active = trampoline_shared.active_for_thread
function getthreadidentity()
    local active = current_trampoline_active()
    if active ~= nil and active.identity ~= nil then return active.identity end
    return raw_getthreadidentity()
end
getidentity, getthreadcontext = getthreadidentity, getthreadidentity
function checkcaller()
    local active = current_trampoline_active()
    if active ~= nil and (active.fake_thread ~= nil or active.script ~= nil
        or active.spoof_caller) then return false end
    return raw_checkcaller()
end
function getcallingscript()
    local active = current_trampoline_active()
    if active ~= nil then
        if active.script ~= nil then return active.script end
        if active.fake_thread ~= nil then
            local ok, script = pcall(raw_getscriptfromthread, active.fake_thread)
            if ok and script ~= nil then return script end
            local env_ok, environment = pcall(raw_gettenv, active.fake_thread)
            if env_ok and type(environment) == "table" then
                local sc = environment.script
                if typeof(sc) == "Instance" then return sc end
            end
            return nil
        end
    end
    return raw_getcallingscript()
end
function trampolinecall(target, callstack, options, ...)
    assert(type(target) == "function", "trampolinecall expects a function")
    assert(type(callstack) == "table", "trampolinecall expects a call stack table")
    assert(type(options) == "table", "trampolinecall expects a thread options table")
    local script_option = rawget(options, "script")
    local identity_option = rawget(options, "identity")
    local thread_option = rawget(options, "thread")
    local environment_option = rawget(options, "env")
    local line_option = rawget(options, "__line")
    if thread_option ~= nil then
        assert(type(thread_option) == "thread", "trampolinecall thread must be a thread")
        if script_option == nil then
            local ok, script = pcall(raw_getscriptfromthread, thread_option)
            if ok and typeof(script) == "Instance" then script_option = script end
        end
        if environment_option == nil then
            local ok, environment = pcall(raw_gettenv, thread_option)
            if ok and type(environment) == "table" then environment_option = environment end
        end
        if identity_option == nil and type(raw_get_thread_identity_thread) == "function" then
            local ok, identity = pcall(raw_get_thread_identity_thread, thread_option)
            if ok and type(identity) == "number" and identity == math.floor(identity)
                and identity >= 0 and identity <= 8 then
                identity_option = identity
            end
        end
    end
    if script_option ~= nil then
        assert(typeof(script_option) == "Instance", "trampolinecall script must be an Instance")
    end
    if environment_option ~= nil then
        assert(type(environment_option) == "table", "trampolinecall env must be a table")
    end
    if identity_option ~= nil then
        assert(type(identity_option) == "number", "trampolinecall identity must be a number")
        assert(identity_option == identity_option and identity_option == math.floor(identity_option)
            and identity_option ~= 1 and identity_option >= 0 and identity_option <= 8,
            "trampolinecall identity must be 0 or an integer from 2 to 8")
    end
    if line_option ~= nil then
        assert(type(line_option) == "number", "trampolinecall line must be a number")
    end
    local actual_target = target
    if environment_option ~= nil and islclosure(target) then
        local cloned = clonefunction(target)
        assert(type(cloned) == "function", "trampolinecall could not clone the target")
        local env_ok, reason = pcall(setfenv, cloned, environment_option)
        assert(env_ok, reason)
        actual_target = cloned
    end
    local original_identity = raw_getthreadidentity()
    if identity_option ~= nil then
        local changed, reason = raw_setthreadidentity(identity_option)
        assert(changed ~= false, reason or "trampolinecall identity is out of range")
    end
    local thread = raw_coroutine_running()
    local function current_slot()
        if thread ~= nil then return trampoline_shared.threads[thread] end
        return trampoline_shared.active
    end
    local function set_slot(value)
        if thread ~= nil then
            trampoline_shared.threads[thread] = value
        else
            trampoline_shared.active = value
        end
    end
    local previous = current_slot()
    local active = {
        target = actual_target,
        callstack = callstack,
        identity = identity_option,
        fake_thread = thread_option,
        owner_thread = thread,
        script = script_option,
        env = environment_option,
        line = line_option,
        spoof_caller = rawget(options, "__spoof_caller") == true,
    }
    set_slot(active)
    local results = table.pack(pcall(actual_target, ...))
    if identity_option ~= nil then pcall(raw_setthreadidentity, original_identity) end
    set_slot(previous)
    if results[1] then
        return true, table.unpack(results, 2, results.n)
    end
    return false, results[2]
end
trampoline_call = trampolinecall
function gettenv(thread)
    local active = current_trampoline_active()
    if active ~= nil and active.env ~= nil then
        local current = raw_coroutine_running()
        if thread == nil or rawequal(thread, active.owner_thread) or rawequal(thread, current)
            or (active.fake_thread ~= nil and rawequal(thread, active.fake_thread)) then
            return active.env
        end
    end
    return raw_gettenv(thread)
end
do
    local function running()
        local active = current_trampoline_active()
        if active ~= nil and active.fake_thread ~= nil then return active.fake_thread end
        return raw_coroutine_running()
    end
    local installed = pcall(function() coroutine.running = running end)
    if not installed or coroutine.running ~= running then
        local proxy = {}
        for key, value in pairs(coroutine) do proxy[key] = value end
        proxy.running = running
        rawset(getgenv(), "coroutine", proxy)
    end
end


