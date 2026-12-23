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

------------------------------------------------------------------------
-- proto_hook helpers
------------------------------------------------------------------------
do
    local instance_proxies = setmetatable({}, { __mode = "k" })
    local proto_proxies = setmetatable({}, { __mode = "k" })
    local raw_typeof = typeof
    local function typeof_impl(value)
        if type(value) == "table" and instance_proxies[value] then return "Instance" end
        if type(value) == "userdata" then
            if rawget(proto_proxies, value) ~= nil then return "ProtoProxy" end
        end
        return raw_typeof(value)
    end
    local proxy = {}
    instance_proxies[proxy] = true
    check("instance proxy type", typeof_impl(proxy) == "Instance")
    check("plain table type", typeof_impl({}) == "table")

    local function clone_original_value(value)
        if type(value) ~= "function" then return value end
        return function() return "clone" end
    end
    local function snapshot_table(source, seen)
        if seen[source] then return seen[source] end
        local copy = {}
        seen[source] = copy
        local mt = getmetatable(source)
        if type(mt) == "table" then
            local mt_index = rawget(mt, "__index")
            if type(mt_index) == "table" then
                for key, value in pairs(mt_index) do
                    if copy[key] == nil then
                        if type(value) == "function" then copy[key] = clone_original_value(value)
                        elseif type(value) == "string" or type(value) == "number"
                            or type(value) == "boolean" then copy[key] = value end
                    end
                end
            end
        end
        for key, value in pairs(source) do
            local kind = type(value)
            if kind == "function" then copy[key] = clone_original_value(value)
            elseif kind == "string" or kind == "number" or kind == "boolean" then copy[key] = value end
        end
        return copy
    end
    local source = setmetatable({ number = 3, text = "x", callback = function() end },
        { __index = { inherited = function() end, name = "base" } })
    local seen = {}
    local copy = snapshot_table(source, seen)
    check("snapshot clones functions", type(copy.callback) == "function" and copy.callback ~= source.callback)
    check("snapshot clones inherited functions", type(copy.inherited) == "function")
    check("snapshot copies primitives", copy.number == 3 and copy.text == "x" and copy.name == "base")
    check("snapshot memoizes", snapshot_table(source, seen) == copy)

    local trampoline_shared = { threads = setmetatable({}, { __mode = "k" }) }
    local thread = coroutine.create(function() end)
    local function current_slot(target)
        if target ~= nil then return trampoline_shared.threads[target] end
        return trampoline_shared.active
    end
    local function set_slot(target, value)
        if target ~= nil then trampoline_shared.threads[target] = value
        else trampoline_shared.active = value end
    end
    set_slot(thread, "active")
    check("trampoline thread slot", current_slot(thread) == "active")
    check("trampoline nil thread slot", current_slot(nil) == nil)
    set_slot(nil, "main")
    check("trampoline main slot", current_slot(nil) == "main")
end

------------------------------------------------------------------------
-- proto_hook original-environment proxies
------------------------------------------------------------------------
do
    local instance_proxies = setmetatable({}, { __mode = "k" })
    local proxy_targets = setmetatable({}, { __mode = "k" })
    local function raw_original_index(target, key)
        local metatable = getmetatable(target)
        if type(metatable) == "table" then
            local indexer = rawget(metatable, "__index")
            if type(indexer) == "function" then return indexer(target, key) end
            if type(indexer) == "table" then return indexer[key] end
        end
        if type(target) == "table" then return target[key] end
        return nil
    end
    local function make_original_instance_proxy(target)
        local proxy = {}
        instance_proxies[proxy] = true
        proxy_targets[proxy] = target
        setmetatable(proxy, {
            __index = function(_, key)
                local value = raw_original_index(target, key)
                if type(value) == "function" then
                    return function(self_argument, ...)
                        local actual = target
                        if self_argument ~= proxy then
                            local mapped = proxy_targets[self_argument]
                            if mapped ~= nil then actual = mapped end
                        end
                        return value(actual, ...)
                    end
                end
                if typeof(value) == "Instance" then return make_original_instance_proxy(value) end
                return value
            end,
            __newindex = function() error("the original environment proxy is read-only", 2) end,
        })
        return proxy
    end
    local function make_original_table_proxy(target)
        local proxy = {}
        proxy_targets[proxy] = target
        setmetatable(proxy, {
            __index = function(_, key)
                local metatable = getmetatable(target)
                local indexer = type(metatable) == "table" and rawget(metatable, "__index") or nil
                if type(indexer) == "function" then return indexer(target, key) end
                if type(indexer) == "table" then return indexer[key] end
                return target[key]
            end,
            __newindex = function() error("the original environment proxy is read-only", 2) end,
        })
        return proxy
    end
    local target = { marker = true }
    setmetatable(target, { __index = { inherited = 42,
        method = function(self, value) return self.marker, value end } })
    local instance = make_original_instance_proxy(target)
    check("instance proxy reads inherited", instance.inherited == 42)
    check("instance proxy maps self", instance.method(instance, "x") == true)
    local other = make_original_instance_proxy(target)
    check("instance proxy maps another proxy", instance.method(other, "x") == true)
    check("instance proxy read-only", not pcall(function() instance.marker = false end))
    local table_proxy = make_original_table_proxy(target)
    check("table proxy metatable table", table_proxy.inherited == 42)
    check("table proxy read-only", not pcall(function() table_proxy.marker = false end))
end

------------------------------------------------------------------------
-- callback tracking and actor proxy policy
------------------------------------------------------------------------
do
    local tracked = setmetatable({}, { __mode = "k" })
    local namespace = {}
    local function entries(instance)
        local record = tracked[instance]
        if record == nil then record = {}; tracked[instance] = record end
        local namespaced = record[namespace]
        if namespaced == nil then namespaced = {}; record[namespace] = namespaced end
        return namespaced
    end
    local function lookup(instance)
        local record = tracked[instance]
        return type(record) == "table" and record[namespace] or nil
    end
    local function setcallback(instance, property, callback)
        entries(instance)[property] = { value = callback, thread = coroutine.create(function() end) }
    end
    local function getcallback(instance, property)
        local record = lookup(instance)
        local entry = record and record[property]
        if entry then return entry.value end
        return nil
    end
    local function getthread(instance, property)
        local record = lookup(instance)
        local entry = record and record[property]
        if entry then return entry.thread end
        return nil
    end
    local instance = {}
    local callback = function() end
    setcallback(instance, "OnInvoke", callback)
    check("callback stored", getcallback(instance, "OnInvoke") == callback)
    check("callback thread", type(getthread(instance, "OnInvoke")) == "thread")
    check("callback missing", getcallback({}, "OnInvoke") == nil)

    local sequence = 0
    local function next_id() sequence += 1; return sequence end
    local function kind(target)
        return type(target) == "table" and target.ClassName == "Actor"
    end
    local first = next_id()
    local second = next_id()
    check("proxy ids increment", second == first + 1)
    check("actor kind", kind({ ClassName = "Actor" }) and not kind({ ClassName = "Part" })
        and not kind(nil))
end

------------------------------------------------------------------------
-- debug identity install
------------------------------------------------------------------------
do
    local extended = {
        getupvalue = function() end, getupvalues = function() end,
        getconstant = function() end, getconstants = function() end,
        setconstant = function() end, setupvalue = function() end,
        getstack = function() end, setstack = function() end,
        getproto = function() end, getprotos = function() end,
    }
    local exported_error = function() end
    local exported_getinfo = function() end
    local exported_getfenv = function() end
    extended.getinfo = exported_getinfo
    local provider = function() end
    local bind = function() end
    local getreg = function() return {} end
    local environment = {}
    local function install(ext, error_value, getinfo_value, getfenv_exported, provider_fn, bind_fn)
        environment.debug = ext
        environment.error = error_value
        environment.getinfo = getinfo_value
        if type(provider_fn) == "function" and type(bind_fn) == "function" then
            environment.getfenv = provider_fn
        else
            environment.getfenv = getfenv_exported
        end
        for _, pair in ipairs({ { "getupvalue", "getupvalue" }, { "getupvalues", "getupvalues" },
            { "getconstant", "getconstant" }, { "getconstants", "getconstants" },
            { "setconstant", "setconstant" }, { "setupvalue", "setupvalue" },
            { "getstack", "getstack" }, { "setstack", "setstack" },
            { "getproto", "getproto" }, { "getprotos", "getprotos" } }) do
            environment[pair[1]] = ext[pair[2]]
        end
        environment.getregistry = getreg
    end
    install(extended, exported_error, exported_getinfo, exported_getfenv, provider, bind)
    check("debug identity", environment.debug == extended)
    check("getinfo identity", environment.getinfo == extended.getinfo)
    check("getfenv provider identity", environment.getfenv == provider)
    check("alias identity", environment.getupvalue == extended.getupvalue
        and environment.getprotos == extended.getprotos)
    install(extended, exported_error, exported_getinfo, exported_getfenv, nil, nil)
    check("getfenv fallback identity", environment.getfenv == exported_getfenv)
end

------------------------------------------------------------------------
-- bit library assembly contract
------------------------------------------------------------------------
do
    -- Each field is its own closure with its own argument contract: the
    -- arithmetic and logical fields are variadic and skip non-numbers, the
    -- conversion/shift fields refuse a missing or non-numeric argument.
    local MOD = 4294967296
    local NUMBER_EXPECTED = "number expected"
    local function tobit(value)
        if value ~= value or value == math.huge or value == -math.huge then return 0 end
        local integer = value >= 0 and math.floor(value) or math.ceil(value)
        return integer % MOD
    end
    local function shift_count(value)
        if value ~= value or value == math.huge or value == -math.huge then return 0 end
        local integer = value >= 0 and math.floor(value) or math.ceil(value)
        return integer % 32
    end
    local function multiply(a, b)
        local result = 0
        for _ = 1, 32 do
            if b % 2 == 1 then result = (result + a) % MOD end
            a = (a * 2) % MOD
            b = math.floor(b / 2)
        end
        return result
    end
    local function swap(value)
        local bytes = {}
        for index = 1, 4 do
            bytes[index] = value % 256
            value = math.floor(value / 256)
        end
        return ((bytes[1] * 256 + bytes[2]) * 256 + bytes[3]) * 256 + bytes[4]
    end
    local function signed(value) return value >= 2147483648 and value - MOD or value end
    local function variadic(operation)
        return function(...)
            local result
            for index = 1, select("#", ...) do
                local number = tonumber((select(index, ...)))
                if number ~= nil then
                    local current = tobit(number)
                    result = result == nil and current or operation(result, current)
                end
            end
            return result or 0
        end
    end
    local function unary(operation)
        return function(value)
            local number = tonumber(value)
            if number == nil then error(NUMBER_EXPECTED, 2) end
            return operation(tobit(number))
        end
    end
    local function binary(operation)
        return function(value, count)
            local number, shift = tonumber(value), tonumber(count)
            if number == nil or shift == nil then error(NUMBER_EXPECTED, 2) end
            return operation(tobit(number), shift_count(shift))
        end
    end
    local bit = {
        badd = variadic(function(a, b) return (a + b) % MOD end),
        bsub = variadic(function(a, b) return (a - b) % MOD end),
        bmul = variadic(multiply),
        bdiv = variadic(function(a, b) if b == 0 then return 0 end return math.floor(a / b) end),
        band = variadic(function(a, b)
            local result, place = 0, 1
            while a > 0 or b > 0 do
                if a % 2 == 1 and b % 2 == 1 then result = result + place end
                a, b, place = math.floor(a / 2), math.floor(b / 2), place * 2
            end
            return result
        end),
        bor = variadic(function(a, b)
            local result, place = 0, 1
            while a > 0 or b > 0 do
                if a % 2 == 1 or b % 2 == 1 then result = result + place end
                a, b, place = math.floor(a / 2), math.floor(b / 2), place * 2
            end
            return result
        end),
        bxor = variadic(function(a, b)
            local result, place = 0, 1
            while a > 0 or b > 0 do
                if a % 2 ~= b % 2 then result = result + place end
                a, b, place = math.floor(a / 2), math.floor(b / 2), place * 2
            end
            return result
        end),
        bnot = unary(function(value) return MOD - 1 - value end),
        bswap = unary(swap),
        ror = binary(function(value, count)
            if count == 0 then return value end
            return (math.floor(value / 2 ^ count) + (value % 2 ^ count) * 2 ^ (32 - count)) % MOD
        end),
        rol = binary(function(value, count)
            if count == 0 then return value end
            return (value * 2 ^ count % MOD + math.floor(value / 2 ^ (32 - count))) % MOD
        end),
        lshift = binary(function(value, count) return value * 2 ^ count % MOD end),
        rshift = binary(function(value, count) return math.floor(value / 2 ^ count) end),
        arshift = binary(function(value, count)
            if count == 0 then return value end
            return math.floor(signed(value) / 2 ^ count) % MOD
        end),
        tohex = unary(function(value) return string.format("%08x", value) end),
        tobit = unary(function(value) return value end),
    }
    local names = { "badd", "bsub", "bmul", "bdiv", "band", "bor", "bxor", "bnot",
        "bswap", "ror", "rol", "lshift", "rshift", "arshift", "tohex", "tobit" }
    local fields_ok = true
    for _, name in ipairs(names) do fields_ok = fields_ok and type(bit[name]) == "function" end
    check("bit fields", fields_ok)
    check("bit arithmetic", bit.badd(1, 2, 3) == 6 and bit.bsub(0, 1) == 4294967295
        and bit.bmul(0x10000, 0x10000) == 0 and bit.bdiv(100, 7) == 14)
    check("bit logical", bit.band(0xf0f0, 0x0ff0) == 0xf0 and bit.bor(0xf0f0, 0x0ff0) == 0xfff0
        and bit.bxor(0xf0f0, 0x0ff0) == 0xff00 and bit.bnot(0) == 4294967295)
    check("bit variadic empty", bit.band() == 0 and bit.bor() == 0)
    check("bit variadic skips", bit.band("not a number", 5) == 5)
    check("bit shifts", bit.ror(0x12345678, 8) == 0x78123456
        and bit.rol(0x12345678, 8) == 0x34567812
        and bit.lshift(1, 4) == 16 and bit.rshift(0x100, 4) == 16
        and bit.arshift(0x80000001, 1) == 0xc0000000)
    check("bit conversion", bit.tohex(0xdeadbeef) == "deadbeef" and bit.tobit(-1) == 4294967295)
    local ok, reason = pcall(bit.bnot, "text")
    check("bit bnot errors", not ok and string.find(reason, NUMBER_EXPECTED, 1, true) ~= nil)
    ok, reason = pcall(bit.ror, 1)
    check("bit ror errors", not ok and string.find(reason, NUMBER_EXPECTED, 1, true) ~= nil)
    ok, reason = pcall(bit.tobit, {})
    check("bit tobit errors", not ok and string.find(reason, NUMBER_EXPECTED, 1, true) ~= nil)
end

------------------------------------------------------------------------
-- legacy alias rows capture order
------------------------------------------------------------------------
do
    -- The native installer runs once, after every wrapper, and applies its
    -- rows in file order. Rebound names win over their stale bindings and a
    -- later row may chain off an alias published by an earlier row.
    local env = {
        getgc = "stale",
        __synx_debug_getgc_impl_raw = "impl",
        gethui = "stale",
        __synx_gethui_holder_raw = "holder",
        request = "final",
        setthreadidentity = "final",
        setclipboard = "final",
        getclipboard = "final",
    }
    local debug_table = { getproto = "wrapper" }
    local rows = {
        { "getgc", "__synx_debug_getgc_impl_raw" },
        { "get_gc", "getgc" },
        { "gethui", "__synx_gethui_holder_raw" },
        { "get_hidden_ui", "gethui" },
        { "get_hui", "gethui" },
        { "http_request", "request" },
        { "setidentity", "setthreadidentity" },
        { "setthreadcontext", "setthreadidentity" },
        { "toclipboard", "setclipboard" },
        { "get_clipboard", "getclipboard" },
        { "getproto", "debug.getproto" },
    }
    for _, row in ipairs(rows) do
        local value
        local dot = string.find(row[2], ".", 1, true)
        if dot then
            value = debug_table[string.sub(row[2], dot + 1)]
        else
            value = env[row[2]]
        end
        env[row[1]] = value
    end
    check("alias captures rebound getgc", env.get_gc == "impl" and env.getgc == "impl")
    check("alias chains off earlier row", env.get_hidden_ui == "holder" and env.get_hui == "holder")
    check("alias captures final request", env.http_request == "final")
    check("alias captures final identity", env.setidentity == "final"
        and env.setthreadcontext == "final")
    check("alias captures debug field", env.getproto == "wrapper")
end

----------------------------------------------------------------------
-- actor bridge argument codec
----------------------------------------------------------------------
do
    -- Mirrors ARGUMENT_DECODER in native/actor.rs; the wire format is the one
    -- run_bridge encodes before handing arguments to the actor.
    local ARGUMENT_DECODER = [=[
local __synx_bridge_packed_arguments = table.pack(...)
local function __synx_bridge_decode_arguments(encoded, packed)
    local position = 1
    local tables = {}
    local function read_until(marker)
        local start = position
        local found = string.find(encoded, marker, position, true)
        if not found then error("invalid runonactor argument encoding") end
        position = found + #marker
        return string.sub(encoded, start, found - 1)
    end
    local function read_number()
        return tonumber(read_until(";"))
    end
    local decode_value
    decode_value = function()
        local tag = string.sub(encoded, position, position)
        position += 1
        if tag == "z" then
            position += 1
            return nil
        elseif tag == "b" then
            local value = string.sub(encoded, position, position) == "1"
            position += 2
            return value
        elseif tag == "n" then
            return read_number()
        elseif tag == "s" then
            local colon = string.find(encoded, ":", position, true)
            if not colon then error("invalid runonactor string encoding") end
            local count = tonumber(string.sub(encoded, position, colon - 1))
            if type(count) ~= "number" or count < 0 then error("invalid runonactor string length") end
            position = colon + 1
            local value = string.sub(encoded, position, position + count - 1)
            position += count
            return value
        elseif tag == "i" then
            local index = read_number()
            return packed[1 + index]
        elseif tag == "r" then
            local id = read_number()
            local value = tables[id]
            if value == nil then error("invalid runonactor table reference") end
            return value
        elseif tag == "t" then
            local id = tonumber(read_until(","))
            local count = tonumber(read_until(","))
            if type(id) ~= "number" or type(count) ~= "number" then
                error("invalid runonactor table encoding")
            end
            local value = {}
            tables[id] = value
            for _ = 1, count do
                local key = decode_value()
                local item = decode_value()
                value[key] = item
            end
            return value
        else
            error("invalid runonactor argument tag: " .. tostring(tag))
        end
    end
    local count = tonumber(read_until(";"))
    if type(count) ~= "number" then error("invalid runonactor argument count") end
    local values = {}
    for index = 1, count do values[index] = decode_value() end
    return values, count
end
]=]
    local decode_chunk = assert(loadstring(ARGUMENT_DECODER ..
        "\nlocal __v, __n = __synx_bridge_decode_arguments(__synx_bridge_packed_arguments[1], __synx_bridge_packed_arguments)\nreturn __v, __n"))
    local function decode(...) return decode_chunk(...) end
    local instance = { __instance = true }
    local values, count = decode("6;s5:helloz;n42;b1;i1;t1,1,s3:keys5:value", instance)
    check("actor codec count", count == 6)
    check("actor codec string", values[1] == "hello")
    check("actor codec nil slot", values[2] == nil and values[3] == 42)
    check("actor codec boolean", values[4] == true)
    check("actor codec instance", values[5] == instance)
    check("actor codec table", type(values[6]) == "table" and values[6].key == "value")
    local cyclic_values = decode("1;t1,1,s4:selfr1;")
    local cyclic = cyclic_values[1]
    check("actor codec cycle", type(cyclic) == "table" and cyclic.self == cyclic)
    local ok, reason = pcall(decode, "1;x")
    check("actor codec bad tag", not ok and string.find(reason, "invalid runonactor argument tag", 1, true) ~= nil)
    ok, reason = pcall(decode, "1;s5")
    check("actor codec truncated string", not ok and string.find(reason, "invalid runonactor string encoding", 1, true) ~= nil)
    ok, reason = pcall(decode, "1;r1;")
    check("actor codec bad table reference", not ok and string.find(reason, "invalid runonactor table reference", 1, true) ~= nil)
    ok, reason = pcall(decode, "2;s1:a")
    check("actor codec short argument list", not ok)
end
print(string.format("RESULT passed=%d failed=%d", passed, failed))
if failed > 0 then error("native family tests failed") end
