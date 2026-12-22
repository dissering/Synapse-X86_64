-- hook.WRAPPER contract. The wiring moved to native::hook_layers::register();
-- this stub keeps the old Lua behavior exercised by the offline harness.
local passed, failed = 0, 0
local function check(name, condition, detail)
    if condition then passed += 1 else failed += 1; print("FAIL " .. name .. " " .. tostring(detail or "")) end
end
local function pack(...) return table.pack(...) end

local env = {}
function getgenv() return env end

local debug_calls = {}
local debug_library = {
    info = function(target, options)
        debug_calls[#debug_calls + 1] = { kind = "info", target = target, options = options }
        return "proxy", "=hook", 7
    end,
    setinfo = function(target, info)
        debug_calls[#debug_calls + 1] = { kind = "setinfo", target = target, info = info }
    end,
}
env.debug = debug_library
-- The wrapper reads debug.info through the global and debug.setinfo through
-- getgenv().debug; point both at the mock for the duration of the case.
local stock_debug = debug
debug = debug_library

local layer_calls = {}
__synx_hook_layer_call = function(id, ...)
    layer_calls[#layer_calls + 1] = { id = id, args = pack(...) }
    return "layer", id
end
local meta_calls = {}
__synx_hook_meta_call = function(id, method, ...)
    meta_calls[#meta_calls + 1] = { id = id, method = method, args = pack(...) }
    return "meta", id
end
local dispatch_calls = {}
__synx_lua_dispatch = function(...)
    dispatch_calls[#dispatch_calls + 1] = pack(...)
    return "dispatched"
end
__synx_hookfunction_raw = function() end
__synx_restorefunction_raw = function() end
__synx_hookfunction_layered_raw = function() return "layered hook" end
__synx_restorefunction_layered_raw = function() return "layered restore" end
__synx_isfunctionhooked_layered_raw = function() return "layered hooked" end
__synx_hookfunction_metamethod_raw = function() return "meta raw" end
__synx_call_original_function_raw = function() return "original raw" end
local init_args = nil
__synx_hook_layers_init_raw = function(...) init_args = pack(...) end

local existing_protected = setmetatable({}, { __mode = "k" })
env.__synx_protected_functions = existing_protected

local function hook_debug_table()
    local environment = getgenv()
    local library = type(environment) == "table" and rawget(environment, "debug") or nil
    if type(library) == "table" then return library end
    return debug
end
local function preserve_function_info(target)
    local ok, name, source, line = pcall(debug.info, target, "nsl")
    if not ok then return end
    local info = {}
    if type(name) == "string" then info.name = name end
    if type(source) == "string" then info.source = source end
    if type(line) == "number" then info.line = line end
    if next(info) == nil then return end
    local library = hook_debug_table()
    local setinfo = type(library) == "table" and library.setinfo or nil
    if type(setinfo) == "function" then pcall(setinfo, target, info) end
end
local proxy_factory = assert(loadstring([[
return function(id, env)
    local proxy = function(...) return __synx_hook_layer_call(id, ...) end
    if env ~= nil then pcall(setfenv, proxy, env) end
    return proxy
end
]], "=synx_hook_proxy"))()
local metamethod_factory = assert(loadstring([[
return function(id, method)
    return function(...) return __synx_hook_meta_call(id, method, ...) end
end
]], "=synx_hook_metamethod"))()
local lua_dispatcher = assert(loadstring("return function(...) return __synx_lua_dispatch(...) end",
    "=synx_hook_dispatch"))()
local original_aliases = setmetatable({}, { __mode = "k" })
rawset(getgenv(), "__synx_original_aliases", original_aliases)
local protected_functions = rawget(getgenv(), "__synx_protected_functions")
if type(protected_functions) ~= "table" then
    protected_functions = setmetatable({}, { __mode = "k" })
    rawset(getgenv(), "__synx_protected_functions", protected_functions)
end
__synx_hook_layers_init_raw(proxy_factory, metamethod_factory, lua_dispatcher,
    __synx_hookfunction_raw, __synx_restorefunction_raw, preserve_function_info,
    function(value) return protected_functions[value] == true end, original_aliases)
hookfunction = __synx_hookfunction_layered_raw
replaceclosure = hookfunction
hook_closure, hook_func, hook_function, hookclosure, hookfunc, replace_closure =
    hookfunction, hookfunction, hookfunction, hookfunction, hookfunction, hookfunction
restorefunction = __synx_restorefunction_layered_raw
restore_func, restore_function, restorefunc, unhook_function, unhookfunction =
    restorefunction, restorefunction, restorefunction, restorefunction, restorefunction
isfunctionhooked = __synx_isfunctionhooked_layered_raw
is_function_hooked = isfunctionhooked
ishooked = isfunctionhooked
rawset(getgenv(), "__synx_hookfunction_metamethod", __synx_hookfunction_metamethod_raw)
rawset(getgenv(), "__synx_call_original_function", __synx_call_original_function_raw)
rawset(getgenv(), "__synx_protected_functions_table", protected_functions)

-- init received every closure the native wiring needs
check("init called once", init_args ~= nil and init_args.n == 8, init_args and init_args.n)
check("init proxy factory", init_args[1] == proxy_factory)
check("init metamethod factory", init_args[2] == metamethod_factory)
check("init dispatcher", init_args[3] == lua_dispatcher)
check("init raw hook", init_args[4] == __synx_hookfunction_raw)
check("init raw restore", init_args[5] == __synx_restorefunction_raw)
check("init preserve info", init_args[6] == preserve_function_info)
check("init alias table", init_args[8] == original_aliases)
check("alias table is weak-keyed", getmetatable(original_aliases).__mode == "k")

-- protected table is reused when the environment already has one
check("protected table reused", protected_functions == existing_protected)
check("protected predicate", init_args[7](existing_protected) == false)
existing_protected[hookfunction] = true
check("protected predicate true", init_args[7](hookfunction) == true)
check("protected table published", env.__synx_protected_functions_table == existing_protected)
check("protected table alias", env.__synx_protected_functions == existing_protected)

-- published names
check("hookfunction", hookfunction == __synx_hookfunction_layered_raw and hookfunction() == "layered hook")
for _, name in ipairs({ "replaceclosure", "hook_closure", "hook_func", "hook_function",
    "hookclosure", "hookfunc", "replace_closure" }) do
    check("hook alias " .. name, _G[name] == hookfunction)
end
check("restorefunction", restorefunction == __synx_restorefunction_layered_raw
    and restorefunction() == "layered restore")
for _, name in ipairs({ "restore_func", "restore_function", "restorefunc",
    "unhook_function", "unhookfunction" }) do
    check("restore alias " .. name, _G[name] == restorefunction)
end
check("isfunctionhooked", isfunctionhooked == __synx_isfunctionhooked_layered_raw
    and isfunctionhooked() == "layered hooked")
check("is_function_hooked", is_function_hooked == isfunctionhooked)
check("ishooked", ishooked == isfunctionhooked)
check("metamethod raw published", env.__synx_hookfunction_metamethod == __synx_hookfunction_metamethod_raw)
check("call original raw published", env.__synx_call_original_function == __synx_call_original_function_raw)

-- proxy factory forwards the dispatch id and applies the environment
local proxy_env = setmetatable({ marker = true }, { __index = _G })
local proxy = proxy_factory(42, proxy_env)
check("proxy is function", type(proxy) == "function")
local first, second = proxy(10, 20)
check("proxy forwards id", layer_calls[1].id == 42, layer_calls[1].id)
check("proxy forwards args", layer_calls[1].args.n == 2 and layer_calls[1].args[1] == 10
    and layer_calls[1].args[2] == 20)
check("proxy returns dispatch results", first == "layer" and second == 42)
check("proxy environment", getfenv(proxy) == proxy_env)
local plain = proxy_factory(43, nil)
check("proxy without environment", type(plain) == "function")
plain()
check("plain proxy id", layer_calls[2].id == 43)

-- metamethod factory carries id and method
local meta = metamethod_factory(44, "__index")
meta("self", "key")
check("meta id", meta_calls[1].id == 44)
check("meta method", meta_calls[1].method == "__index")
check("meta args", meta_calls[1].args.n == 2 and meta_calls[1].args[1] == "self"
    and meta_calls[1].args[2] == "key")

-- dispatcher forwards varargs
local dispatched = lua_dispatcher(1, "two", nil)
check("dispatcher result", dispatched == "dispatched")
check("dispatcher args", dispatch_calls[1].n == 3 and dispatch_calls[1][1] == 1
    and dispatch_calls[1][2] == "two" and dispatch_calls[1][3] == nil)

-- preserve_function_info copies debug metadata
debug_calls = {}
preserve_function_info(hookfunction)
check("info first", debug_calls[1] and debug_calls[1].kind == "info"
    and debug_calls[1].target == hookfunction and debug_calls[1].options == "nsl")
check("setinfo second", debug_calls[2] and debug_calls[2].kind == "setinfo"
    and debug_calls[2].target == hookfunction)
check("info fields", debug_calls[2] and debug_calls[2].info.name == "proxy"
    and debug_calls[2].info.source == "=hook" and debug_calls[2].info.line == 7)
debug_calls = {}
debug_library.info = function() error("no info") end
preserve_function_info(hookfunction)
check("failed info is swallowed", #debug_calls == 0)

debug = stock_debug
print(string.format("RESULT passed=%d failed=%d", passed, failed))
if failed > 0 then error("hook tests failed") end
