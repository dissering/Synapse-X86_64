                                                                           
                                                             
-- @section bootstrap
                                                                       
-- @chunk
function identifyexecutor()
    return "Synapse X", "2.1.3b"
end

-- @chunk
function getexecutorname()
    return identifyexecutor()
end

-- @chunk
local executor_environment = _G
function getgenv()
    return executor_environment
end

-- @chunk
function getrenv()
    local acquire = rawget(getgenv(), "__synx_getrenv_raw")
    assert(type(acquire) == "function", "runtime environment provider is unavailable")
    local environment = acquire()
    assert(type(environment) == "table", "runtime environment is unavailable")
    return environment
end

-- @section prelude
                              
         
    
                                                           

                                                                             
                                                                             
                                                                               
                                                                                
                            

                                                                             
                                                                          
                                                      
  

local synx = {}
                                                                          
                                                                               
local genv = _G
assert(type(genv) == "table", "executor global table is unavailable")
if rawget(genv, "_G") == genv or rawget(genv, "_G") == nil then rawset(genv, "_G", {}) end
local previous = rawget(genv, "synx")
local forwarders = type(previous) == "table" and rawget(previous, "_forwarders") or nil
if type(forwarders) ~= "table" then forwarders = setmetatable({}, { __mode = "k" }) end
synx._forwarders = forwarders
local function mark_forwarder(callback)
    forwarders[callback] = true
    return callback
end
local function publish(name, callback)
                                                                              
                                              
    rawset(genv, name, mark_forwarder(callback))
end

                                                                         
                                                                             
                                                                            
publish("require", function(module, ...)
    local engine_require = getrenv().require
    local result = table.pack(pcall(engine_require, module, ...))
    if result[1] then return table.unpack(result, 2, result.n) end
    local reason = result[2]
    if type(reason) ~= "string" or not string.find(reason,
        "Cannot require a non-RobloxScript module from a RobloxScript", 1, true) then
        error(reason, 0)
    end
    local prior = getthreadidentity()
    if prior ~= 8 then error(reason, 0) end
    local changed, change_error = setthreadidentity(2)
    if not changed then error(change_error or reason, 0) end
    local retry = table.pack(pcall(engine_require, module, ...))
    local restored, restore_error = setthreadidentity(prior)
    if not restored then error(restore_error or "could not restore identity after require", 0) end
    if not retry[1] then error(retry[2], 0) end
    return table.unpack(retry, 2, retry.n)
end)

                                                                              
                                                                          
synx.NATIVES = {
    "getgc", "getreg", "filtergc",
    "checkcaller", "iscclosure", "islclosure", "isexecutorclosure",
    "clonefunction", "newcclosure", "hookfunction", "restorefunction",
    "hookmetamethod", "getrawmetatable", "setrawmetatable",
    "isreadonly", "setreadonly", "getnamecallmethod", "getfunctionhash",
    "loadstring", "getscriptbytecode", "getscriptclosure", "getscripts",
    "getrunningscripts", "getloadedmodules", "getsenv", "getmenv", "getscripthash",
    "getcallingscript", "getscriptfromthread",
    "getconnections", "firesignal", "replicatesignal",
    "fireclickdetector", "firetouchinterest", "fireproximityprompt",
    "getcallbackvalue", "gethui", "getinstances", "getnilinstances",
    "cloneref", "compareinstances",
    "gethiddenproperty", "sethiddenproperty", "isscriptable", "setscriptable",
    "getthreadidentity", "setthreadidentity",
    "readfile", "writefile", "appendfile", "isfile", "isfolder", "getfilesize",
    "makefolder", "delfile", "delfolder", "listfiles", "loadfile",
    "renamefile", "movefile",
    "getcustomasset",
    "base64encode", "base64decode", "lz4compress", "lz4decompress",
    "request", "gethwid", "getfps", "setclipboard", "getclipboard",
    "queue_on_teleport", "getrenderproperty", "setrenderproperty",
    "isrenderobj", "cleardrawcache", "drawing_new", "setfflag", "getfflag",
    "saveinstance", "decompile", "getupvalue", "setupvalue", "getupvalues",
    "getconstants", "getconstant", "setconstant", "getproto", "getprotos",
    "getstack", "setstack", "getinfo",
}

                                                                             
                                                                                
local natives = {}
local provided = rawget(genv, "__synx_natives")
if type(provided) == "table" then
    for name, callback in next, provided do
        if type(callback) == "function" then natives[name] = callback end
    end
end
local debug_names = {
    getupvalue = true, setupvalue = true, getupvalues = true,
    getconstants = true, getconstant = true, setconstant = true,
    getproto = true, getprotos = true, getstack = true, setstack = true, getinfo = true,
}
local function registered_global(name)
    if debug_names[name] then
        local library = rawget(genv, "debug")
        if type(library) == "table" then
            local callback = rawget(library, name)
            if type(callback) == "function" and not forwarders[callback] then return callback end
        end
    elseif name == "drawing_new" then
        local library = rawget(genv, "Drawing")
        if type(library) == "table" then return rawget(library, "new") end
    end
    return rawget(genv, name)
end
                                                                              
                                                                               
local captured = {}
local previous_captured = type(previous) == "table" and rawget(previous, "_captured") or nil
if type(previous_captured) == "table" then
    for name, callback in next, previous_captured do
        if type(callback) == "function" and not forwarders[callback] then captured[name] = callback end
    end
end
synx._captured = captured
for _, name in ipairs(synx.NATIVES) do
    local callback = registered_global(name)
    if type(callback) == "function" and not forwarders[callback] then captured[name] = callback end
end
local function resolve_native(name)
    local callback = rawget(natives, name)
    if type(callback) == "function" and not forwarders[callback] then return callback end
    callback = registered_global(name)
    if type(callback) == "function" and not forwarders[callback] then
        captured[name] = callback
        return callback
    end
    callback = captured[name]
    if type(callback) == "function" and not forwarders[callback] then return callback end
    return nil
end
setmetatable(natives, { __index = function(_, name) return resolve_native(name) end })

                                                                  
function synx.native(name, ...)
    assert(type(name) == "string", "native name must be a string")
    local function_ = resolve_native(name)
    if type(function_) == "function" then
        return function_(...)
    end
    error(("not supported by this executor: %s (native unavailable)"):format(name), 2)
end

function synx.has(name)
    return type(name) == "string" and resolve_native(name) ~= nil
end
mark_forwarder(synx.native)
mark_forwarder(synx.has)
                                                                             
                                                                      
rawset(genv, "synx", synx)
rawset(genv, "__synx_natives", natives)
rawset(genv, "__synx_environment_loaded", nil)

                                                                              
                                  
                                                                              
local EXECUTOR_NAME = "Synapse X"
local EXECUTOR_VERSION = "2.1.3b"
rawset(genv, "executorVers", EXECUTOR_VERSION)
rawset(genv, "executorVersion", EXECUTOR_VERSION)

publish("identifyexecutor", function()
    return EXECUTOR_NAME, EXECUTOR_VERSION
end)

publish("getexecutorname", function()
    return EXECUTOR_NAME, EXECUTOR_VERSION
end)

publish("gethwid", function()
    return synx.native("gethwid")
end)

                                                                              
                     
                                                                              
publish("getgenv", function()
    return genv
end)

publish("getrenv", function()
    local acquire = rawget(genv, "__synx_getrenv_raw")
    assert(type(acquire) == "function", "runtime environment provider is unavailable")
    local environment = acquire()
    assert(type(environment) == "table", "runtime environment is unavailable")
    return environment
end)

-- env_native registers getfenv directly; a Lua wrapper would add a stack level
-- and make getfenv() observe the wrapper's environment instead of the caller's.

publish("gettenv", function(thread)
    if thread ~= nil and type(thread) ~= "thread" then
        error("gettenv expects a thread", 2)
    end
    local acquire = rawget(genv, "__synx_gettenv_raw")
    assert(type(acquire) == "function", "gettenv provider is unavailable")
    local environment, reason = acquire(thread)
    if type(environment) ~= "table" then
        error(reason or "gettenv thread environment is unavailable", 2)
    end
    return environment
end)

publish("isexecutorthread", function(thread)
    if type(thread) ~= "thread" then error("isexecutorthread expects a thread", 2) end
    return rawequal(gettenv(thread), getfenv(0))
end)

publish("getreg", function()
    return synx.native("getreg")
end)

publish("getgc", function(include_tables)
    local result = synx.native("getgc", include_tables == true)
    if type(result) == "table" then setmetatable(result, { __mode = "v" }) end
    return result
end)

                                                                              
                            
local function gc_snapshot(kind)
    local name = kind == "function" and "__synx_gc_functions_raw"
        or kind == "thread" and "__synx_gc_threads_raw"
        or kind == "instance" and "__synx_gc_instances_candidate_raw"
    local provider = name and rawget(genv, name)
    if type(provider) == "function" then
        local values = provider()
        assert(type(values) == "table", "native GC snapshot failed: " .. kind)
        return values
    end
    return getgc(kind == "table")
end

local function no_scan_yield() end
local function new_scan_budget(expected_count)
    if type(task) ~= "table" or type(task.wait) ~= "function" or not coroutine.isyieldable() then
        return no_scan_yield
    end
    local clock, wait_frame = os.clock, task.wait
                                                                           
                                                                          
                                                                           
    local large = type(expected_count) == "number" and expected_count >= 4096
    local batch, slice = large and 512 or 64, large and 0.008 or 0.002
    local deadline, count = clock() + slice, 0
    return function()
        count += 1
        if count == batch then
            count = 0
            if clock() >= deadline then
                wait_frame()
                deadline = clock() + slice
            end
        end
    end
end

                                                                          
publish("filtergc", function(kind, options, return_one)
    assert(kind == "table" or kind == "function" or kind == "thread" or kind == "userdata",
        "filtergc type must be 'table', 'function', 'thread', or 'userdata'")
    assert(type(options) == "table", "filtergc options must be a table")
    assert(return_one == nil or type(return_one) == "boolean", "filtergc return_one must be a boolean")
    local allowed = kind == "table"
        and { Keys = "table", Values = "table", KeyValuePairs = "table", Metatable = "table",
            KeyTypes = "table" }
        or kind == "function" and { Name = "string", Constants = "table", Upvalues = "table", IgnoreSyn = "boolean",
            IgnoreExecutor = "boolean", IsCClosure = "boolean", Proto = "function",
            Environment = "table", Hash = "string", StartLine = "number",
            ProtoCount = "number", ParameterCount = "number", IsVariadic = "boolean", Script = "userdata",
            ConstantCount = "number", UpvalueCount = "number" }
        or kind == "thread" and { IgnoreSyn = "boolean", IgnoreExecutor = "boolean" }
        or { Typeof = "string", HasMetatable = "boolean", MetatableKeys = "table" }
    for key, value in next, options do
        assert(allowed[key] ~= nil, "unsupported filtergc option: " .. tostring(key))
        assert(type(value) == allowed[key], "invalid filtergc option type: " .. tostring(key))
    end
    local equal_proto = rawget(genv, "__synx_debug_equalproto")
    if options.Proto ~= nil then
        assert(not iscclosure(options.Proto), "filtergc Proto must be a Luau function")
        assert(type(equal_proto) == "function", "filtergc prototype identity backend is unavailable")
    end
    if options.Hash ~= nil then
        assert(synx.has("getfunctionhash"), "filtergc Hash requires a native getfunctionhash backend")
    end
    local proto_count = rawget(genv, "__synx_debug_numprotos")
    if options.ProtoCount ~= nil then
        assert(options.ProtoCount >= 0 and options.ProtoCount % 1 == 0,
            "filtergc ProtoCount must be a nonnegative integer")
        assert(type(proto_count) == "function", "filtergc ProtoCount requires native prototype metadata")
    end
    assert(options.ParameterCount == nil or
        (options.ParameterCount >= 0 and options.ParameterCount % 1 == 0),
        "filtergc ParameterCount must be a nonnegative integer")
    assert(options.ConstantCount == nil or
        (options.ConstantCount >= 0 and options.ConstantCount % 1 == 0),
        "filtergc ConstantCount must be a nonnegative integer")
    assert(options.UpvalueCount == nil or
        (options.UpvalueCount >= 0 and options.UpvalueCount % 1 == 0),
        "filtergc UpvalueCount must be a nonnegative integer")
    assert(options.StartLine == nil or options.StartLine % 1 == 0, "filtergc StartLine must be an integer")
    assert(options.IgnoreSyn == nil or options.IgnoreExecutor == nil or options.IgnoreSyn == options.IgnoreExecutor,
        "filtergc IgnoreSyn and IgnoreExecutor disagree")
    local ignore_executor = options.IgnoreExecutor
    if ignore_executor == nil then ignore_executor = options.IgnoreSyn end
    if ignore_executor == nil then ignore_executor = true end
    local number_bits
    local function equal(left, right)
        if type(left) ~= type(right) then return false end
        if type(left) == "number" then
            if left == right then return left ~= 0 or 1 / left == 1 / right end
            if left ~= left and right ~= right then
                number_bits = number_bits or buffer.create(16)
                buffer.writef64(number_bits, 0, left)
                buffer.writef64(number_bits, 8, right)
                return buffer.readu32(number_bits, 0) == buffer.readu32(number_bits, 8)
                    and buffer.readu32(number_bits, 4) == buffer.readu32(number_bits, 12)
            end
            return false
        end
        if type(left) == "vector" then
            return equal(left.X, right.X) and equal(left.Y, right.Y) and equal(left.Z, right.Z)
        end
        return rawequal(left, right)
    end
    local function contains(values, wanted, keys)
                                                                          
                                                                            
                                                                        
        if keys and type(wanted) ~= "number" and type(wanted) ~= "vector" then
            return rawget(values, wanted) ~= nil
        end
        for key, value in next, values do
            local candidate = value
            if keys then candidate = key end
            if equal(candidate, wanted) then return true end
        end
        return false
    end
    local function includes(values, requested, keys)
        if requested then
            for _, wanted in next, requested do
                if not contains(values, wanted, keys) then return false end
            end
        end
        return true
    end
    local function table_matches(value)
        if not includes(value, options.Keys, true) or not includes(value, options.Values, false) then return false end
        if options.KeyTypes then
            for key, wanted_type in next, options.KeyTypes do
                local stored = rawget(value, key)
                if stored == nil or type(stored) ~= wanted_type then return false end
            end
        end
        if options.KeyValuePairs then
            for wanted_key, wanted_value in next, options.KeyValuePairs do
                if type(wanted_key) ~= "number" and type(wanted_key) ~= "vector" then
                    local stored = rawget(value, wanted_key)
                    if stored == nil or not equal(stored, wanted_value) then return false end
                else
                    local found = false
                    for key, item in next, value do
                        if equal(key, wanted_key) and equal(item, wanted_value) then found = true; break end
                    end
                    if not found then return false end
                end
            end
        end
        if options.Metatable == nil then return true end
                                                                           
                                                                            
                                                                          
        if getmetatable(value) == nil then return false end
        return rawequal(getrawmetatable(value), options.Metatable)
    end
    local function function_matches(value)
                                                                             
                                                                             
                                                                   
        if options.Name ~= nil and debug.info(value, "n") ~= options.Name then return false end
                                                                              
                                                                           
        if (options.Constants ~= nil or options.Upvalues ~= nil or options.Hash ~= nil
            or options.Proto ~= nil or options.ProtoCount ~= nil
            or options.ConstantCount ~= nil or options.UpvalueCount ~= nil)
            and iscclosure(value) then return false end
        if ignore_executor then
            local check = rawget(genv, "isexecutorclosure")
            if type(check) == "function" then
                local ok, owned = pcall(check, value)
                if ok and owned == true then return false end
            end
        end
        if options.IsCClosure ~= nil and iscclosure(value) ~= options.IsCClosure then return false end
        if options.StartLine ~= nil and debug.info(value, "l") ~= options.StartLine then return false end
        if options.ParameterCount ~= nil or options.IsVariadic ~= nil then
            local count, variadic = debug.info(value, "a")
            if options.ParameterCount ~= nil and count ~= options.ParameterCount then return false end
            if options.IsVariadic ~= nil and variadic ~= options.IsVariadic then return false end
        end
        if options.ProtoCount ~= nil and proto_count(value) ~= options.ProtoCount then return false end
        if options.ConstantCount ~= nil
            and __synx_debug_numconstants(value) ~= options.ConstantCount then return false end
        if options.UpvalueCount ~= nil
            and __synx_debug_nups(value) ~= options.UpvalueCount then return false end
        if options.Environment ~= nil and not rawequal(getfenv(value), options.Environment) then return false end
        if options.Script ~= nil then
            local ok, environment = pcall(getfenv, value)
            if not ok or type(environment) ~= "table"
                or not rawequal(rawget(environment, "script"), options.Script) then return false end
        end
        if options.Proto ~= nil and not equal_proto(value, options.Proto) then return false end
        if options.Constants and next(options.Constants) ~= nil then
            if iscclosure(value) or not includes(debug.getconstants(value), options.Constants, false) then return false end
        end
        if options.Upvalues and next(options.Upvalues) ~= nil
            and not includes(debug.getupvalues(value), options.Upvalues, false) then return false end
        if options.Hash ~= nil then
            if iscclosure(value) or getfunctionhash(value) ~= options.Hash then return false end
        end
        return true
    end
    local function thread_matches(value)
        if not ignore_executor then return true end
                                                                               
                                                                           
        local ok, script = pcall(getscriptfromthread, value)
        return ok and script ~= nil
    end
    local function userdata_matches(value)
        if options.Typeof ~= nil and typeof(value) ~= options.Typeof then return false end
        if options.HasMetatable == nil and options.MetatableKeys == nil then return true end
        local ok, metatable = pcall(getrawmetatable, value)
        if not ok then return false end
        if options.HasMetatable ~= nil and (metatable ~= nil) ~= options.HasMetatable then return false end
        if options.MetatableKeys ~= nil then
            if type(metatable) ~= "table" then return false end
            for _, key in next, options.MetatableKeys do
                if rawget(metatable, key) == nil then return false end
            end
        end
        return true
    end
    local matches = kind == "table" and table_matches or kind == "function" and function_matches
        or kind == "thread" and thread_matches or userdata_matches
                                                                            
                                                  
    local result, seen = {}, setmetatable({}, {__mode = "k"})
    local snapshot = gc_snapshot(kind)
    local cooperate = new_scan_budget(#snapshot)
                                                                     
                                                                             
                                                                             
                                          
    local keys = table.create(#snapshot)
    for key in next, snapshot do keys[#keys + 1] = key end
    for _, key in ipairs(keys) do
        cooperate()
        local value = snapshot[key]
        if type(value) == kind and not seen[value] then
            seen[value] = true
            if matches(value) then
                if return_one then return value end
                result[#result + 1] = value
            end
        end
    end
    if return_one then return nil end
    return result
end)

                                                                              
                          
                                                                              
                           
publish("checkcaller", function()
    return synx.native("checkcaller")
end)

publish("iscclosure", function(function_)
    return synx.native("iscclosure", function_)
end)

publish("islclosure", function(function_)
    return synx.native("islclosure", function_)
end)

publish("isexecutorclosure", function(function_)
    return synx.native("isexecutorclosure", function_)
end)

publish("clonefunction", function(function_)
    return synx.native("clonefunction", function_)
end)

publish("newcclosure", function(function_, name)
    return synx.native("newcclosure", function_, name)
end)

publish("newlclosure", function(function_)
    assert(type(function_) == "function", "newlclosure expects a function")
    return function(...)
        return function_(...)
    end
end)

publish("hookfunction", function(target, replacement)
    if type(target) ~= "function" or type(replacement) ~= "function" then
        error("hookfunction expects two functions", 2)
    end
    return synx.native("hookfunction", target, replacement)
end)

publish("restorefunction", function(target)
    return synx.native("restorefunction", target)
end)

publish("comparefunctions", function(first, second)
    assert(type(first) == "function" and type(second) == "function",
        "comparefunctions expects two functions")
    return first == second
end)

publish("hookmetamethod", function(object, method, replacement)
    return synx.native("hookmetamethod", object, method, replacement)
end)

publish("getrawmetatable", function(object)
    return synx.native("getrawmetatable", object)
end)

publish("setrawmetatable", function(object, metatable)
    return synx.native("setrawmetatable", object, metatable)
end)

publish("isreadonly", function(object)
    if type(object) == "table" then
        return table.isfrozen(object)
    end
    return synx.native("isreadonly", object)
end)

publish("setreadonly", function(object, readonly)
    if type(object) == "table" and readonly == true then
        table.freeze(object)
        return object
    end
    return synx.native("setreadonly", object, readonly == true)
end)

publish("makereadonly", function(object)
    assert(type(object) == "table", "makereadonly expects a table")
    setreadonly(object, true)
    return object
end)

publish("makewriteable", function(object)
    assert(type(object) == "table", "makewriteable expects a table")
    setreadonly(object, false)
    return object
end)

publish("getnamecallmethod", function()
    return synx.native("getnamecallmethod")
end)

publish("setnamecallmethod", function(method)
    assert(type(method) == "string", "setnamecallmethod expects a string")
    local provider = rawget(genv, "__synx_setnamecallmethod_raw")
    assert(type(provider) == "function", "namecall method setter is unavailable")
    assert(provider(method), "could not set the namecall method")
end)

publish("getfunctionhash", function(function_)
    return synx.native("getfunctionhash", function_)
end)

publish("loadstring", function(source, chunk_name)
    local provider = resolve_native("loadstring")
    if provider then return provider(source, chunk_name) end
    return nil, "loadstring native unavailable"
end)
                         

                                                                              
          
                                                                              
local function can_yield_script_scan()
    return type(task) == "table" and type(task.wait) == "function"
        and coroutine.isyieldable()
end

                                                                           
local SCRIPT_SCAN_YIELD_SECONDS = 0.002
local MODULE_SCAN_BATCH = 32

publish("getscripts", function(include_core)
    local scripts = {}
    local core_gui = not include_core and game:GetService("CoreGui") or nil
    local core_packages = not include_core and game:GetService("CorePackages") or nil
    local descendants = game:GetDescendants()
    local instances_ok, all_instances = pcall(getinstances)
    if instances_ok and type(all_instances) == "table" then descendants = all_instances end
    local cooperate = new_scan_budget(#descendants)
    local client_context = Enum.RunContext.Client
    for _, instance in ipairs(descendants) do
        local class = instance.ClassName
        if class == "LocalScript" or class == "ModuleScript" or class == "Script" then
            if not ((core_gui and instance:IsDescendantOf(core_gui))
                or (core_packages and instance:IsDescendantOf(core_packages))) then
                if class == "Script" then
                    local ok, context = pcall(function() return instance.RunContext end)
                    if ok and context == client_context then
                        scripts[#scripts + 1] = instance
                    end
                else
                    scripts[#scripts + 1] = instance
                end
            end
        end
        cooperate()
    end
    return scripts
end)

local function environment_script(environment)
    return environment.script
end

local function script_from_environment(environment)
    if type(environment) ~= "table" then
        return nil
    end
                                                                          
                                                                         
                                       
    local ok, script = pcall(environment_script, environment)
    if ok and typeof(script) == "Instance" then
        local class = script.ClassName
        if class == "LocalScript" or class == "ModuleScript" or class == "Script" then
            return script
        end
    end
    return nil
end

local function script_owner_from_provider(thread)
    local script_thread_provider = rawget(genv, "__synx_getscriptfromthread_raw")
    if type(script_thread_provider) ~= "function" or type(thread) ~= "thread" then return nil end
    local ok, script, reason = pcall(script_thread_provider, thread)
    if not ok or reason ~= nil or typeof(script) ~= "Instance" then return nil end
    local class = script.ClassName
    if class == "LocalScript" or class == "ModuleScript" or class == "Script" or class == "CoreScript" then
        return script
    end
    return nil
end
local function thread_script_environment(thread)
    if type(thread) ~= "thread" or type(debug.info) ~= "function" then
        return nil, nil
    end
    local owner = script_owner_from_provider(thread)
    local owner_environment
    local fallback_environment
    local executor_environment = getfenv()
    local thread_environment
    local tenv_provider = rawget(genv, "__synx_gettenv_raw")
    if type(tenv_provider) == "function" then
        local tenv_ok, tenv = pcall(tenv_provider, thread)
        if tenv_ok and type(tenv) == "table" then thread_environment = tenv end
    end
    local thread_info = debug.info :: (thread, number, string) -> any
    local MAX_SCRIPT_THREAD_DEPTH = 256
    local level = 0
    while level < MAX_SCRIPT_THREAD_DEPTH do
        local ok, closure = pcall(thread_info, thread, level, "f")
        if not ok or closure == nil then
            break
        end
        if type(closure) == "function" then
            local env_ok, environment = pcall(getfenv, closure)
            if env_ok and type(environment) == "table" then
                local script = script_from_environment(environment)
                if script then
                    if owner == nil then
                        owner, owner_environment = script, environment
                    elseif script == owner then
                        owner_environment = environment
                    end
                end
                if owner ~= nil and fallback_environment == nil
                    and not rawequal(environment, genv)
                    and not rawequal(environment, executor_environment) then
                    fallback_environment = environment
                end
            end
        end
        level += 1
    end
    if owner_environment == nil then owner_environment = fallback_environment end
    if owner ~= nil and type(thread_environment) == "table"
        and not rawequal(thread_environment, genv)
        and not rawequal(thread_environment, executor_environment) then
        local renv_ok, renv = pcall(getrenv)
        if not (renv_ok and rawequal(thread_environment, renv)) then
            local thread_has_script = script_from_environment(thread_environment) ~= nil
            if owner_environment == nil or not thread_has_script then
                owner_environment = thread_environment
            end
        end
    end
    return owner, owner_environment
end

local function visit_script_threads(visitor, cooperate)
    local seen = {}
    local can_yield = cooperate and can_yield_script_scan()
    local batch = 0
    local last_yield_clock = can_yield and os.clock() or 0
    local function inspect(value)
        if type(value) == "thread" and not seen[value] then
            seen[value] = true
            if coroutine.status(value) ~= "dead" then
                return visitor(value)
            end
        end
        return false
    end
    for key, value in next, getreg() do
        if inspect(key) or inspect(value) then return end
        if can_yield then
            batch += 1
            if batch == 64 then
                batch = 0
                if os.clock() - last_yield_clock >= SCRIPT_SCAN_YIELD_SECONDS then
                    task.wait()
                    last_yield_clock = os.clock()
                end
            end
        end
    end
                                                                             
                                                                             
    for _, value in ipairs(gc_snapshot("thread")) do
        if inspect(value) then return end
        if can_yield then
            batch += 1
            if batch == 64 then
                batch = 0
                if os.clock() - last_yield_clock >= SCRIPT_SCAN_YIELD_SECONDS then
                    task.wait()
                    last_yield_clock = os.clock()
                end
            end
        end
    end
end

publish("getrunningscripts", function(include_core)
    local scripts, seen = {}, {}
    local core_gui = game:GetService("CoreGui")
    local core_packages = game:GetService("CorePackages")
    local found_core = false
    local function is_core(script)
        return script:IsDescendantOf(core_gui)
            or script:IsDescendantOf(core_packages)
    end
    local function add(script)
        if script and not seen[script] then
            local core = is_core(script)
            if core and not include_core then return end
            seen[script] = true
            scripts[#scripts + 1] = script
            if core then found_core = true end
        end
    end
    visit_script_threads(function(thread)
        local owner = thread_script_environment(thread)
        if owner ~= nil then add(owner) end
        return false
    end, true)
    return scripts
end)

publish("getscriptthread", function(script)
    assert(typeof(script) == "Instance" and
        (script:IsA("LocalScript") or script:IsA("Script") or
            script:IsA("ModuleScript") or script:IsA("CoreScript")),
        "getscriptthread expects a script Instance")
    local provider = rawget(genv, "__synx_getscriptfromthread_raw")
    assert(type(provider) == "function", "thread script provider is unavailable")
    local found
                                                                             
                                                                              
                                                                 
    visit_script_threads(function(thread)
        local ok, owner, reason = pcall(provider, thread)
        if ok and reason == nil and owner == script then
            found = thread
            return true
        end
        return false
    end, true)
    return found
end)

publish("getloadedmodules", function(include_core)
    assert(include_core == nil or type(include_core) == "boolean",
        "getloadedmodules include_core must be a boolean")
    local any_context = include_core == true
    local scan = rawget(genv, "__synx_getloadedmodules_bulk_raw")
    assert(type(scan) == "function", "loaded-module cache backend is unavailable")
                                                                            
                                                                                
    local ok, instances = pcall(getinstances)
    if not ok then instances = game:GetDescendants() end
    local candidates = {}
    local core_gui = not any_context and game:GetService("CoreGui") or nil
    local core_packages = not any_context and game:GetService("CorePackages") or nil
    local can_yield = can_yield_script_scan()
    local last_yield_clock = can_yield and os.clock() or 0
    for index, instance in ipairs(instances) do
        if instance.ClassName == "ModuleScript" and
            (any_context or not (instance:IsDescendantOf(core_gui) or
                instance:IsDescendantOf(core_packages))) then
            candidates[#candidates + 1] = instance
        end
        if can_yield and index % MODULE_SCAN_BATCH == 0 and
            os.clock() - last_yield_clock >= SCRIPT_SCAN_YIELD_SECONDS then
            task.wait()
            last_yield_clock = os.clock()
        end
    end
    local length = #candidates
    if length == 0 then return {} end
    local modules = table.create(length)
    local count = 0
    for first = 1, length, 1024 do
        local next_count, reason = scan(candidates, modules, first, count, length,
            any_context)
        assert(type(next_count) == "number", reason or "loaded-module cache scan failed")
        count = next_count
        if can_yield then task.wait() end
    end
    return modules
end)

publish("getmodules", function(include_core)
    assert(include_core == nil or type(include_core) == "boolean",
        "getmodules include_core must be a boolean")
    local modules = {}
    local core_gui = not include_core and game:GetService("CoreGui") or nil
    local core_packages = not include_core and game:GetService("CorePackages") or nil
    local descendants = game:GetDescendants()
    local cooperate = new_scan_budget(#descendants)
                                                                         
                                                                          
    for _, instance in ipairs(descendants) do
        if instance.ClassName == "ModuleScript"
            and not ((core_gui and instance:IsDescendantOf(core_gui))
                or (core_packages and instance:IsDescendantOf(core_packages))) then
            modules[#modules + 1] = instance
        end
        cooperate()
    end
                                                                             
                                                                            
                                                                            
                                                                              
    return setmetatable(modules, {
        __iter = function(list)
            local can_yield
            local last_yield_clock = 0
            return function(_, previous)
                                                                             
                                                                             
                if can_yield == nil then
                    can_yield = can_yield_script_scan()
                    last_yield_clock = can_yield and os.clock() or 0
                end
                if can_yield and previous ~= nil and
                    os.clock() - last_yield_clock >= SCRIPT_SCAN_YIELD_SECONDS then
                    task.wait()
                    last_yield_clock = os.clock()
                end
                return next(list, previous)
            end, nil, nil
        end,
    })
end)

publish("getscriptbytecode", function(script)
    return synx.native("getscriptbytecode", script)
end)

publish("getscriptclosure", function(script)
    return synx.native("getscriptclosure", script)
end)

publish("getscripthash", function(script)
    return synx.native("getscripthash", script)
end)

publish("getsenv", function(script)
    assert(typeof(script) == "Instance" and (script:IsA("LocalScript") or script:IsA("Script")),
        "getsenv expects a LocalScript or Script")
    local result
    visit_script_threads(function(thread)
        local owner, environment = thread_script_environment(thread)
        if owner == script and type(environment) == "table" then
            result = environment
            return true
        end
        return false
    end, true)
    return result
end)

publish("getmenv", function(module)
    assert(typeof(module) == "Instance" and module.ClassName == "ModuleScript",
        "getmenv expects a ModuleScript")
                                                                             
                                                                           
    local provider = rawget(genv, "__synx_gc_environments_raw")
    assert(type(provider) == "function", "getmenv: closure environment provider is unavailable")
    local environments = provider()
    assert(type(environments) == "table", "getmenv: closure environment snapshot failed")
    local cooperate = new_scan_budget(#environments)
    for _, environment in ipairs(environments) do
        if type(environment) == "table" and script_from_environment(environment) == module then
            return environment
        end
        cooperate()
    end
    error("getmenv: ModuleScript has no loaded closure environment", 2)
end)

publish("getcallingscript", function()
                                                                           
                                                                        
    local provider = rawget(genv, "__synx_getscriptfromthread_raw")
    assert(type(provider) == "function", "thread script provider is unavailable")
    local script, reason = provider()
    if reason ~= nil then error(reason, 2) end
    return script
end)

publish("getscriptfromthread", function(thread)
    assert(type(thread) == "thread", "getscriptfromthread expects a thread")
    local provider = rawget(genv, "__synx_getscriptfromthread_raw")
    assert(type(provider) == "function", "thread script provider is unavailable")
    local script, reason = provider(thread)
    if reason ~= nil then error(reason, 2) end
    return script
end)

                                                                              
                        
                                                                              
publish("getconnections", function(signal)
    return synx.native("getconnections", signal)
end)

publish("firesignal", function(signal, ...)
    if synx.has("firesignal") then
        return synx.native("firesignal", signal, ...)
    end
                                                                             
                                                                              
    local connections = getconnections(signal)
    local arguments = table.pack(...)
    for _, connection in ipairs(connections) do
        if type(connection) == "table" and connection.Enabled == true
            and connection.ForeignState == false and type(connection.Function) == "function" then
            task.spawn(connection.Function, table.unpack(arguments, 1, arguments.n))
        end
    end
end)

publish("replicatesignal", function(signal, ...)
    return synx.native("replicatesignal", signal, ...)
end)

publish("firetouchinterest", function(part, target, toggle)
    assert(type(toggle) == "boolean" or toggle == 0 or toggle == 1,
        "firetouchinterest toggle must be a boolean, 0, or 1")
                                                                 
    return synx.native("firetouchinterest", part, target, toggle)
end)

publish("fireproximityprompt", function(prompt)
    if typeof(prompt) ~= "Instance" or not prompt:IsA("ProximityPrompt") then
        error("fireproximityprompt expects a ProximityPrompt", 2)
    end
    return synx.native("fireproximityprompt", prompt)
end)

local hidden_ui_holder
publish("gethui", function()
    local core = game:GetService("CoreGui")
    if hidden_ui_holder and hidden_ui_holder.Parent == core then
        return hidden_ui_holder
    end
    hidden_ui_holder = Instance.new("ScreenGui")
    hidden_ui_holder.Name = "Synapse X Hidden UI"
    hidden_ui_holder.ResetOnSpawn = false
    hidden_ui_holder.Parent = core
    return hidden_ui_holder
end)

publish("getinstances", function()
    local instances = {}
    local seen = {}
    local detached, inspected = {}, {}
    local can_yield = can_yield_script_scan()
    local batch = 0
    local last_yield_clock = can_yield and os.clock() or 0
    local function cooperate()
        if not can_yield then return end
        batch += 1
        if batch == 64 then
            batch = 0
            if os.clock() - last_yield_clock >= SCRIPT_SCAN_YIELD_SECONDS then
                task.wait()
                last_yield_clock = os.clock()
            end
        end
    end
    local function add(instance)
        if typeof(instance) == "Instance" and not seen[instance] then
            seen[instance] = true
            instances[#instances + 1] = instance
        end
    end
    add(game)
    for _, instance in ipairs(game:GetDescendants()) do
                                                                        
                                                                           
        seen[instance] = true
        instances[#instances + 1] = instance
        cooperate()
    end
    for _, instance in ipairs(gc_snapshot("instance")) do
        if typeof(instance) == "Instance" and not inspected[instance] then
            inspected[instance] = true
            add(instance)
            if instance ~= game then
                local readable, parent = pcall(function() return instance.Parent end)
                if readable and parent == nil then
                    detached[#detached + 1] = instance
                end
            end
        end
        cooperate()
    end
                                                                           
                                                                              
    for _, root in ipairs(detached) do
        local readable, descendants = pcall(function() return root:GetDescendants() end)
        if readable and type(descendants) == "table" then
            for _, child in ipairs(descendants) do
                add(child)
                cooperate()
            end
        end
    end
    return instances
end)

publish("getactors", function()
    local instances = getinstances()
    local actors = {}
    local seen = {}
    local cooperate = new_scan_budget(#instances)
    for _, instance in ipairs(instances) do
                                                                            
                                                                            
        if typeof(instance) == "Instance" then
            local readable, is_actor = pcall(function() return instance:IsA("Actor") end)
            if readable and is_actor and not seen[instance] then
                seen[instance] = true
                actors[#actors + 1] = instance
            end
        end
        cooperate()
    end
    return actors
end)

publish("getnilinstances", function()
    local instances, seen = {}, {}
    local cooperate = new_scan_budget()
    for _, value in ipairs(gc_snapshot("instance")) do
        if typeof(value) == "Instance" and not seen[value] then
            seen[value] = true
            local readable, parent = pcall(function() return value.Parent end)
            if readable and parent == nil then
                instances[#instances + 1] = value
            end
        end
        cooperate()
    end
    return instances
end)

publish("getcallbackvalue", function(instance, property)
    if typeof(instance) == "Instance" and type(property) == "string" then
                                                                             
                                                                            
        local success, value = pcall(function()
            return instance[property]
        end)
        if success then
            return value
        end
    end
    return synx.native("getcallbackvalue", instance, property)
end)

                                                                           
                                                                            
                                         
local instance_cache
local clone_cache_entries = setmetatable({}, { __mode = "k" })
local CACHE_SCAN_REGISTRY_LIMIT = 512
local CACHE_SCAN_ENTRY_LIMIT = 65536
local function cache_entry(instance, known_only)
                                                                           
                                                                              
    if type(__synapse_instance_cache_registry_key) == "function" and
        type(__synapse_instance_cache_instance_key) == "function" then
        if not instance_cache then
            local registry = getreg()
            local registry_key = __synapse_instance_cache_registry_key()
            if type(registry) ~= "table" or type(registry_key) ~= "userdata" then
                return nil, nil
            end
            local candidate = rawget(registry, registry_key)
            if type(candidate) ~= "table" then return nil, nil end
            instance_cache = candidate
        end
        local key = __synapse_instance_cache_instance_key(instance)
        if type(key) ~= "userdata" then return nil, nil end
        return instance_cache, key
    end

                                                                         
                                                                      
    local function lookup(candidate)
        if type(candidate) ~= "table" then
            return nil
        end
        local visited = 0
        for key, value in next, candidate do
            visited += 1
            if visited > CACHE_SCAN_ENTRY_LIMIT then break end
            if type(key) == "userdata" and rawequal(value, instance) then
                return key
            end
        end
        return nil
    end

    if instance_cache then
        local key = lookup(instance_cache)
        if key then
            return instance_cache, key
        end
        if known_only then return nil, nil end
    end
    local registry = getreg()
    if type(registry) ~= "table" then
        return nil, nil
    end
    local visited = 0
    for _, candidate in next, registry do
        visited += 1
        if visited > CACHE_SCAN_REGISTRY_LIMIT then break end
        local key = lookup(candidate)
        if key then
            instance_cache = candidate
            return candidate, key
        end
    end
    return nil, nil
end

local function cloneref_cache_entry(instance)
                                                                             
                                                                           
    local known = clone_cache_entries[instance]
    if known and rawget(known[1], known[2]) ~= nil then
        return known[1], known[2]
    end

                                                                            
                                                                               
    local entries, key = cache_entry(instance, true)
    if entries then return entries, key end

                                                                          
                                                                 
    if instance_cache then
        local visited = 0
        for candidate_key, value in next, instance_cache do
            visited += 1
            if visited > CACHE_SCAN_ENTRY_LIMIT then break end
            if type(candidate_key) == "userdata" and typeof(value) == "Instance" and
                __synapse_compareinstances_raw(value, instance) then
                return instance_cache, candidate_key
            end
        end
    end
    return nil, nil
end

cache = {}
local function invalidate_cache_entries(entries, key, instance)
    if not entries then return end
    if key ~= nil then rawset(entries, key, nil) end
    local aliases = {}
    local visited = 0
    for candidate_key, value in next, entries do
        visited += 1
        if visited > CACHE_SCAN_ENTRY_LIMIT then break end
        if rawequal(value, instance) then
            aliases[#aliases + 1] = candidate_key
        elseif typeof(value) == "Instance" then
            local same_ok, same = pcall(__synapse_compareinstances_raw, value, instance)
            if same_ok and same then aliases[#aliases + 1] = candidate_key end
        end
    end
    for _, candidate_key in ipairs(aliases) do
        rawset(entries, candidate_key, nil)
    end
end
cache.invalidate = mark_forwarder(function(instance)
    assert(typeof(instance) == "Instance", "cache.invalidate expects an Instance")
    local entries, key = cache_entry(instance)
    invalidate_cache_entries(entries, key, instance)
end)

cache.iscached = mark_forwarder(function(instance)
    assert(typeof(instance) == "Instance", "cache.iscached expects an Instance")
    local entries, key = cache_entry(instance)
    return entries ~= nil and rawget(entries, key) ~= nil
end)

cache.replace = mark_forwarder(function(instance, replacement)
    assert(typeof(instance) == "Instance" and typeof(replacement) == "Instance",
        "cache.replace expects two Instances")
    local entries, key = cache_entry(instance)
    if entries then
        rawset(entries, key, replacement)
    end
end)

publish("cloneref", function(instance)
    assert(typeof(instance) == "Instance", "cloneref expects an Instance")
    local entries, key = cloneref_cache_entry(instance)
    local original = entries and rawget(entries, key)
    if entries then rawset(entries, key, nil) end
                                                                           
    local ok, cloned = pcall(__synapse_cloneref_raw, instance)
    if entries then rawset(entries, key, original) end
    if not ok then error(cloned, 2) end
    assert(typeof(cloned) == "Instance" and not rawequal(cloned, instance),
        "cloneref could not create a distinct Instance reference")
    if entries then clone_cache_entries[cloned] = { entries, key } end
    return cloned
end)

publish("compareinstances", function(a, b)
    assert(typeof(a) == "Instance" and typeof(b) == "Instance",
        "compareinstances expects two Instances")
    return __synapse_compareinstances_raw(a, b)
end)

                                                                              
             
                                                                              
publish("gethiddenproperty", function(instance, property)
    return synx.native("gethiddenproperty", instance, property)
end)

publish("sethiddenproperty", function(instance, property, value)
    return synx.native("sethiddenproperty", instance, property, value)
end)

publish("isscriptable", function(instance, property)
    return synx.native("isscriptable", instance, property)
end)

publish("setscriptable", function(instance, property, scriptable)
    return synx.native("setscriptable", instance, property, scriptable == true)
end)

                                   
publish("iscorescript", function(script)
    assert(typeof(script) == "Instance", "iscorescript expects an Instance")
    if not (script:IsA("ModuleScript") or script:IsA("LocalScript") or
            script:IsA("Script") or script:IsA("CoreScript")) then
        return false
    end
    local core_gui = game:GetService("CoreGui")
    local core_packages = game:GetService("CorePackages")
    if script:IsDescendantOf(core_packages) then
        return script.Parent ~= core_packages
    end
    if not script:IsDescendantOf(core_gui) then
        return false
    end
    return script.Parent ~= core_gui
end)
                                

publish("getthreadidentity", function()
    return synx.native("getthreadidentity")
end)

publish("setthreadidentity", function(identity)
    if type(identity) ~= "number" then
        error("setthreadidentity expects a number", 2)
    end
    return synx.native("setthreadidentity", identity)
end)

                                                                              
             
                                                                              
publish("readfile", function(path)
    return synx.native("readfile", path)
end)

publish("writefile", function(path, contents)
    return synx.native("writefile", path, contents)
end)

publish("appendfile", function(path, contents)
    return synx.native("appendfile", path, contents)
end)

publish("appendfileasync", function(path, contents)
    task.wait()
    return appendfile(path, contents)
end)

publish("isfile", function(path)
    return synx.native("isfile", path)
end)

publish("isfolder", function(path)
    return synx.native("isfolder", path)
end)

publish("makefolder", function(path)
    return synx.native("makefolder", path)
end)

publish("delfile", function(path)
    return synx.native("delfile", path)
end)

publish("delfolder", function(path)
    return synx.native("delfolder", path)
end)

publish("listfiles", function(path)
    return synx.native("listfiles", path)
end)

publish("getfilesize", function(path)
    return synx.native("getfilesize", path)
end)

publish("renamefile", function(old_path, new_path)
    return synx.native("renamefile", old_path, new_path)
end)

publish("movefile", function(old_path, new_path)
    return synx.native("movefile", old_path, new_path)
end)

publish("loadfile", function(path)
    local contents = readfile(path)
    local compiled, error_ = loadstring(contents, "=" .. tostring(path))
    if compiled == nil then
        error(error_, 2)
    end
    return compiled
end)

publish("loadfileasync", function(path)
    task.wait()
    return loadfile(path)
end)

publish("readfileasync", function(path)
    task.wait()
    return readfile(path)
end)

publish("writefileasync", function(path, contents)
    task.wait()
    return writefile(path, contents)
end)

publish("dofile", function(path)
    return loadfile(path)()
end)

publish("getcustomasset", function(path)
    assert(type(path) == "string", "getcustomasset expects a workspace path")
    local content = synx.native("getcustomasset", path)
    assert(type(content) == "string", "getcustomasset could not stage the workspace file")
    return content
end)

getsynasset = getcustomasset

                                                                              
            
                                                                              
local BASE64 = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/"
local BASE64_INDEX = {}
for index = 1, #BASE64 do
    BASE64_INDEX[BASE64:sub(index, index)] = index - 1
end

publish("base64encode", function(data)
    assert(type(data) == "string", "base64encode expects a string")
    if synx.has("base64encode") then
        return synx.native("base64encode", data)
    end
    local output = {}
    local accumulator, bits = 0, 0
    for index = 1, #data do
        accumulator = accumulator * 256 + data:byte(index)
        bits += 8
        while bits >= 6 do
            bits -= 6
            local value = math.floor(accumulator / 2 ^ bits) % 64
            output[#output + 1] = BASE64:sub(value + 1, value + 1)
        end
        accumulator = accumulator % 2 ^ bits
    end
    if bits > 0 then
        local value = accumulator * 2 ^ (6 - bits) % 64
        output[#output + 1] = BASE64:sub(value + 1, value + 1)
    end
    while #output % 4 ~= 0 do
        output[#output + 1] = "="
    end
    return table.concat(output)
end)

publish("base64decode", function(data)
    assert(type(data) == "string", "base64decode expects a string")
    if synx.has("base64decode") then
        return synx.native("base64decode", data)
    end
                                                                               
                                                                
    data = data:gsub("%s", "")
    local body, padding = data:match("^([A-Za-z0-9+/]*)(=*)$")
    assert(body and #padding <= 2, "invalid base64 characters or padding")
    local remainder = #body % 4
    assert(remainder ~= 1, "invalid base64 length")
    if #padding > 0 then
        assert(#data % 4 == 0 and #padding == (4 - remainder) % 4,
            "invalid base64 padding")
    end
    if remainder == 2 then
        assert(BASE64_INDEX[body:sub(-1)] % 16 == 0, "invalid base64 trailing bits")
    elseif remainder == 3 then
        assert(BASE64_INDEX[body:sub(-1)] % 4 == 0, "invalid base64 trailing bits")
    end
    local output = {}
    local accumulator, bits = 0, 0
    for index = 1, #data do
        local character = data:sub(index, index)
        if character == "=" then
            break
        end
        local value = BASE64_INDEX[character]
        if value then
            accumulator = accumulator * 64 + value
            bits += 6
            if bits >= 8 then
                bits -= 8
                output[#output + 1] = string.char(math.floor(accumulator / 2 ^ bits) % 256)
                accumulator = accumulator % 2 ^ bits
            end
        end
    end
    return table.concat(output)
end)

                                                                        
                                                      
crypt = crypt or {}
crypt.base64encode = base64encode
crypt.base64decode = base64decode
crypt.base64_encode = base64encode
crypt.base64_decode = base64decode
crypt.base64 = { encode = base64encode, decode = base64decode }
base64 = { encode = base64encode, decode = base64decode }
base64_encode = base64encode
base64_decode = base64decode

local MAX_CODEC_BYTES = 4 * 1024 * 1024

publish("lz4compress", function(data)
    if synx.has("lz4compress") then
        return synx.native("lz4compress", data)
    end
    assert(type(data) == "string", "lz4compress expects a string")
    local length = #data
    assert(length <= MAX_CODEC_BYTES, "LZ4 input exceeds 4 MiB")
    local output, recent = {}, {}
    local function extra_length(remaining)
        while remaining >= 255 do
            output[#output + 1] = string.char(255)
            remaining -= 255
        end
        output[#output + 1] = string.char(remaining)
    end
    local function word(position)
        local a, b, c, d = data:byte(position, position + 3)
        return a + b * 256 + c * 65536 + d * 16777216
    end
    local function bucket(key)
        return bit32.bxor((key % 65536) * 251, math.floor(key / 65536) * 4051) % 65536
    end
    local anchor, position = 1, 1
                                                                               
                                                                             
    while position <= length - 11 do
        local key = word(position)
        local slot = bucket(key)
        local candidate = recent[slot]
        recent[slot] = position
        if candidate and position - candidate <= 65535 and word(candidate) == key then
            local match_length = 4
            while position + match_length <= length - 5
                and data:byte(candidate + match_length) == data:byte(position + match_length) do
                match_length += 1
            end
            local literals = position - anchor
            local match_code = match_length - 4
            output[#output + 1] = string.char(math.min(literals, 15) * 16 + math.min(match_code, 15))
            if literals >= 15 then extra_length(literals - 15) end
            output[#output + 1] = data:sub(anchor, position - 1)
            local offset = position - candidate
            output[#output + 1] = string.char(offset % 256, math.floor(offset / 256))
            if match_code >= 15 then extra_length(match_code - 15) end
            position += match_length
            anchor = position
            if position <= length - 11 then
                for prior = position - 2, position - 1 do
                    local prior_key = word(prior)
                    recent[bucket(prior_key)] = prior
                end
            end
        else
            position += 1
        end
    end
    local literals = length - anchor + 1
    output[#output + 1] = string.char(math.min(literals, 15) * 16)
    if literals >= 15 then extra_length(literals - 15) end
    output[#output + 1] = data:sub(anchor)
    return table.concat(output)
end)

publish("lz4decompress", function(data, size)
    if synx.has("lz4decompress") then
        return synx.native("lz4decompress", data, size)
    end
    assert(type(data) == "string", "lz4decompress expects a string")
    if size ~= nil then
        assert(type(size) == "number" and size >= 0 and size <= MAX_CODEC_BYTES and size % 1 == 0,
            "lz4decompress expects an integer size between 0 and 4 MiB")
    end

    local position = 1
    local limit = size or MAX_CODEC_BYTES
    local output = buffer.create(limit)
    local written = 0
    local input_length = #data
    assert(input_length > 0, "truncated LZ4 block")
    assert(input_length <= MAX_CODEC_BYTES + math.floor(MAX_CODEC_BYTES / 255) + 16,
        "LZ4 input exceeds block limit")
    while position <= input_length do
        local token = data:byte(position)
        position += 1
        local literal_length = math.floor(token / 16)
        if literal_length == 15 then
            local extra
            repeat
                if position > input_length then
                    error("truncated LZ4 literal length", 2)
                end
                extra = data:byte(position)
                position += 1
                literal_length += extra
            until extra ~= 255
        end
        if position + literal_length - 1 > input_length then
            error("truncated LZ4 literals", 2)
        end
        if literal_length > limit - written then error("LZ4 output exceeds requested size", 2) end
        buffer.writestring(output, written, data:sub(position, position + literal_length - 1))
        written += literal_length
        position += literal_length
        if position > input_length then
            break
        end
        if position + 1 > input_length then
            error("truncated LZ4 match offset", 2)
        end
        local offset = data:byte(position) + data:byte(position + 1) * 256
        position += 2
        if offset == 0 or offset > written then
            error("invalid LZ4 match offset", 2)
        end
        local match_length = token % 16 + 4
        if token % 16 == 15 then
            local extra
            repeat
                if position > input_length then
                    error("truncated LZ4 match length", 2)
                end
                extra = data:byte(position)
                position += 1
                match_length += extra
            until extra ~= 255
        end
        if match_length > limit - written then error("LZ4 output exceeds requested size", 2) end
        local source = written - offset
        while match_length > 0 do
                                                                         
                                                                                
            local count = math.min(written - source, match_length)
            buffer.copy(output, written, output, source, count)
            written += count
            match_length -= count
        end
        if position > input_length then error("LZ4 block is missing final literals", 2) end
    end
    if size ~= nil and written ~= size then
        error("LZ4 decompressed size mismatch", 2)
    end
    return buffer.readstring(output, 0, written)
end)

                                                                              
                     
                                                                              
publish("request", function(options)
    return synx.native("request", options)
end)

publish("http_request", function(options)
    return request(options)
end)

publish("setclipboard", function(text)
    return synx.native("setclipboard", text)
end)

publish("toclipboard", function(text)
    return setclipboard(text)
end)

publish("getclipboard", function()
    return synx.native("getclipboard")
end)

publish("getfps", function()
    if synx.has("getfps") then
        return synx.native("getfps")
    end
    return math.floor(1 / math.max(task.wait(), 1 / 240))
end)


                                                                              
          
                                                                              
Drawing = {}
Drawing.Fonts = {
    UI = 0,
    System = 1,
    Plex = 2,
    Monospace = 3,
}
Drawing.new = mark_forwarder(function(kind)
    return synx.native("drawing_new", kind)
end)
publish("cleardrawcache", function()
    return synx.native("cleardrawcache")
end)
publish("isrenderobj", function(object)
    return synx.native("isrenderobj", object)
end)
publish("getrenderproperty", function(object, property)
    return synx.native("getrenderproperty", object, property)
end)
publish("setrenderproperty", function(object, property, value)
    return synx.native("setrenderproperty", object, property, value)
end)

                                                                              
                
                                                                              
publish("isrbxactive", function()
    return game:GetService("UserInputService"):IsWindowFocused()
end)

isgameactive = isrbxactive

publish("setfflag", function(name, value)
    return synx.native("setfflag", name, value)
end)

publish("getfflag", function(name)
    return synx.native("getfflag", name)
end)

publish("getfflagtype", function(name)
    local value = getfflag(name)
    if type(value) ~= "string" then return nil end
    local lower = string.lower(value)
    if lower == "true" or lower == "false" then return "bool" end
    local number = tonumber(value)
    if number ~= nil then
        return number % 1 == 0 and "int" or "double"
    end
    return "string"
end)

publish("queue_on_teleport", function(source)
    return synx.native("queue_on_teleport", source)
end)

queueonteleport = queue_on_teleport

publish("clearqueueonteleport", function()
    return synx.native("clearqueueonteleport")
end)

clear_teleport_queue = clearqueueonteleport
clearteleportqueue = clearqueueonteleport

publish("saveinstance", function(path)
    return synx.native("saveinstance", path)
end)

publish("decompile", function(script)
    return synx.native("decompile", script)
end)

                                                                          
                                                                            
                                                                          
local comm_channel_folder_name = "__SynapseXCommChannels_2_0"
local function comm_channel_folder(create)
    local storage = game:GetService("ReplicatedStorage")
    local folder = storage:FindFirstChild(comm_channel_folder_name)
    if folder ~= nil then
        assert(folder:IsA("Folder"), "communication channel folder is invalid")
        return folder
    end
    if not create then return nil end
    folder = Instance.new("Folder")
    folder.Name = comm_channel_folder_name
    folder.Parent = storage
    return folder
end

publish("createcommchannel", function()
    local folder = comm_channel_folder(true)
    local id
    repeat
        id = math.random(1, 2147483647)
    until folder:FindFirstChild(tostring(id)) == nil
    local channel = Instance.new("BindableEvent")
    channel.Name = tostring(id)
    channel.Parent = folder
    return id, channel
end)

publish("getcommchannel", function(id)
    if type(id) ~= "number" or id % 1 ~= 0 or id < 1 then return nil end
    local folder = comm_channel_folder(false)
    if folder == nil then return nil end
    local channel = folder:FindFirstChild(tostring(id))
    return channel and channel:IsA("BindableEvent") and channel or nil
end)

                                                                              
                
  
                                                                        
                                                                                 
                                                             
                                                                              
do
    local extensions = {
        getupvalue = "getupvalue",
        getconstant = "getconstant",
        getconstants = "getconstants",
        setconstant = "setconstant",
        getproto = "getproto",
        getprotos = "getprotos",
        getstack = "getstack",
        setstack = "setstack",
        getupvalues = "getupvalues",
        setupvalue = "setupvalue",
        getinfo = "getinfo",
    }
    for exposed, native_name in pairs(extensions) do
        local function_ = function(...)
            return synx.native(native_name, ...)
        end
        mark_forwarder(function_)
        synx[exposed] = function_
                                                                           
                                                                      
        pcall(rawset, debug, exposed, function_)
    end
end

                                                                              
                                                                              
                                                                              
                                                                            
for name, value in pairs(synx) do
    if type(value) == "function" then
        genv[name] = value
    end
end

                                                                           
                                                                          
local syn_namespace = type(rawget(genv, "syn")) == "table" and rawget(genv, "syn") or {}
syn_namespace.cache_replace = mark_forwarder(function(instance, replacement)
    return cache.replace(instance, replacement)
end)
syn_namespace.cache_invalidate = mark_forwarder(function(instance)
    return cache.invalidate(instance)
end)
syn_namespace.is_cached = mark_forwarder(function(instance)
    return cache.iscached(instance)
end)
syn_namespace.set_thread_identity = mark_forwarder(function(identity)
    return setthreadidentity(identity)
end)
syn_namespace.get_thread_identity = mark_forwarder(function()
    return getthreadidentity()
end)
syn_namespace.write_clipboard = mark_forwarder(function(content)
    return setclipboard(content)
end)
syn_namespace.queue_on_teleport = mark_forwarder(function(source)
    return queue_on_teleport(source)
end)
syn_namespace.clear_teleport_queue = mark_forwarder(function()
    return clearqueueonteleport()
end)
syn_namespace.request = mark_forwarder(function(options)
    return request(options)
end)
                                                      
syn_namespace.is_beta = mark_forwarder(function()
    return false
end)
syn_namespace.crypt = crypt
syn_namespace.crypto = crypt
rawset(genv, "syn", syn_namespace)

genv.identifyexecutor = identifyexecutor
genv.getexecutorname = getexecutorname
genv.getgenv = getgenv

getgenv().__synx_environment_loaded = EXECUTOR_VERSION

local function split_property_names(raw)
    local names = {}
    for name in string.gmatch(raw or "", "[^\n]+") do names[#names + 1] = name end
    return names
end
local function read_hidden(instance, name)
    local value, second, third, hidden, kind = __synapse_gethiddenproperty_raw(instance, name)
    if value == nil then return nil, false end
    if kind == 12 then return Vector3.new(value, second, third), hidden == true end
    if kind == 17 or kind == 18 then return Color3.new(value, second, third), hidden == true end
    return value, hidden == true
end
publish("getproperties", function(instance)
    assert(typeof(instance) == "Instance", "getproperties expects an Instance")
    local result = {}
    for _, name in ipairs(split_property_names(__synx_property_names(instance))) do
        local ok, value = pcall(function() return instance[name] end)
        if ok and value ~= nil then
            result[name] = value
        else
            local hidden_value = read_hidden(instance, name)
            if hidden_value ~= nil then result[name] = hidden_value end
        end
    end
    return result
end)
get_properties = getproperties

publish("gethiddenproperties", function(instance)
    assert(typeof(instance) == "Instance", "gethiddenproperties expects an Instance")
    local result = {}
    for _, name in ipairs(split_property_names(__synx_property_names(instance))) do
        local readable = pcall(function() return instance[name] end)
        if not readable then
            local value, hidden = read_hidden(instance, name)
            result[name] = value ~= nil and value or false
        end
    end
    return result
end)
get_hidden_properties = gethiddenproperties

publish("getallthreads", function()
    local result, seen = {}, {}
    local ok, threads = pcall(gc_snapshot, "thread")
    if ok and type(threads) == "table" then
        for _, thread in ipairs(threads) do
            if type(thread) == "thread" and not seen[thread] then
                seen[thread] = true
                result[#result + 1] = thread
            end
        end
    end
    local current = coroutine.running()
    if not seen[current] then result[#result + 1] = current end
    return result
end)
get_all_threads = getallthreads

local function references_to(target)
    local result, seen = {}, setmetatable({}, { __mode = "k" })
    local ok, values = pcall(getgc, true)
    if ok and type(values) == "table" then
        for _, value in ipairs(values) do
            if type(value) == "table" and not seen[value] then
                local holds = false
                for key, item in next, value do
                    if rawequal(key, target) or rawequal(item, target) then holds = true; break end
                end
                if not holds then
                    local mt_ok, mt = pcall(getrawmetatable, value)
                    if mt_ok and rawequal(mt, target) then holds = true end
                end
                if holds then seen[value] = true; result[#result + 1] = value end
            end
        end
    end
    local fn_ok, functions = pcall(getgc, false)
    if fn_ok and type(functions) == "table" then
        for _, fn in ipairs(functions) do
            if type(fn) == "function" and fn ~= target and not seen[fn] then
                local up_ok, upvalues = pcall(debug.getupvalues, fn)
                if up_ok and type(upvalues) == "table" then
                    for _, item in next, upvalues do
                        if rawequal(item, target) then
                            seen[fn] = true; result[#result + 1] = fn; break
                        end
                    end
                end
            end
        end
    end
    return result
end
publish("getfunctionreferences", function(target)
    assert(type(target) == "function", "getfunctionreferences expects a function")
    return references_to(target)
end)
get_function_references = getfunctionreferences
publish("getobjectreferences", function(target)
    assert(type(target) ~= "number", "getobjectreferences does not accept numbers")
    return references_to(target)
end)
get_object_references = getobjectreferences

local raw_newcclosure_wrapper = newcclosure
local new_cclosure_markers = setmetatable({}, { __mode = "k" })
function isnewcclosure(value)
    return type(value) == "function" and new_cclosure_markers[value] == true
end
function newcclosure(callback, name)
    local result = raw_newcclosure_wrapper(callback, name)
    if type(result) == "function" then new_cclosure_markers[result] = true end
    return result
end
is_new_cclosure = isnewcclosure

Signal = Signal or {}
function Signal.new()
    local listeners = {}
    local event = {}
    local function connect(callback, once)
        assert(type(callback) == "function", "Connect expects a function")
        local record = { callback = callback, once = once }
        local connection = { Connected = true }
        function connection:Disconnect()
            self.Connected = false
            listeners[record] = nil
        end
        function connection:Fire(...)
            return callback(...)
        end
        record.connection = connection
        listeners[record] = true
        return connection
    end
    function event:Connect(callback) return connect(callback, false) end
    function event:Once(callback) return connect(callback, true) end
    function event:Wait()
        assert(coroutine.isyieldable(), "Wait requires a yieldable thread")
        local waiting = coroutine.running()
        self:Once(function(...) task.spawn(waiting, ...) end)
        return coroutine.yield()
    end
    function event:Fire(...)
        local pending = {}
        for record in pairs(listeners) do pending[#pending + 1] = record end
        for _, record in ipairs(pending) do
            if record.connection.Connected then
                if record.once then record.connection:Disconnect() end
                task.spawn(record.callback, ...)
            end
        end
    end
    return event
end

DirectoryWatcher = DirectoryWatcher or {}
function DirectoryWatcher.new(path)
    assert(type(path) == "string", "DirectoryWatcher.new expects a path")
    local watcher = { OnChanged = Signal.new(), _destroyed = false, _snapshot = {} }
    local function snapshot()
        local state = {}
        local ok, entries = pcall(listfiles, path, true)
        if ok and type(entries) == "table" then
            for _, entry in ipairs(entries) do
                local file_ok, is_file = pcall(isfile, entry)
                if file_ok and is_file then
                    local read_ok, content = pcall(readfile, entry)
                    if read_ok then state[entry] = content end
                end
            end
        end
        return state
    end
    watcher._snapshot = snapshot()
    task.spawn(function()
        while not watcher._destroyed do
            task.wait(0.05)
            if watcher._destroyed then break end
            local next_state = snapshot()
            for entry, content in pairs(next_state) do
                if watcher._snapshot[entry] ~= content then
                    pcall(function() watcher.OnChanged:Fire(entry) end)
                end
            end
            watcher._snapshot = next_state
        end
    end)
    function watcher:Destroy()
        self._destroyed = true
    end
    return watcher
end
DirectoryWatcher.New = DirectoryWatcher.new

MessageBox = MessageBox or {}
MessageBox.Icons = MessageBox.Icons or {
    Error = "Error", Question = "Question", Warning = "Warning", Information = "Information",
}
local message_box_methods = {}
function message_box_methods:OnChoice(callback)
    assert(type(callback) == "function", "OnChoice expects a function")
    self._callback = callback
end
function message_box_methods:Close()
    if self._done then return end
    self:__deliver("ForceClosed")
end
function message_box_methods:Show()
    if self._done or self._showing then return end
    self._showing = true
    if self._yield == false then
        if type(self._duration) == "number" and self._duration > 0 then
            task.delay(self._duration, function()
                if not self._done and not self._closed then self:__deliver("TimedOut") end
            end)
        end
        return
    end
    local started = os.clock()
    local duration = type(self._duration) == "number" and self._duration or nil
    while not self._done do
        if duration and os.clock() - started >= duration then
            self:__deliver("TimedOut")
            break
        end
        task.wait(0.05)
    end
    self._showing = false
end
local function report_callback_error(failure)
    local text_ok, text = pcall(tostring, failure)
    local message = text_ok and text or "unknown error"
    local trace = message
    if type(debug) == "table" and type(debug.traceback) == "function" then
        local trace_ok, traced = pcall(debug.traceback, message, 2)
        if trace_ok and type(traced) == "string" and #traced > 0 then trace = traced end
    end
    local report = rawget(getgenv(), "__synx_report_error_raw")
    if type(report) == "function" then
        pcall(report, "runtime", "Synapse X User Script", message, trace)
    else
        pcall(warn, "[Synapse X] Runtime Error\n" .. trace)
    end
    return message
end
function message_box_methods:__deliver(choice)
    if self._done then return end
    self._done = true
    self._closed = true
    local callback = self._callback
    if type(callback) == "function" then
        xpcall(callback, report_callback_error, choice)
    end
end
function MessageBox.new(options)
    assert(type(options) == "table" or options == nil, "MessageBox.new expects an options table")
    options = options or {}
    local object = setmetatable({
        _callback = options.Callback,
        _yield = options.Yield ~= false,
        _duration = options.Duration,
        _done = false,
        _closed = false,
        _showing = false,
        Title = options.Title,
        Text = options.Text,
        Icon = options.Icon,
        Buttons = options.Buttons,
    }, { __index = message_box_methods })
    return object
end
MessageBox.New = MessageBox.new

local signal_hook_states = {}
local function signal_key(signal)
    if type(__synx_signal_layout_raw) == "function" then
        local layout = __synx_signal_layout_raw(signal)
        if type(layout) == "string" then return layout end
    end
    return tostring(signal)
end
function hooksignal(signal, hook)
    assert(typeof(signal) == "RBXScriptSignal", "hooksignal expects an RBXScriptSignal")
    assert(type(hook) == "function", "hooksignal expects a hook function")
    restoresignal(signal)
    local connections = getconnections(signal)
    assert(type(connections) == "table", "hooksignal could not enumerate connections")
    local entries = {}
    for index, connection in ipairs(connections) do
        if type(connection) == "table" and connection.LuaConnection and connection.Enabled then
            local original = connection.Function
            if type(original) == "function" then
                local ok = pcall(function() connection:Disable() end)
                if ok then
                    entries[#entries + 1] = { connection = connection, callback = original }
                end
            end
        end
    end
    local proxy
    proxy = signal:Connect(function(...)
        local arguments = table.pack(...)
        local count = #entries
        for index, entry in ipairs(entries) do
            local info = {
                Connection = entry.connection,
                Function = entry.callback,
                Index = count - index,
            }
            local allow = hook(info, table.unpack(arguments, 1, arguments.n))
            if allow ~= false then
                xpcall(entry.callback, report_callback_error,
                    table.unpack(arguments, 1, arguments.n))
            end
        end
    end)
    signal_hook_states[signal_key(signal)] = { entries = entries, proxy = proxy }
end
hook_signal = hooksignal
function restoresignal(signal)
    local key = signal_key(signal)
    local state = signal_hook_states[key]
    if not state then return end
    signal_hook_states[key] = nil
    if state.proxy then pcall(function() state.proxy:Disconnect() end) end
    for _, entry in ipairs(state.entries) do
        pcall(function() entry.connection:Enable() end)
    end
end
restore_signal = restoresignal
function issignalhooked(signal)
    return signal_hook_states[signal_key(signal)] ~= nil
end
is_signal_hooked = issignalhooked

local replication_whitelist = {
    { Parent = "Player", Event = "Kill" },
    { Parent = "Player", Event = "CharacterAdded" },
    { Parent = "Humanoid", Event = "Died" },
    { Parent = "Players", Event = "PlayerAdded" },
    { Parent = "RunService", Event = "Heartbeat" },
}
local function signal_identity(signal)
    local raw = __synx_signal_layout_raw and __synx_signal_layout_raw(signal)
    if type(raw) ~= "string" then return nil, nil end
    return raw:match("class=([^|]+)"), raw:match("event=([^|]+)")
end
function cansignalreplicate(signal)
    assert(typeof(signal) == "RBXScriptSignal", "cansignalreplicate expects an RBXScriptSignal")
    local class, event = signal_identity(signal)
    if not class or not event then return false end
    for _, entry in ipairs(replication_whitelist) do
        if entry.Parent == class and entry.Event == event then return true end
    end
    return false
end
can_signal_replicate = cansignalreplicate
function getsignalwhitelist()
    local copy = {}
    for index, entry in ipairs(replication_whitelist) do
        copy[index] = { Parent = entry.Parent, Event = entry.Event }
    end
    return copy
end
function getsignalargumentsinfo(signal)
    assert(typeof(signal) == "RBXScriptSignal", "getsignalargumentsinfo expects an RBXScriptSignal")
    local class, event = signal_identity(signal)
    if event == "Touched" then
        return { { Name = "otherPart", Type = "Instance" } }
    elseif class == "UserInputService" and event == "InputBegan" then
        return {
            { Name = "input", Type = "InputObject" },
            { Name = "gameProcessedEvent", Type = "bool" },
        }
    elseif event == "ChildAdded" then
        return { { Name = "child", Type = "Instance" } }
    elseif event == "Destroying" then
        return {}
    end
    return {}
end
get_signal_arguments_info = getsignalargumentsinfo
function getsignalarguments(signal)
    local info = getsignalargumentsinfo(signal)
    local types = {}
    for index, entry in ipairs(info) do types[index] = entry.Type end
    return types
end
get_signal_arguments = getsignalarguments
function isparallel()
    return false
end
is_parallel = isparallel
checkparallel = isparallel
function getobjects(asset)
    assert(type(asset) == "string", "getobjects expects an asset string")
    local service = game:GetService("InsertService")
    local ok, container = pcall(function() return service:LoadLocalAsset(asset) end)
    if not ok or typeof(container) ~= "Instance" then
        local id = tonumber(string.match(asset, "%d+"))
        assert(id, "getobjects expects an asset id")
        container = service:LoadAsset(id)
    end
    if container.ClassName == "Tool" then
        container.Parent = nil
        return { container }
    end
    local result = {}
    for _, child in ipairs(container:GetChildren()) do
        child.Parent = nil
        result[#result + 1] = child
    end
    container:Destroy()
    return result
end
get_objects = getobjects

do return synx end

-- @section post-http
                                                                             
                                                                           
                                
local decompile_start = __synx_decompile_start
local decompile_poll = __synx_decompile_poll
local decompile_cancel = __synx_decompile_cancel
assert(type(decompile_start) == "function" and type(decompile_poll) == "function",
    "Synapse v2.7 decompiler is unavailable")

function decompile_bytecode(bytecode, script_name, encode_key)
    assert(type(bytecode) == "string", "decompile_bytecode expects bytecode")
    assert(script_name == nil or type(script_name) == "string", "script name must be a string")
    local key = encode_key == nil and 203 or encode_key
    assert(type(key) == "number" and key >= 1 and key <= 255 and key % 2 == 1,
        "encode key must be an odd integer from 1 to 255")
    local name = script_name or "=decompile"
    assert(not string.find(name, "[\r\n]"), "script name cannot contain a newline")
    assert(coroutine.isyieldable(),
        "Synapse v2.7 decompiler requires a yieldable thread; call it from task.spawn or task.defer")
    local job, reason = decompile_start(bytecode, name, key)
    if not job then error(reason or "Synapse v2.7 decompiler could not start", 2) end
    while true do
        local ready, ok, payload = decompile_poll(job)
        if ready then
            if ok then return payload end
            error(payload or "Synapse v2.7 decompiler failed", 2)
        end
        local waited, wait_error = pcall(task.wait, 0.002)
        if not waited then
            if type(decompile_cancel) == "function" then pcall(decompile_cancel, job) end
            error(wait_error or "Synapse v2.7 decompiler wait failed", 2)
        end
    end
end

local function fallback_decompile(script, bytecode, name)
    local lines = {}
    lines[#lines + 1] = "-- decompiled Luau (local fallback)"
    lines[#lines + 1] = "-- " .. string.gsub(tostring(name), "[\r\n]", " ")
    lines[#lines + 1] = "local module = {}"
    lines[#lines + 1] = "function module.__index(self, key)"
    lines[#lines + 1] = "    -- key lookup in the original script"
    local seen = {}
    if type(script) ~= "string" then
        local ok, closure = pcall(getscriptclosure, script)
        if ok and type(closure) == "function" then
            local okc, constants = pcall(debug.getconstants, closure)
            if okc and type(constants) == "table" then
                for _, constant in pairs(constants) do
                    if type(constant) == "string" then
                        local safe = string.gsub(constant, "%z", "\\0")
                        local quoted = string.format("%q", safe)
                        if not seen[quoted] then
                            seen[quoted] = true
                            lines[#lines + 1] = "    local constant = " .. quoted
                        end
                    end
                end
            end
        end
    end
    lines[#lines + 1] = "end"
    lines[#lines + 1] = "return module"
    return table.concat(lines, "\n")
end

function decompile(script)
    local bytecode, name
    if type(script) == "string" then
        bytecode = script
        name = "=decompile"
    else
        bytecode = getscriptbytecode(script)
        local ok, full_name = pcall(function() return script:GetFullName() end)
        name = ok and full_name or "=script"
    end
    local ok, result = pcall(decompile_bytecode, bytecode, name, nil)
    if ok then return result end
    return fallback_decompile(script, bytecode, name)
end

-- @vendor UniversalSynSaveInstance start
-- UniversalSynSaveInstance https://discord.gg/wx4ThpAsmw
-- Upstream: Solo-SLH/UniversalSynSaveInstance, 6bc24b14d3e7a50311db36922b9e6cc32bc4379b.
-- Modified 2026-11-30 for local providers and non-disruptive defaults.
-- License and original source: rust/vendor/UniversalSynSaveInstance/.
                                                                           
                                                                               
local SAVEINSTANCE_SOURCE = [======[
-- https://discord.gg/wx4ThpAsmw

local function string_find(s, pattern, init)
	return string.find(s, pattern, init, true)
end

local function ArrayToDict(t, hydridMode, valueOverride, typeStrict)
	local tmp = {}

	if hydridMode then
		for any1, any2 in t do
			if type(any1) == "number" then
				tmp[any2] = valueOverride or true
			elseif type(any2) == "table" then
				tmp[any1] = ArrayToDict(any2, hydridMode) -- any1 is Class, any2 is Name
			else
				tmp[any1] = any2
			end
		end
	else
		for _, key in t do
			if not typeStrict or typeStrict and type(key) == typeStrict then
				tmp[key] = true
			end
		end
	end

	return tmp
end

-- Synapse X integration: bind the known providers directly; never fetch code.
local global_container = {
    gethiddenproperty = gethiddenproperty,
    getscriptbytecode = getscriptbytecode,
    getnilinstances = getnilinstances,
    gethui = gethui,
    base64encode = base64encode,
}

local identify_executor = identifyexecutor or getexecutorname or whatexecutor

local EXECUTOR_NAME = identify_executor and identify_executor() or ""

-- local cloneref = global_container.cloneref
local gethiddenproperty = global_container.gethiddenproperty

-- These should be universal enough
local appendfile = appendfile
local isfile = isfile
local readfile = readfile
local writefile = writefile

local getscriptbytecode = global_container.getscriptbytecode -- * A lot of assumptions are made based on whether this function is defined or not. So in certain edge cases, like if the executor defines "decompile" or "getscripthash" function yet doesn't define this function there might be loss of functionality of the saveinstance. Although that would be very rare and weird
local base64encode = global_container.base64encode

local service = setmetatable({}, {
	__index = function(self, serviceName)
		local o, s = pcall(Instance.new, serviceName)
		local Service = o and s
			or game:GetService(serviceName)
			or settings():GetService(serviceName)
			or UserSettings():GetService(serviceName)

		-- if cloneref then
		-- 	Service = cloneref(Service)
		-- end
		if Service then
			self[serviceName] = Service
		end
		return Service
	end,
})

local SharedString_identifier = 1e15 -- 1 quadrillion, up to 9.(9) quadrillion, in theory this shouldn't ever run out and be enough for all sharedstrings ever imaginable 	-- TODO: worst case, add fallback to str randomizer once numbers run out : )
local SharedStrings = setmetatable({}, {
	__index = function(self, str)
		local identifier = base64encode(tostring(SharedString_identifier)) -- tostring is only needed for built-in base64encode, Luau base64 implementations don't need it as buffers autoconvert
		SharedString_identifier += 1

		self[str] = identifier -- ? The value of the md5 attribute is a Base64-encoded key. <SharedString> type elements use this key to refer to the value of the string. The value is the text content, which is Base64-encoded. Historically, the key was the MD5 hash of the string value. However, this is not required; the key can be any value that will uniquely identify the shared string. Roblox currently uses BLAKE2b truncated to 16 bytes..
		return identifier
	end,
})

local default_instances = {}
local referents, ref_size = {}, 0 -- ? Roblox encodes all <Item> elements with a referent attribute. Each value is generated by starting with the prefix RBX, followed by a UUID version 4, with - characters removed, and all characters converted to uppercase.

local function GetRef(instance)
	local ref = referents[instance]
	if not ref then
		ref = ref_size
		referents[instance] = ref
		ref_size += 1
	end
	return ref
end

local function index(self, index_name)
	return self[index_name]
end

local FULL_VERSION

if not pcall(function()
	FULL_VERSION = version()
end) then
	if not pcall(function()
		FULL_VERSION = settings():GetService("DebugSettings").RobloxVersion
	end) then
		if not pcall(function()
			FULL_VERSION = service.RunService:GetRobloxVersion()
		end) then
			FULL_VERSION = "UNKNOWN"
		end
	end
end

local CLIENT_VERSION = tonumber(string.match(FULL_VERSION, "%d+%.(%d+)")) or 9e9
local __BREAK = "__BREAK" .. service.HttpService:GenerateGUID(false)

local CFrame_Rotation_IDs = {
	["\0\0\128\63\0\0\0\0\0\0\0\0\0\0\0\0\0\0\128\63\0\0\0\0\0\0\0\0\0\0\0\0\0\0\128\63"] = 0x02,
	["\0\0\128\63\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\128\191\0\0\0\0\0\0\128\63\0\0\0\0"] = 0x03,
	["\0\0\128\63\0\0\0\0\0\0\0\0\0\0\0\0\0\0\128\191\0\0\0\0\0\0\0\0\0\0\0\0\0\0\128\191"] = 0x05,
	["\0\0\128\63\0\0\0\0\0\0\0\128\0\0\0\0\0\0\0\0\0\0\128\63\0\0\0\0\0\0\128\191\0\0\0\0"] = 0x06,
	["\0\0\0\0\0\0\128\63\0\0\0\0\0\0\128\63\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\128\191"] = 0x07,
	["\0\0\0\0\0\0\0\0\0\0\128\63\0\0\128\63\0\0\0\0\0\0\0\0\0\0\0\0\0\0\128\63\0\0\0\0"] = 0x09,
	["\0\0\0\0\0\0\128\191\0\0\0\0\0\0\128\63\0\0\0\0\0\0\0\128\0\0\0\0\0\0\0\0\0\0\128\63"] = 0x0a,
	["\0\0\0\0\0\0\0\0\0\0\128\191\0\0\128\63\0\0\0\0\0\0\0\0\0\0\0\0\0\0\128\191\0\0\0\0"] = 0x0c,
	["\0\0\0\0\0\0\128\63\0\0\0\0\0\0\0\0\0\0\0\0\0\0\128\63\0\0\128\63\0\0\0\0\0\0\0\0"] = 0x0d,
	["\0\0\0\0\0\0\0\0\0\0\128\191\0\0\0\0\0\0\128\63\0\0\0\0\0\0\128\63\0\0\0\0\0\0\0\0"] = 0x0e,
	["\0\0\0\0\0\0\128\191\0\0\0\0\0\0\0\0\0\0\0\0\0\0\128\191\0\0\128\63\0\0\0\0\0\0\0\0"] = 0x10,
	["\0\0\0\0\0\0\0\0\0\0\128\63\0\0\0\0\0\0\128\191\0\0\0\0\0\0\128\63\0\0\0\0\0\0\0\128"] = 0x11,
	["\0\0\128\191\0\0\0\0\0\0\0\0\0\0\0\0\0\0\128\63\0\0\0\0\0\0\0\0\0\0\0\0\0\0\128\191"] = 0x14,
	["\0\0\128\191\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\128\63\0\0\0\0\0\0\128\63\0\0\0\128"] = 0x15,
	["\0\0\128\191\0\0\0\0\0\0\0\0\0\0\0\0\0\0\128\191\0\0\0\0\0\0\0\0\0\0\0\0\0\0\128\63"] = 0x17,
	["\0\0\128\191\0\0\0\0\0\0\0\128\0\0\0\0\0\0\0\0\0\0\128\191\0\0\0\0\0\0\128\191\0\0\0\128"] = 0x18,
	["\0\0\0\0\0\0\128\63\0\0\0\128\0\0\128\191\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\128\63"] = 0x19,
	["\0\0\0\0\0\0\0\0\0\0\128\191\0\0\128\191\0\0\0\0\0\0\0\0\0\0\0\0\0\0\128\63\0\0\0\0"] = 0x1b,
	["\0\0\0\0\0\0\128\191\0\0\0\128\0\0\128\191\0\0\0\0\0\0\0\128\0\0\0\0\0\0\0\0\0\0\128\191"] = 0x1c,
	["\0\0\0\0\0\0\0\0\0\0\128\63\0\0\128\191\0\0\0\0\0\0\0\0\0\0\0\0\0\0\128\191\0\0\0\0"] = 0x1e,
	["\0\0\0\0\0\0\128\63\0\0\0\0\0\0\0\0\0\0\0\0\0\0\128\191\0\0\128\191\0\0\0\0\0\0\0\0"] = 0x1f,
	["\0\0\0\0\0\0\0\0\0\0\128\63\0\0\0\0\0\0\128\63\0\0\0\128\0\0\128\191\0\0\0\0\0\0\0\0"] = 0x20,
	["\0\0\0\0\0\0\128\191\0\0\0\0\0\0\0\0\0\0\0\0\0\0\128\63\0\0\128\191\0\0\0\0\0\0\0\0"] = 0x22,
	["\0\0\0\0\0\0\0\0\0\0\128\191\0\0\0\0\0\0\128\191\0\0\0\128\0\0\128\191\0\0\0\0\0\0\0\128"] = 0x23,
}
local rotationBuffer = buffer.create(36)

local attr_Type_IDs = {
	string = 0x02,
	boolean = 0x03,
	int32 = 0x04,
	-- float = 0x05, -- float32
	number = 0x06, -- float64 (double)
	-- Array = 0x07,
	-- Dictionary = 0x08,
	UDim = 0x09,
	UDim2 = 0x0A,
	Ray = 0x0B,
	Faces = 0x0C,
	Axes = 0x0D,
	BrickColor = 0x0E,
	Color3 = 0x0F,
	Vector2 = 0x10,
	Vector3 = 0x11,
	Vector2int16 = 0x12,
	Vector3int16 = 0x13,
	CFrame = 0x14,
	EnumItem = 0x15,
	-- 0x16
	NumberSequence = 0x17,
	NumberSequenceKeypoint = 0x18,
	ColorSequence = 0x19,
	ColorSequenceKeypoint = 0x1A,
	NumberRange = 0x1B,
	Rect = 0x1C,
	PhysicalProperties = 0x1D,
	-- 0x1E
	Region3 = 0x1F,
	Region3int16 = 0x20,
	Font = 0x21,
	SecurityCapabilities = 0x22,
	Path2DControlPoint = 0x23,
	TweenInfo = 0x24,
}

local BASE_CAPABILITIES
pcall(function()
	BASE_CAPABILITIES = SecurityCapabilities.new()
end)
local CAPABILITY_BITS = {
	Plugin = 2 ^ 0, ------------------- 0
	LocalUser = 2 ^ 1, ---------------- 1
	WritePlayer = 2 ^ 2, -------------- 2
	RobloxScript = 2 ^ 3, ------------- 3
	RobloxEngine = 2 ^ 4, ------------- 4
	NotAccessible = 2 ^ 5, ------------ 5
	----------------------------------- 6
	----------------------------------- 7
	RunClientScript = 2 ^ 8, ---------- 8
	RunServerScript = 2 ^ 9, ---------- 9
	Unknown = 2 ^ 10, ----------------- 10 (0xa)
	AccessOutsideWrite = 2 ^ 11, ------ 11 (0xb)
	----------------------------------- 12
	----------------------------------- 13
	----------------------------------- 14
	Unassigned = 2 ^ 15, -------------- 15 (0xf)
	LoadUnownedAsset = 2 ^ 16, -------- 16 (0x10)
	LoadString = 2 ^ 17, -------------- 17 (0x11)
	ScriptGlobals = 2 ^ 18, ----------- 18 (0x12)
	CreateInstances = 2 ^ 19, --------- 19 (0x13)
	Basic = 2 ^ 20, ------------------- 20 (0x14)
	Audio = 2 ^ 21, ------------------- 21 (0x15)
	DataStore = 2 ^ 22, --------------- 22 (0x16)
	Network = 2 ^ 23, ----------------- 23 (0x17)
	Physics = 2 ^ 24, ----------------- 24 (0x18)
	UI = 2 ^ 25, ---------------------- 25 (0x19)
	CSG = 2 ^ 26, --------------------- 26 (0x1a)
	Chat = 2 ^ 27, -------------------- 27 (0x1b)
	Animation = 2 ^ 28, --------------- 28 (0x1c)
	AvatarAppearance = 2 ^ 29, -------- 29 (0x1d)
	Input = 2 ^ 30, ------------------- 30 (0x1e)
	Environment = 2 ^ 31, ------------- 31 (0x1f)
	RemoteEvent = 2 ^ 32, ------------- 32 (0x20)
	LegacySound = 2 ^ 33, ------------- 33 (0x21)
	Players = 2 ^ 34, ----------------- 34 (0x22)
	CapabilityControl = 2 ^ 35, ------- 35 (0x23)
	AssetRead = 2 ^ 36, --------------- 36 (0x24)
	AssetManagement = 2 ^ 37, --------- 37 (0x25)
	DynamicGeneration = 2 ^ 38, ------- 38 (0x26)
	PlatformAvatarEditing = 2 ^ 39, --- 39 (0x27)
	AssetCreateUpdate = 2 ^ 40, ------- 40 (0x28)
	Capture = 2 ^ 41, ----------------- 41 (0x29)
	SensitiveInput = 2 ^ 42, ---------- 42 (0x2a)
	Monetization = 2 ^ 43, ------------ 43 (0x2b)
	LoadOwnedAsset = 2 ^ 44, ---------- 44 (0x2c)
	Social = 2 ^ 45, ------------------ 45 (0x2d)
	ServerCommunication = 2 ^ 46, ----- 46 (0x2e)
	Logging = 2 ^ 47, ----------------- 47 (0x2f)
	PromptExternalPurchase = 2 ^ 48, -- 48 (0x30)
	Groups = 2 ^ 49, ------------------ 49 (0x31)
	Teleport = 2 ^ 50, ---------------- 50 (0x32)
	Consequences = 2 ^ 51, ------------ 51 (0x33)
	Material = 2 ^ 52, ---------------- 52 (0x34)
	AvatarBehavior = 2 ^ 53, ---------- 53 (0x35)
	----------------------------------- 54
	----------------------------------- 55
	----------------------------------- 56
	----------------------------------- 57
	----------------------------------- 58
	RemoteCommand = 2 ^ 59, ----------- 59 (0x3b)
	InternalTest = 2 ^ 60, ------------ 60 (0x3c), Related to TestingGameScript
	PluginOrOpenCloud = 2 ^ 61, ------- 61 (0x3d)
	Assistant = 2 ^ 62, --------------- 62 (0x3e)
	Restricted = 2 ^ 63, ----------- 63 (0x3f) - special case for negative values (highest bit for i64)
}

local function __COUNT_CAPABILITY_BITS(raw)
	-- TODO tostring & string.split aren't ideal but this is the only way until the feature is out of the experimental phase (SecurityCapabilities.Contains exists but the Enums that it accepts lacks some hidden bits) - NotAccessible, Unknown, Restricted
	-- ! Seems like both tostring & .Contains ignore high / internal bits (anything above CapabilityControl): RemoteCommand, InternalTest, PluginOrOpenCloud, Assistant. They're present when created & saved by Studio but can't be read through current means

	local result = 0
	for _, flag in string.split(tostring(raw), " | ") do
		local bit = CAPABILITY_BITS[flag]
		if bit then
			result += bit
		end
	end
	return result
end

local function __COUNT_BITS(...) -- * Credits to Friend (you know yourself)
	local Value = 0

	for i, bit in { ... } do
		if bit then
			Value += 2 ^ (i - 1)
		end
	end

	return Value
end

local Binary_Descriptors
Binary_Descriptors = {
	__PACK_MULTIPLE = function(descriptor, value1, value2, value3)
		local buf1, size1 = descriptor(value1)
		local buf2, size2 = descriptor(value2)

		local len = size1 + size2
		local buf3, size3

		if value3 ~= nil then
			buf3, size3 = descriptor(value3)
			len += size3
		end

		local b = buffer.create(len)

		buffer.copy(b, 0, buf1)
		buffer.copy(b, size1, buf2)

		if value3 ~= nil then
			buffer.copy(b, size1 + size2, buf3)
		end

		return b, len
	end,
	__construct_Sequence = function(keypoint_handler, keypointSize)
		return function(raw)
			local Keypoints = raw.Keypoints
			local Keypoints_n = #Keypoints

			local len = 4 + keypointSize * Keypoints_n
			local b = buffer.create(len)

			buffer.writeu32(b, 0, Keypoints_n)

			local offset = 4
			for _, keypoint in Keypoints do
				keypoint_handler(keypoint, b, offset)
				offset += keypointSize
			end

			return b, len
		end
	end,
	__writei64_le = function(b, offset, raw)
		local low = bit32.band(raw, 0xFFFFFFFF)
		local high = (raw - low) / 0x100000000

		buffer.writei32(b, offset, low)
		buffer.writei32(b, offset + 4, high)
	end,
	__PACK_F32 = nil,
	__PACK_I16 = nil,
	__construct__PACKER = function(float)
		local writeFunc = float and buffer.writef32 or buffer.writei16
		local elementSize = float and 4 or 2

		-- local zbuf, nozbuf = buffer.create(elementSize * 3), buffer.create(elementSize * 2)

		return function(X, Y, Z)
			local len = Z and (elementSize * 3) or (elementSize * 2)
			local b = buffer.create(len)

			writeFunc(b, 0, X)
			writeFunc(b, elementSize, Y)
			if Z then
				writeFunc(b, elementSize * 2, Z)
			end

			return b, len
		end
	end,
	--------------------------------------------------------------
	--------------------------------------------------------------
	--------------------------------------------------------------
	["string"] = function(raw)
		local raw_len = #raw
		local len = 4 + raw_len

		local b = buffer.create(len)

		buffer.writeu32(b, 0, raw_len)
		buffer.writestring(b, 4, raw)

		return b, len
	end,
	["boolean"] = function(raw)
		local b = buffer.create(1)

		buffer.writeu8(b, 0, raw and 1 or 0)

		return b, 1
	end,
	["number"] = function(raw) -- double
		local b = buffer.create(8)

		buffer.writef64(b, 0, raw)

		return b, 8
	end,
	["UDim"] = function(raw)
		local b = buffer.create(8)

		buffer.writef32(b, 0, raw.Scale)
		buffer.writei32(b, 4, raw.Offset)

		return b, 8
	end,
	["UDim2"] = function(raw)
		return Binary_Descriptors.__PACK_MULTIPLE(Binary_Descriptors["UDim"], raw.X, raw.Y)
	end,
	["Ray"] = function(raw)
		return Binary_Descriptors.__PACK_MULTIPLE(Binary_Descriptors["Vector3"], raw.Origin, raw.Direction)
	end,
	["Faces"] = function(raw)
		local b = buffer.create(4)

		buffer.writeu32(b, 0, __COUNT_BITS(raw.Right, raw.Top, raw.Back, raw.Left, raw.Bottom, raw.Front))

		return b, 4
	end,
	["Axes"] = function(raw)
		local b = buffer.create(4)

		buffer.writeu32(b, 0, __COUNT_BITS(raw.X, raw.Y, raw.Z))

		return b, 4
	end,
	["BrickColor"] = function(raw)
		local b = buffer.create(4)

		buffer.writeu32(b, 0, raw.Number)

		return b, 4
	end,
	["Color3"] = function(raw)
		return Binary_Descriptors.__PACK_F32(raw.R, raw.G, raw.B)
	end,
	["Vector2"] = function(raw)
		return Binary_Descriptors.__PACK_F32(raw.X, raw.Y)
	end,
	["Vector3"] = function(raw)
		return Binary_Descriptors.__PACK_F32(raw.X, raw.Y, raw.Z)
	end,
	["Vector2int16"] = function(raw)
		return Binary_Descriptors.__PACK_I16(raw.X, raw.Y)
	end,
	["Vector3int16"] = function(raw)
		return Binary_Descriptors.__PACK_I16(raw.X, raw.Y, raw.Z)
	end,
	["CFrame"] = function(raw)
		local X, Y, Z, R00, R01, R02, R10, R11, R12, R20, R21, R22 = raw:GetComponents()

		buffer.writef32(rotationBuffer, 0, R00)
		buffer.writef32(rotationBuffer, 4, R01)
		buffer.writef32(rotationBuffer, 8, R02)
		buffer.writef32(rotationBuffer, 12, R10)
		buffer.writef32(rotationBuffer, 16, R11)
		buffer.writef32(rotationBuffer, 20, R12)
		buffer.writef32(rotationBuffer, 24, R20)
		buffer.writef32(rotationBuffer, 28, R21)
		buffer.writef32(rotationBuffer, 32, R22)

		local rotation_ID = CFrame_Rotation_IDs[buffer.tostring(rotationBuffer)]

		local len = rotation_ID and 13 or 49
		local b = buffer.create(len)

		local __PACK_F32 = Binary_Descriptors.__PACK_F32
		local position = __PACK_F32(X, Y, Z)
		buffer.copy(b, 0, position)
		-- buffer.writef32(b, 0, X)
		-- buffer.writef32(b, 4, Y)
		-- buffer.writef32(b, 8, Z)

		if rotation_ID then
			buffer.writeu8(b, 12, rotation_ID)
		else
			buffer.writeu8(b, 12, 0x0)

			local xBasis = __PACK_F32(R00, R01, R02)
			buffer.copy(b, 13, xBasis)
			local yBasis = __PACK_F32(R10, R11, R12)
			buffer.copy(b, 13 + 12, yBasis)
			local zBasis = __PACK_F32(R20, R21, R22)
			buffer.copy(b, 13 + 24, zBasis)

			-- buffer.writef32(b, 13, R00)
			-- buffer.writef32(b, 17, R01)
			-- buffer.writef32(b, 21, R02)

			-- buffer.writef32(b, 25, R10)
			-- buffer.writef32(b, 29, R11)
			-- buffer.writef32(b, 33, R12)

			-- buffer.writef32(b, 37, R20)
			-- buffer.writef32(b, 41, R21)
			-- buffer.writef32(b, 45, R22)
		end

		return b, len
	end,
	["EnumItem"] = function(raw)
		local b_Name, Name_size = Binary_Descriptors["string"](tostring(raw.EnumType))

		local len = Name_size + 4
		local b = buffer.create(len)

		buffer.copy(b, 0, b_Name)
		buffer.writeu32(b, Name_size, raw.Value)

		return b, len
	end,
	["NumberSequence"] = nil,
	["NumberSequenceKeypoint"] = function(keypoint, b, offset)
		if not b then
			return Binary_Descriptors.__PACK_F32(keypoint.Envelope, keypoint.Time, keypoint.Value)
		end

		buffer.writef32(b, offset, keypoint.Envelope)
		offset += 4
		buffer.writef32(b, offset, keypoint.Time)
		offset += 4
		buffer.writef32(b, offset, keypoint.Value)
	end,
	["ColorSequence"] = nil,
	["ColorSequenceKeypoint"] = function(keypoint, b, offset)
		local Value = Binary_Descriptors["Color3"](keypoint.Value)

		if not b then
			b = buffer.create(20)
			offset = 0
		end

		buffer.writef32(b, offset, 0)
		offset += 4
		buffer.writef32(b, offset, keypoint.Time)
		offset += 4
		buffer.copy(b, offset, Value)

		return b, 20
	end,
	["NumberRange"] = function(raw)
		return Binary_Descriptors.__PACK_F32(raw.Min, raw.Max)
	end,
	["Rect"] = function(raw)
		return Binary_Descriptors.__PACK_MULTIPLE(Binary_Descriptors["Vector2"], raw.Min, raw.Max)
	end,
	["PhysicalProperties"] = function(raw) -- ? Not sure yet (https://github.com/RobloxAPI/spec/blob/master/properties/drafts/AttributesSerializeFull.md#physicalproperties)
		local len = 1
		if raw then
			len += 24
		end
		local b = buffer.create(len)

		buffer.writeu8(b, 0, raw and 3 or 0) -- 3 means it has set CustomPhysicalProperties & has set AcousticAbsorption, normally this would be __COUNT_BITS but AcousticAbsorption has been enabled by default

		if raw then
			buffer.writef32(b, 1, raw.Density)
			buffer.writef32(b, 5, raw.Friction)
			buffer.writef32(b, 9, raw.Elasticity)
			buffer.writef32(b, 13, raw.FrictionWeight)
			buffer.writef32(b, 17, raw.ElasticityWeight)
			buffer.writef32(b, 21, raw.AcousticAbsorption)
		end

		return b, len
	end,
	["Region3"] = function(raw)
		local Translation = raw.CFrame.Position
		local HalfSize = raw.Size * 0.5

		return Binary_Descriptors.__PACK_MULTIPLE(
			Binary_Descriptors["Vector3"],
			Translation - HalfSize, -- /App/util/Region3.cpp#L38
			Translation + HalfSize -- /App/util/Region3.cpp#L42
		)
	end,
	["Region3int16"] = function(raw)
		return Binary_Descriptors.__PACK_MULTIPLE(Binary_Descriptors["Vector3int16"], raw.Min, raw.Max)
	end,
	["Font"] = function(raw)
		local string__descriptor = Binary_Descriptors["string"]

		local b_Family, Family_size = string__descriptor(raw.Family)
		local b_CachedFaceId, CachedFaceId_size = string__descriptor("")

		local len = 3 + Family_size + CachedFaceId_size
		local b = buffer.create(len)

		local ok_w, weight = pcall(index, raw, "Weight")
		local ok_s, style = pcall(index, raw, "Style")

		buffer.writeu16(b, 0, ok_w and weight.Value or 0)
		buffer.writeu8(b, 2, ok_s and style.Value or 0)

		buffer.copy(b, 3, b_Family)
		buffer.copy(b, 3 + Family_size, b_CachedFaceId)

		return b, len
	end,
	["SecurityCapabilities"] = function(raw)
		local b = buffer.create(8)

		if raw == BASE_CAPABILITIES then
			return b, 8
		end

		Binary_Descriptors.__writei64_le(b, 0, __COUNT_CAPABILITY_BITS(raw))

		return b, 8
	end,
	["Path2DControlPoint"] = function(raw)
		return Binary_Descriptors.__PACK_MULTIPLE(
			Binary_Descriptors["UDim2"],
			raw.Position,
			raw.LeftTangent,
			raw.RightTangent
		)
	end,
	["TweenInfo"] = function(raw)
		local b = buffer.create(21)

		buffer.writef32(b, 0, raw.Time)
		buffer.writef32(b, 4, raw.DelayTime)
		buffer.writei32(b, 8, raw.RepeatCount)
		buffer.writeu32(b, 12, raw.EasingStyle.Value)
		buffer.writeu32(b, 16, raw.EasingDirection.Value)
		buffer.writeu8(b, 20, raw.Reverses and 1 or 0)

		return b, 21
	end,
}

do -- Sequences
	Binary_Descriptors["NumberSequence"] =
		Binary_Descriptors.__construct_Sequence(Binary_Descriptors["NumberSequenceKeypoint"], 12)

	Binary_Descriptors["ColorSequence"] =
		Binary_Descriptors.__construct_Sequence(Binary_Descriptors["ColorSequenceKeypoint"], 20)
end

do -- Vectors
	Binary_Descriptors.__PACK_F32 = Binary_Descriptors.__construct__PACKER(true)

	Binary_Descriptors.__PACK_I16 = Binary_Descriptors.__construct__PACKER()
end

local ESCAPES_PATTERN = "[&<>\"'\0\1-\9\11-\12\14-\31\127-\255]" -- * The safe way is to escape all five characters in text. However, the three characters " ' and > needn't be escaped in text
-- %z (\0 aka NULL) might not be needed as Roblox automatically converts it to space everywhere it seems like
-- Characters from: https://create.roblox.com/docs/en-us/ui/rich-text#escape-forms
-- * EscapesPattern should be ordered from most common to least common characters for sake of speed
-- * Might wanna use their numerical codes instead of named codes for reduced file size (Could be an Option)
-- TODO Maybe we should invert the pattern to only allow certain characters (future-proof)
local ESCAPES = {
	["&"] = "&amp;", -- 38
	["<"] = "&lt;", -- 60
	[">"] = "&gt;", -- 62
	['"'] = "&#34;", --  quot
	["'"] = "&#39;", -- apos
	["\0"] = "",
}

for rangeStart, rangeEnd in string.gmatch(ESCAPES_PATTERN, "(.)%-(.)") do
	for charCode = string.byte(rangeStart), string.byte(rangeEnd) do
		ESCAPES[string.char(charCode)] = "&#" .. charCode .. ";"
	end
end

local XML_Descriptors
XML_Descriptors = {
	__CDATA = function(raw) -- ? Normally Roblox doesn't use CDATA unless the string has newline characters (\n); We rather CDATA everything for sake of speed
		return "<![CDATA[" .. raw .. "]]>"
	end,
	__NORMALIZE_NUMBER = function(raw)
		if raw ~= raw then
			return "NAN"
		elseif raw == math.huge then
			return "INF"
		elseif raw == -math.huge then
			return "-INF"
		end

		return raw
	end,
	__NORMALIZE_RANGE = function(raw)
		return raw ~= raw and "0" or raw -- Normally we should return "-nan(ind)" instead of "0" but this adds more compatibility
	end,
	__MINMAX = function(min, max, descriptor)
		return "<min>" .. descriptor(min) .. "</min><max>" .. descriptor(max) .. "</max>"
	end,
	__PROTECTEDSTRING = function(raw) -- ? its purpose is to "protect" data from being treated as ordinary character data during processing;
		return string_find(raw, "]]>") and string.gsub(raw, ESCAPES_PATTERN, ESCAPES) or XML_Descriptors.__CDATA(raw)
	end,
	__construct_Sequence = function(keypoint_handler)
		-- The value is the text content, formatted as a space-separated list of floating point numbers.
		-- tostring(raw) also works (but way slower rn)
		-- ? Trailing whitespace after Envelope is needed for lune compatibility
		return function(raw)
			local sequence = ""

			for _, keypoint in raw.Keypoints do
				sequence ..= keypoint_handler(keypoint)
			end

			return sequence
		end
	end,
	__VECTOR = function(X, Y, Z) -- Each element is a <float>
		local Value = "<X>" .. X .. "</X><Y>" .. Y .. "</Y>" -- There is no Vector without at least two Coordinates.. (Vector1, at least on Roblox)

		if Z then
			Value ..= "<Z>" .. Z .. "</Z>"
		end

		return Value
	end,
	--------------------------------------------------------------
	--------------------------------------------------------------
	--------------------------------------------------------------
	-- AssetContentMap = function(raw) return "[]" end,  AssetContentMapSerializationEnabled	& VoxelGridNew5_PlaceFilter	FFlags; https://github.com/MarioMaster9/rbxl/blob/master/util/BinaryChunk.py#L298
	Axes = function(raw)
		-- The text of this element is formatted as an integer between 0 and 7

		return "<axes>" .. __COUNT_BITS(raw.X, raw.Y, raw.Z) .. "</axes>"
	end,

	-- ! Assuming all base64 encoded strings won't have newlines

	BinaryString = function(raw) -- ! only add raw == nil if such edge-case exists (note it)
		return raw == "" and "" or base64encode(raw)
	end,

	BrickColor = function(raw)
		return raw.Number -- * Roblox encodes the tags as "int", but this is not required for Roblox to properly decode the type. For better compatibility, it is preferred that third-party implementations encode and decode "BrickColor" tags instead. Could also use "int" or "Color3uint8"
	end,
	CFrame = function(raw)
		local X, Y, Z, R00, R01, R02, R10, R11, R12, R20, R21, R22 = raw:GetComponents()
		return XML_Descriptors.__VECTOR(X, Y, Z)
			.. "<R00>"
			.. R00
			.. "</R00><R01>"
			.. R01
			.. "</R01><R02>"
			.. R02
			.. "</R02><R10>"
			.. R10
			.. "</R10><R11>"
			.. R11
			.. "</R11><R12>"
			.. R12
			.. "</R12><R20>"
			.. R20
			.. "</R20><R21>"
			.. R21
			.. "</R21><R22>"
			.. R22
			.. "</R22>",
			"CoordinateFrame"
	end,
	-- CFrameQuat = function(raw) -- ? This will probably never release as it's not even used anywhere naturally, but there are hints it does exist as a DataType
	-- 	local X, Y, Z, R00, R01, R02, R10, R11, R12, R20, R21, R22 = raw:GetComponents()
	-- 	local trace = R00 + R11 + R22
	-- 	local S, QW, QX, QY, QZ

	-- 	if trace > 0 then
	-- 		S = math.sqrt(1 + trace) * 2
	-- 		QW = 0.25 * S
	-- 		QX = (R21 - R12) / S
	-- 		QY = (R02 - R20) / S
	-- 		QZ = (R10 - R01) / S
	-- 	elseif (R00 > R11) and (R00 > R22) then
	-- 		S = math.sqrt(1 + R00 - R11 - R22) * 2
	-- 		QW = (R21 - R12) / S
	-- 		QX = 0.25 * S
	-- 		QY = (R01 + R10) / S
	-- 		QZ = (R02 + R20) / S
	-- 	elseif R11 > R22 then
	-- 		S = math.sqrt(1 + R11 - R00 - R22) * 2
	-- 		QW = (R02 - R20) / S
	-- 		QX = (R01 + R10) / S
	-- 		QY = 0.25 * S
	-- 		QZ = (R12 + R21) / S
	-- 	else
	-- 		S = math.sqrt(1 + R22 - R00 - R11) * 2
	-- 		QW = (R10 - R01) / S
	-- 		QX = (R02 + R20) / S
	-- 		QY = (R12 + R21) / S
	-- 		QZ = 0.25 * S
	-- 	end

	-- 	return XML_Descriptors.__VECTOR(X, Y, Z)
	-- 		.. "<QX>"
	-- 		.. QX
	-- 		.. "</QX><QY>"
	-- 		.. QY
	-- 		.. "</QY><QZ>"
	-- 		.. QZ
	-- 		.. "</QZ><QW>"
	-- 		.. QW
	-- 		.. "</QW>"
	-- end,
	Color3 = function(raw) -- Each element is a <float>
		return "<R>" .. raw.R .. "</R><G>" .. raw.G .. "</G><B>" .. raw.B .. "</B>" -- ? It is recommended that Color3 is encoded with elements instead of text.
	end,
	Color3uint8 = function(raw)
		-- https://github.com/rojo-rbx/rbx-dom/blob/master/docs/xml.md#color3uint8
		-- ? It is recommended that Color3uint8 is encoded with text instead of elements.

		return 0xFF000000
			+ (math.floor(raw.R * 255) * 0x10000)
			+ (math.floor(raw.G * 255) * 0x100)
			+ math.floor(raw.B * 255)
		-- return bit32.bor(
		-- 	bit32.bor(bit32.bor(bit32.lshift(0xFF, 24), bit32.lshift(0xFF * raw.R, 16)), bit32.lshift(0xFF * raw.G, 8)),
		-- 	0xFF * raw.B
		-- )

		-- return tonumber(string.format("0xFF%02X%02X%02X",raw.R*255,raw.G*255,raw.B*255))
	end,
	ColorSequence = nil,
	ColorSequenceKeypoint = function(keypoint)
		local __NORMALIZE_RANGE = XML_Descriptors.__NORMALIZE_RANGE

		local color3 = keypoint.Value

		return __NORMALIZE_RANGE(keypoint.Time)
			.. " "
			.. __NORMALIZE_RANGE(color3.R)
			.. " "
			.. __NORMALIZE_RANGE(color3.G)
			.. " "
			.. __NORMALIZE_RANGE(color3.B)
			.. " 0 "
	end,
	Content = function(raw) -- TODO Not sure about Object & Opaque, run tests when possible
		-- * Currently the only way to tell which properties serialize (CanSave & CanLoad don't help here) is either API-2 dump or ReflectionService
		local SourceType = raw.SourceType
		return SourceType == Enum.ContentSourceType.None and "<null></null>"
			or SourceType == Enum.ContentSourceType.Uri and "<uri>" .. XML_Descriptors.string(raw.Uri) .. "</uri>"
			or SourceType == Enum.ContentSourceType.Object and "<Ref>" .. GetRef(raw.Object) .. "</Ref>"
			or SourceType == Enum.ContentSourceType.Opaque and "<Ref>" .. GetRef(raw.Opaque) .. "</Ref>"
	end,
	ContentId = function(raw) -- ! only add raw == nil if such edge-case exists (note it)
		return raw == "" and "<null></null>" or "<url>" .. XML_Descriptors.string(raw) .. "</url>", "Content" -- ~~TODO Remove "Content" str once Roblox fully releases Content DataType~~ Nvm, looks like both are using <Content> tag now (ex. EmissiveMaskContent & ColorMap)
	end,
	CoordinateFrame = function(raw)
		return "<CFrame>" .. XML_Descriptors.CFrame(raw) .. "</CFrame>"
	end,
	-- DateTime = function(raw) return raw.UnixTimestampMillis end, -- ? Not sure
	EnumItem = function(raw)
		return raw.Value, "token"
	end,
	Faces = function(raw)
		-- The text of this element is formatted as an integer between 0 and 63
		return "<faces>" .. __COUNT_BITS(raw.Right, raw.Top, raw.Back, raw.Left, raw.Bottom, raw.Front) .. "</faces>"
	end,
	Font = function(raw)
		-- TODO (OPTIONAL ELEMENT): Figure out how to determine (ContentId) <CachedFaceId><url>rbxasset://fonts/GothamSSm-Medium.otf</url></CachedFaceId>
		--[[
		? game:GetService("TextService"):GetFontMemoryData()
		? rbxasset://fonts/families/{Enum.Font.BuilderSans.Name}.json
		]]

		local ok_w, weight = pcall(index, raw, "Weight")
		local ok_s, style = pcall(index, raw, "Style")

		return "<Family>"
			.. XML_Descriptors.ContentId(raw.Family)
			.. "</Family><Weight>"
			.. (ok_w and XML_Descriptors.EnumItem(weight) or "")
			.. "</Weight><Style>"
			.. (ok_s and style.Name or "") -- Weird but this field accepts .Name of enum instead..
			.. "</Style>"
	end,
	NetAssetRef = nil,
	NumberRange = function(raw) -- tostring(raw) also works
		-- The value is the text content, formatted as a space-separated list of floating point numbers.
		local __NORMALIZE_RANGE = XML_Descriptors.__NORMALIZE_RANGE

		return __NORMALIZE_RANGE(raw.Min) .. " " .. __NORMALIZE_RANGE(raw.Max) --[[.. " "]] -- ! This might be required for compatibility; __NORMALIZE_RANGE is not needed here but it fixes the issue where "nan 10" value would reset to "0 0"
	end,
	NumberSequence = nil,
	NumberSequenceKeypoint = function(keypoint)
		local __NORMALIZE_RANGE = XML_Descriptors.__NORMALIZE_RANGE

		return __NORMALIZE_RANGE(keypoint.Time)
			.. " "
			.. __NORMALIZE_RANGE(keypoint.Value)
			.. " "
			.. __NORMALIZE_RANGE(keypoint.Envelope)
			.. " "
	end,
	-- Path2DControlPoint = function(raw)  -- ? Not sure
	-- 	local udim2 = XML_Descriptors.UDim2
	-- 	return "<Position>"
	-- 		.. udim2(raw.Position)
	-- 		.. "</Position>"
	-- 		.. "<LeftTangent>"
	-- 		.. udim2(raw.LeftTangent)
	-- 		.. "</LeftTangent>"
	-- 		.. "<RightTangent>"
	-- 		.. udim2(raw.RightTangent)
	-- 		.. "</RightTangent>"
	-- end,

	PhysicalProperties = function(raw)
		--[[
			Contains at least one CustomPhysics element, which is interpreted according to the bool type. If this value is true, then the tag also contains an element for each component of the PhysicalProperties:

			Density
			Friction
			Elasticity
			FrictionWeight
			ElasticityWeight
			AcousticAbsorption

			The value of each component is represented by the text content formatted as a 32-bit floating point number (see float)
		]]

		local CustomPhysics = "<CustomPhysics>" .. XML_Descriptors.bool(raw and true or false) .. "</CustomPhysics>"

		return raw
				and CustomPhysics .. "<Density>" .. raw.Density .. "</Density><Friction>" .. raw.Friction .. "</Friction><Elasticity>" .. raw.Elasticity .. "</Elasticity><FrictionWeight>" .. raw.FrictionWeight .. "</FrictionWeight><ElasticityWeight>" .. raw.ElasticityWeight .. "</ElasticityWeight><AcousticAbsorption>" .. raw.AcousticAbsorption .. "</AcousticAbsorption>"
			or CustomPhysics
	end,
	-- ProtectedString = function(raw) return tostring(raw), "ProtectedString" end,
	Ray = function(raw)
		local vector3 = XML_Descriptors.Vector3

		return "<origin>" .. vector3(raw.Origin) .. "</origin><direction>" .. vector3(raw.Direction) .. "</direction>"
	end,
	Rect = function(raw)
		return XML_Descriptors.__MINMAX(raw.Min, raw.Max, XML_Descriptors.Vector2), "Rect2D"
	end,
	Region3 = function(raw) -- ? Not sure about xml format yet, the math is correct though (/Network/Replicator.cpp#L1306)
		local Translation = raw.CFrame.Position
		local HalfSize = raw.Size * 0.5

		return XML_Descriptors.__MINMAX(
			Translation - HalfSize, -- /App/util/Region3.cpp#L38
			Translation + HalfSize, -- /App/util/Region3.cpp#L42
			XML_Descriptors.Vector3
		)
	end,
	Region3int16 = function(raw) -- ? Not sure yet (/App/v8tree/EnumProperty.cpp#L346)
		return XML_Descriptors.__MINMAX(raw.Min, raw.Max, XML_Descriptors.Vector3int16)
	end,

	-- ReplicationPV = function(raw) -- ? Not sure yet
	-- 	local vector3 = XML_Descriptors.Vector3

	-- 	return "<RotationalVelocity>"
	-- 		.. vector3(raw.RotationalVelocity)
	-- 		.. "</RotationalVelocity><LinearVelocity>"
	-- 		.. vector3(raw.LinearVelocity)
	-- 		.. "</LinearVelocity><Position>"
	-- 		.. XML_Descriptors.CFrame(raw.Position)
	-- 		.. "</Position>"
	-- end,

	SharedString = function(raw)
		return SharedStrings[XML_Descriptors.BinaryString(raw)]
	end,
	SecurityCapabilities = function(raw)
		if raw == BASE_CAPABILITIES then
			return 0
		end

		return __COUNT_CAPABILITY_BITS(raw)
	end,
	-- SystemAddress = function(raw) return raw end, -- PeerId? systemAddress as a string in the format "IP|Port", "|" being portDelineator, should not be '.', ':', '%', '-', '/', a number, or a-f  -- ? Not sure (binaryAddress)
	-- TweenInfo = function(raw) -- ? Not sure
	-- 	local __NORMALIZE_NUMBER = XML_Descriptors.__NORMALIZE_NUMBER
	-- 	local EnumItem = XML_Descriptors.EnumItem

	-- 	return "<Time>"
	-- 		.. __NORMALIZE_NUMBER(raw.Time)
	-- 		.. "</Time><DelayTime>"
	-- 		.. __NORMALIZE_NUMBER(raw.DelayTime)
	-- 		.. "</DelayTime><RepeatCount>"
	-- 		.. __NORMALIZE_NUMBER(raw.RepeatCount)
	-- 		.. "</RepeatCount><Reverses>"
	-- 		.. XML_Descriptors.bool(raw.Reverses)
	-- 		.. "</Reverses><EasingDirection>"
	-- 		.. enum(raw.EasingDirection)
	-- 		.. "</EasingDirection><EasingStyle>"
	-- 		.. enum(raw.EasingStyle)
	-- 		.. "</EasingStyle>"
	-- end,
	UDim = function(raw)
		--[[
			S: Represents the Scale component. Interpreted as a <float>.
			O: Represents the Offset component. Interpreted as an <int>.
		]]

		return "<S>" .. raw.Scale .. "</S><O>" .. raw.Offset .. "</O>"
	end,
	UDim2 = function(raw)
		--[[
			XS: Represents the X.Scale component. Interpreted as a <float>.
			XO: Represents the X.Offset component. Interpreted as an <int>.
			YS: Represents the Y.Scale component. Interpreted as a <float>.
			YO: Represents the Y.Offset component. Interpreted as an <int>.
		]]

		local X, Y = raw.X, raw.Y

		return "<XS>"
			.. X.Scale
			.. "</XS><XO>"
			.. X.Offset
			.. "</XO><YS>"
			.. Y.Scale
			.. "</YS><YO>"
			.. Y.Offset
			.. "</YO>"
	end,

	UniqueId = function(raw)
		-- 	--[[
		-- 		UniqueId properties might be random everytime Studio saves a place file
		-- 		and don't have a use right now outside of packages, which SSI doesn't
		-- 		account for anyway. They generate diff noise, so we shouldn't serialize
		-- 		them until we have to.
		-- 	]]
		-- 	-- https://github.com/MaximumADHD/Roblox-Client-Tracker/blob/master/LuaPackages/Packages/_Index/ApolloClient/ApolloClient/utilities/common/makeUniqueId.lua#L68
		return string.gsub(raw, "-", "") -- seems to be string type by default
	end,

	-- User = function(raw)
	-- 	return raw:ToString() -- ? not sure yet
	-- end,

	Vector2 = function(raw)
		--[[
			X: Represents the X component. Interpreted as a <float>.
			Y: Represents the Y component. Interpreted as a <float>.
		]]
		return XML_Descriptors.__VECTOR(raw.X, raw.Y)
	end,
	Vector2int16 = nil,
	-- Vector2int16 = Descriptors.Vector2, -- except as <int>
	Vector3 = function(raw)
		--[[
			X: Represents the X component. Interpreted as a <float>.
			Y: Represents the Y component. Interpreted as a <float>.
			Z: Represents the Z component. Interpreted as a <float>.
		]]
		return XML_Descriptors.__VECTOR(raw.X, raw.Y, raw.Z)
	end,
	Vector3int16 = nil,
	-- Vector3int16 = Descriptors.Vector3, -- except as <int>\
	bool = function(raw)
		return raw and "true" or "false"
	end,
	double = nil, -- Float64
	float = nil, -- Float32
	int = nil, -- Int32
	int64 = nil, -- Int64 (long)
	string = function(raw)
		return (raw == nil or raw == "") and ""
			or string_find(raw, "]]>") and string.gsub(raw, ESCAPES_PATTERN, ESCAPES)
			or XML_Descriptors.__CDATA(string.gsub(raw, "\0", ""))
	end,

	--------------------------------------------------------------
	-----------%localappdata%/Roblox/GlobalSettings_13.xml--------
	-----------------------settings().Studio----------------------
	--------------------------------------------------------------
	-- QDir = function(raw) -- ? Not sure
	-- 	return raw
	-- end,
	-- QFont = function(raw) -- ? Not sure
	-- 	return raw
	-- end,
}

do -- Sequences
	XML_Descriptors.NumberSequence = XML_Descriptors.__construct_Sequence(XML_Descriptors.NumberSequenceKeypoint)

	XML_Descriptors.ColorSequence = XML_Descriptors.__construct_Sequence(XML_Descriptors.ColorSequenceKeypoint)
end

for descriptorName, redirectName in
	{
		NetAssetRef = "SharedString",
		Vector2int16 = "Vector2",
		Vector3int16 = "Vector3",
		double = "__NORMALIZE_NUMBER",
		float = "__NORMALIZE_NUMBER",
		int = "__NORMALIZE_NUMBER",
		int64 = "__NORMALIZE_NUMBER",
	}
do
	XML_Descriptors[descriptorName] = XML_Descriptors[redirectName]
end

local ClassList, FetchAPI

do
	local ClassPropertyExceptions = ArrayToDict({
		Whitelist = {
			MeshPart = { "CollisionFidelity" },
			PartOperation = { "CollisionFidelity" },
			TriangleMeshPart = { "CollisionFidelity" },
		},
		Blacklist = {
			LuaSourceContainer = { "ScriptGuid" },
			Instance = { "UniqueId", "HistoryId" },
		},
	}, true)

	local function AttributesSerialize(attrs, header_bytes)
		-- * There are certain restrictions for names of attributes
		-- https://create.roblox.com/docs/reference/engine/classes/Instance#SetAttribute
		-- But it seems like even if those are present, Studio still opens the file just fine
		-- So there is no need to check for them currently

		-- ? Return early for empty tags (this proved equally as fast when done using counter/next)

		local attrs_n = 0
		local buffer_size = 4
		local attrs_sorted = {}
		local attrs_formatted = table.clone(attrs)

		if header_bytes then
			buffer_size += #header_bytes
		end

		for attr, val in attrs do
			attrs_n += 1
			attrs_sorted[attrs_n] = attr

			local Type = typeof(val)

			local Descriptor = Binary_Descriptors[Type]
			local attr_size

			attrs_formatted[attr], attr_size = Descriptor(val)

			buffer_size += 5 + #attr + attr_size
		end

		table.sort(attrs_sorted)

		local b = buffer.create(buffer_size)

		local offset = 0

		if header_bytes then
			for _, header_byte in header_bytes do
				buffer.writeu8(b, offset, header_byte)
				offset += 1
			end
		end

		buffer.writeu32(b, offset, attrs_n)
		offset += 4

		local string__descriptor = Binary_Descriptors["string"]
		for _, attr in attrs_sorted do
			local b_Name, Name_size = string__descriptor(attr)

			buffer.copy(b, offset, b_Name)
			offset += Name_size

			buffer.writeu8(b, offset, attr_Type_IDs[typeof(attrs[attr])])
			offset += 1

			local bb = attrs_formatted[attr]

			buffer.copy(b, offset, bb)
			offset += buffer.len(bb)
		end

		return buffer.tostring(b)
	end

	local function AttenuationSerialize(attenuations)
		if not next(attenuations) then
			return "\0" -- ? [CONSTANT] Version byte (likely)
		end

		local attenuations_n = 0

		local attenuations_sorted = {}

		for key in attenuations do
			attenuations_n += 1
			attenuations_sorted[attenuations_n] = key
		end

		table.sort(attenuations_sorted) -- ? Seems to be sorted by default, just in case

		local b = buffer.create(1 + attenuations_n * 8)

		local offset = 1
		for _, key in attenuations_sorted do
			buffer.writef32(b, offset, key)
			offset += 4
			buffer.writef32(b, offset, attenuations[key]) -- volume
			offset += 4
		end

		return buffer.tostring(b)
	end

	local function TransformsSerialize(transforms)
		local transforms_n = #transforms

		if transforms_n == 0 then
			return "\1\0\0\0\0\0\0\0"
		end

		local b = buffer.create(8 + transforms_n * 48)

		buffer.writeu32(b, 0, 1) -- ? [CONSTANT] Version byte (likely)
		buffer.writeu32(b, 4, transforms_n)

		local __PACK_F32 = Binary_Descriptors.__PACK_F32

		local offset = 8
		for _, transform in transforms do
			local X, Y, Z, R00, R01, R02, R10, R11, R12, R20, R21, R22 = transform:GetComponents()

			local xBasis = __PACK_F32(R00, R01, R02)
			buffer.copy(b, offset, xBasis)
			offset += 12

			local yBasis = __PACK_F32(R10, R11, R12)
			buffer.copy(b, offset, yBasis)
			offset += 12

			local zBasis = __PACK_F32(R20, R21, R22)
			buffer.copy(b, offset, zBasis)
			offset += 12

			local position = __PACK_F32(X, Y, Z)
			buffer.copy(b, offset, position)
			offset += 12
		end

		return buffer.tostring(b)
	end

	local NotScriptableFixes = { --[[
		For more info:
		- https://github.com/luau/UniversalSynSaveInstance/blob/main/Tools/NotScriptable-Related/Potentially%20Missing%20Properties%20Dumper/Potentially%20Missing%20Properties%20Dumper.luau
		- https://github.com/luau/UniversalSynSaveInstance/blob/main/Tools/NotScriptable-Related/NotScriptable%20Dumper/NotScriptable%20Dumper.py
		]]
		Instance = {
			AttributesSerialize = function(instance)
				local attrs = instance:GetAttributes()

				if not next(attrs) then
					return ""
				end

				return AttributesSerialize(attrs)
			end,
			DefinesCapabilities = "Sandboxed",
			Tags = function(instance)
				-- https://github.com/RobloxAPI/spec/blob/master/properties/Tags.md

				local tags = service.CollectionService:GetTags(instance) -- ? Seems faster than instance:GetTags

				if #tags == 0 then
					return ""
				end

				return table.concat(tags, "\0")
			end,
		},
		Path2D = {
			PropertiesSerialize = function(instance)
				local control_points = instance:GetControlPoints()
				local control_points_n = #control_points

				if control_points_n == 0 then
					return "\0\0\0\0"
				end

				local b = buffer.create(4 + control_points_n * 49)
				buffer.writeu32(b, 0, control_points_n)

				local TypeID_Path2DControlPoint = attr_Type_IDs["Path2DControlPoint"]
				local Path2DControlPoint_descriptor = Binary_Descriptors["Path2DControlPoint"]

				local offset = 4
				for i, point in control_points do
					local buf = Path2DControlPoint_descriptor(point)

					buffer.writeu8(b, offset, TypeID_Path2DControlPoint)
					offset += 1

					buffer.copy(b, offset, buf)
					offset += 48
				end

				return buffer.tostring(b)
			end,
		},
		PlayerEmulatorService = {
			SerializedEmulatedPolicyInfo = function(instance)
				local EmulatedPolicyInfo = instance:GetEmulatedPolicyInfo()

				if not next(EmulatedPolicyInfo) then
					return ""
				end

				return AttributesSerialize(EmulatedPolicyInfo)
			end,
		},
		StyleRule = {
			PropertiesSerialize = function(instance)
				local props = instance:GetProperties()

				if not next(props) then
					return "\0\0\0\0"
				end

				return AttributesSerialize(props)
			end,
			PropertyTransitionsSerialize = function(instance)
				local transitions = instance:GetPropertyTransitions()

				if not next(transitions) then
					return "\2\0\0\0\0\0"
				end

				return AttributesSerialize(transitions, { 0x02, 0x00 })
			end,
		},
		StyleQuery = {
			ConditionsSerialize = function(instance)
				local props = instance:GetConditions()

				if not next(props) then
					return "\0\0\0\0"
				end

				return AttributesSerialize(props)
			end,
		},
		MarkerCurve = {
			ValuesAndTimes = function(instance)
				local markers = instance:GetMarkers()
				local markers_n = #markers

				if markers_n == 0 then
					-- return "" -- Seems to also work
					return "\2\0\0\0\0\0\0\0\1\0\0\0\0\0\0\0"
				end

				local strings_size = 0
				for i, marker in markers do
					strings_size += #marker.Value + 1
				end

				local b = buffer.create(8 + strings_size + 8 + (markers_n * 4))

				-- Values section
				buffer.writeu32(b, 0, 2) -- Constant
				buffer.writeu32(b, 4, markers_n)

				local offset = 8
				for i, marker in markers do
					local value = marker.Value
					buffer.writestring(b, offset, value)
					offset += #value + 1
					-- buffer.writeu8(b, offset, 0) -- Null terminator
					-- offset += 1
				end

				-- Times section (as 2400x scaled integers)
				buffer.writeu32(b, offset, 1) -- Constant
				offset += 4
				buffer.writeu32(b, offset, markers_n)
				offset += 4

				for i, marker in markers do
					local scaled_time = math.round(marker.Time * 2400)
					buffer.writeu32(b, offset, scaled_time)
					offset += 4
				end

				return buffer.tostring(b)
			end,
		},
		AnimationNodeDefinition = {
			InputPinData = function(instance)
				local input_pins = instance:GetInputPins()

				local input_pins_n = #input_pins

				if input_pins_n == 0 then
					return "\1\0\0\0\0\0\0\0"
				end

				local buffer_size = 8

				for _, pin in input_pins do
					buffer_size += 4 + #pin
				end

				local b = buffer.create(buffer_size)

				buffer.writeu32(b, 0, 1) -- ? [CONSTANT] Version byte (likely)
				buffer.writeu32(b, 4, input_pins_n)

				local string__descriptor = Binary_Descriptors["string"]
				local offset = 8
				for _, pin in input_pins do
					local b_pin, pin_size = string__descriptor(pin)

					buffer.copy(b, offset, b_pin)
					offset += pin_size
				end

				return buffer.tostring(b)
			end,
		},
		AnimationClip = {
			GuidBinaryString = function(instance) -- RobloxScriptSecurity
				local cleanGuid = string.gsub(instance.Guid, "[{}-]", "")
				local bytes = buffer.create(16)

				for i = 0, 15 do
					local hexByte = string.sub(cleanGuid, (i * 2) + 1, (i * 2) + 2)
					local val = tonumber(hexByte, 16) or 0
					buffer.writeu8(bytes, i, val)
				end

				return buffer.tostring(bytes)
			end,
		},
		AnimationRigData = {
			label = function(instance)
				local labels = instance:GetLabels() -- RobloxScriptSecurity
				local labels_n = #labels

				if labels_n == 0 then
					return "\1\0\0\0\0\0\0\0"
				end

				local b = buffer.create(8 + labels_n * 4)

				buffer.writeu32(b, 0, 1) -- ? [CONSTANT] Version byte (likely)
				buffer.writeu32(b, 4, labels_n)

				local offset = 8

				for _, label in labels do
					buffer.writeu32(b, offset, label)
					offset += 4
				end

				return buffer.tostring(b)
			end,
			name = function(instance)
				local names = instance:GetNames() -- RobloxScriptSecurity
				local names_n = #names

				if names_n == 0 then
					return "\1\0\0\0\0\0\0\0"
				end

				local buffer_size = 8

				for _, name in names do
					buffer_size += 4 + #name
				end

				local b = buffer.create(buffer_size)

				buffer.writeu32(b, 0, 1) -- ? [CONSTANT] Version byte (likely)
				buffer.writeu32(b, 4, names_n)

				local offset = 8

				for _, name in names do
					buffer.writeu32(b, offset, #name)
					offset += 4
				end
				for _, name in names do
					buffer.writestring(b, offset, name)
					offset += #name
				end

				return buffer.tostring(b)
			end,
			parent = function(instance)
				local parents = instance:GetParents() -- RobloxScriptSecurity
				local parents_n = #parents

				if parents_n == 0 then
					return "\1\0\0\0\0\0\0\0"
				end

				local b = buffer.create(8 + #parents * 2)

				buffer.writeu32(b, 0, 1) -- ? [CONSTANT] Version byte (likely)
				buffer.writeu32(b, 4, parents_n)

				local offset = 8

				for _, parent in parents do
					buffer.writeu16(b, offset, parent) -- ? likely u8 with \0 (Null) terminators but this is safer in case they overflow beyond 255 values
					offset += 2
				end

				return buffer.tostring(b)
			end,
			postTransform = function(instance)
				return TransformsSerialize(instance:GetPostTransforms()) -- RobloxScriptSecurity
			end,
			preTransform = function(instance)
				return TransformsSerialize(instance:GetPreTransforms()) -- RobloxScriptSecurity
			end,
			transform = function(instance)
				return TransformsSerialize(instance:GetTransforms()) -- RobloxScriptSecurity
			end,
		},
		AudioDeviceInput = {
			AccessList = function(instance) -- CanSave & CanLoad false
				local userid_accesslist = instance:GetUserIdAccessList()

				local uid_n = #userid_accesslist

				if uid_n == 0 then
					return ""
				end

				local b = buffer.create(uid_n * 8)

				local __writei64_le = Binary_Descriptors.__writei64_le

				local offset = 0
				for _, user_id in userid_accesslist do
					__writei64_le(b, offset, user_id)
					offset += 8
				end

				return buffer.tostring(b)
			end,
		},
		AudioEmitter = {
			AngleAttenuation = function(instance)
				return AttenuationSerialize(instance:GetAngleAttenuation())
			end,
			DistanceAttenuation = function(instance)
				return AttenuationSerialize(instance:GetDistanceAttenuation())
			end,
		},
		AudioListener = {
			AngleAttenuation = function(instance)
				return AttenuationSerialize(instance:GetAngleAttenuation())
			end,
			DistanceAttenuation = function(instance)
				return AttenuationSerialize(instance:GetDistanceAttenuation())
			end,
		},
		DebuggerBreakpoint = { line = "Line" }, -- ? This shouldn't appear in live games (try to prove this wrong)
		BallSocketConstraint = { MaxFrictionTorqueXml = "MaxFrictionTorque" },
		BasePart = {
			Color3uint8 = "Color",
			MaterialVariantSerialized = "MaterialVariant",
			size = "Size",
			siz = "Size",
		},
		DoubleConstrainedValue = { value = "Value" },
		IntConstrainedValue = { value = "Value" },

		CustomEvent = {
			PersistedCurrentValue = function(instance)
				local receiver = instance:GetAttachedReceivers()[1]
				if receiver then
					return receiver:GetCurrentValue()
				end

				local tempReceiver = Instance.new("CustomEventReceiver")
				local clone = Instance.fromExisting(instance)

				tempReceiver.Source = clone
				local value = tempReceiver:GetCurrentValue()

				tempReceiver:Destroy()
				clone:Destroy()

				return value
			end,
		},

		-- Lighting = {
		-- 	ExtendLightRangeTo120 = function() -- Seems default true now
		-- 		local light = Instance.new("PointLight")
		-- 		light.Range = 200
		-- 		return light.Range == 120 -- Ideally cache
		-- 	end,
		-- },

		Terrain = {
			AcquisitionMethod = "LastUsedModificationMethod", -- ? Not sure, RobloxScriptSecurity
			-- Material = function(instance) -- EnableMaterialSlotTable FFlag, uncomment once GetMaterialSlot is enabled
			-- 	local slots = {}
			-- 	for slotIndex = 2, 1e9 do
			-- 		local ok, baseMaterial, materialVariant, color =
			-- 			pcall(instance.GetMaterialSlot, instance, slotIndex)

			-- 		if ok then
			-- 			if baseMaterial then
			-- 				table.insert(
			-- 					slots,
			-- 					{
			-- 						slotIndex = slotIndex,
			-- 						baseMaterial = baseMaterial,
			-- 						materialVariant = materialVariant,
			-- 						color = color,
			-- 					}
			-- 				)
			-- 			end
			-- 		else
			-- 			break
			-- 		end
			-- 	end

			-- 	local size = 8 -- header

			-- 	for _, slot in slots do
			-- 		size += 15 + #slot.materialVariant
			-- 	end

			-- 	local b = buffer.create(size)
			-- 	local offset = 0

			-- 	-- header
			-- 	buffer.writeu32(b, offset, 1) -- version
			-- 	offset += 4

			-- 	buffer.writeu32(b, offset, #slots)
			-- 	offset += 4

			-- 	for _, slot in slots do
			-- 		buffer.writeu32(b, offset, slot.slotIndex)
			-- 		offset += 4

			-- 		buffer.writeu8(b, offset, (slot.color.R * 255))
			-- 		offset += 1
			-- 		buffer.writeu8(b, offset, (slot.color.G * 255))
			-- 		offset += 1
			-- 		buffer.writeu8(b, offset, (slot.color.B * 255))
			-- 		offset += 1

			-- 		buffer.writeu32(b, offset, slot.baseMaterial.Value)
			-- 		offset += 4

			-- 		buffer.writeu32(b, offset, #slot.materialVariant)
			-- 		offset += 4

			-- 		buffer.writestring(b, offset, slot.materialVariant)
			-- 		offset += #slot.materialVariant
			-- 	end

			-- 	return buffer.tostring(b)
			-- end,
			MaterialColors = function(instance) -- https://github.com/RobloxAPI/spec/blob/master/properties/MaterialColors.md
				-- TODO Use code below once GetFirstCustomMaterialSlotIndex & GetMaterialSlot are enabled
				--[[
				local colors = {}
				for slotIndex = 0, instance:GetFirstCustomMaterialSlotIndex() - 1 do -- ! GetFirstCustomMaterialSlotIndex was removed
					local o, baseMaterial, materialVariant, color = pcall(instance.GetMaterialSlot, instance, slotIndex)

					if o then
						if color then
							table.insert(colors, color)
						end
					else
						break
					end
				end
				local b = buffer.create(#colors * 3)
				local offset = 0
				for _, color in colors do
					buffer.writeu8(b, offset, (color.R * 255))
					offset += 1
					buffer.writeu8(b, offset, (color.G * 255))
					offset += 1
					buffer.writeu8(b, offset, (color.B * 255))
					offset += 1
				end
				]]

				local TERRAIN_MATERIAL_COLORS =
					{ --https://github.com/rojo-rbx/rbx-dom/blob/master/rbx_dom_lua/src/customProperties.lua#L5
						Enum.Material.Grass,
						Enum.Material.Slate,
						Enum.Material.Concrete,
						Enum.Material.Brick,
						Enum.Material.Sand,
						Enum.Material.WoodPlanks,
						Enum.Material.Rock,
						Enum.Material.Glacier,
						Enum.Material.Snow,
						Enum.Material.Sandstone,
						Enum.Material.Mud,
						Enum.Material.Basalt,
						Enum.Material.Ground,
						Enum.Material.CrackedLava,
						Enum.Material.Asphalt,
						Enum.Material.Cobblestone,
						Enum.Material.Ice,
						Enum.Material.LeafyGrass,
						Enum.Material.Salt,
						Enum.Material.Limestone,
						Enum.Material.Pavement,
					}

				local b = buffer.create(69) -- 69 bytes: 6 reserved + 63 for colors (21 materials * 3 components)
				local offset = 6 -- 6 reserved bytes

				for _, material in TERRAIN_MATERIAL_COLORS do
					local color = instance:GetMaterialColor(material)
					buffer.writeu8(b, offset, (color.R * 255))
					offset += 1
					buffer.writeu8(b, offset, (color.G * 255))
					offset += 1
					buffer.writeu8(b, offset, (color.B * 255))
					offset += 1
				end

				return buffer.tostring(b)
			end,
		},
		TriangleMeshPart = {
			FluidFidelityInternal = "FluidFidelity",
		},
		MeshPart = {
			InitialSize = "MeshSize",
			MeshID = "MeshId",
			VertexCount = function(instance) -- RobloxSecurity
				local meshId = instance.MeshId
				if meshId == "" then
					return __BREAK
				end
				return #service.UGCValidationService:GetMeshVerts(meshId)
			end,
		},
		PartOperation = { InitialSize = "MeshSize" },
		Part = { shape = "Shape", shap = "Shape" },
		TrussPart = { style = "Style" },
		FormFactorPart = {
			formFactorRaw = "FormFactor",
		},
		Fire = { heat_xml = "Heat", size_xml = "Size" },
		Humanoid = {
			Health_XML = "Health",
			InternalBodyScale = function(instance) -- RobloxScriptSecurity
				-- X - BodyWidthScale
				-- Y - BodyHeightScale
				-- Z - BodyDepthScale
				local a = instance.RootPart

				if not a then
					return __BREAK
				end

				return instance:GetAccessoryHandleScale(a, Enum.BodyPartR15.RootPart)
			end,
			InternalHeadScale = function(instance) -- RobloxScriptSecurity
				-- HeadScale
				local a = instance.Parent and instance.Parent:FindFirstChild("Head")

				if not a then
					return __BREAK
				end

				return instance:GetAccessoryHandleScale(a, Enum.BodyPartR15.Head).X -- X, Y, Z seem to be always equal
			end,
			NetworkHumanoidState = function(instance) -- CanSave & CanLoad false
				return instance:GetState()
			end,
		},
		HumanoidDescription = {
			AccessoryBlob = function(instance)
				local blob = {}

				for _, acc in instance:GetAccessories(false) do
					table.insert(blob, {
						AssetId = acc.AssetId,
						Order = acc.Order,
						AccessoryType = acc.AccessoryType.Name,
						Puffiness = acc.Puffiness,
					})
				end

				return service.HttpService:JSONEncode(blob)
			end,
			EmotesDataInternal = function(instance)
				local emotes_data = ""
				for name, ids in instance:GetEmotes() do
					emotes_data ..= name .. "^" .. table.concat(ids, "^") .. "^\\"
				end
				return emotes_data
			end,
			EquippedEmotesDataInternal = function(instance)
				local equipped_emotes_data = ""
				for _, emote in instance:GetEquippedEmotes() do
					equipped_emotes_data ..= emote.Slot .. "^" .. emote.Name .. "\\"
				end
				return equipped_emotes_data
			end,
		},
		LocalizationTable = {
			Contents = function(instance)
				return instance:GetContents() --service.HttpService:JSONEncode(instance:GetEntries())
			end,
		},
		MaterialService = { Use2022MaterialsXml = "Use2022Materials" }, -- RobloxScriptSecurity
		VideoPlayer = {
			PlayingReplicating = "IsPlaying", -- CanSave & CanLoad false
		},

		Model = {
			ModelMeshCFrame = function(instance)
				return instance:GetModelCFrame() -- GetBoundingBox
			end,
			ModelMeshSize = function(instance)
				return instance:GetExtentsSize() -- GetBoundingBox, GetModelSize
			end,
			Scale = function(instance) -- CanSave & CanLoad false
				return instance:GetScale()
			end,
			ScaleFactor = function(instance)
				return instance:GetScale()
			end,
			WorldPivotData = "WorldPivot", -- TODO This doesn't accurately represent whether optional type property is present or not (it's never nil), gethiddenproperty or gethiddenproperty_fallback is preferred
		},
		PackageLink = {
			PackageContentSerialize = "PackageContent",
			PackageIdSerialize = "PackageId",
			VersionIdSerialize = "VersionNumber",
		},
		Players = { MaxPlayersInternal = "MaxPlayers", PreferredPlayersInternal = "PreferredPlayers" }, -- ? Only needed for execs that lack LocalUserSecurity (Level 2, 5, 9), even so, it's a pretty useless information as it can be viewed elsewhere

		StarterPlayer = { AvatarJointUpgrade_SerializedRollout = "AvatarJointUpgrade" }, -- RobloxScriptSecurity
		Smoke = { size_xml = "Size", opacity_xml = "Opacity", riseVelocity_xml = "RiseVelocity" },
		Sound = {
			xmlRead_MinDistance_3 = "RollOffMinDistance", -- * Also MinDistance
			xmlRead_MaxDistance_3 = "RollOffMaxDistance", -- * Also MaxDistance
		},
		ViewportFrame = {
			CameraCFrame = function(instance)
				local CurrentCamera = instance.CurrentCamera

				return CurrentCamera and CurrentCamera.CFrame or CFrame.identity
			end,
			CameraFieldOfView = function(instance)
				local CurrentCamera = instance.CurrentCamera

				return math.rad(CurrentCamera and CurrentCamera.FieldOfView or 70)
			end,
		},
		WeldConstraint = {
			CFrame0 = function(instance)
				local Part0, Part1 = instance.Part0, instance.Part1

				return Part0 and Part1 and Part0.CFrame:ToObjectSpace(Part1.CFrame) or CFrame.identity
			end,
			CFrame1 = function(instance)
				local Part0, Part1 = instance.Part0, instance.Part1

				return Part0 and Part1 and Part1.CFrame:ToObjectSpace(Part0.CFrame) or CFrame.identity
			end,
			Part0Internal = "Part0",
			Part1Internal = "Part1",
			State = function(instance)
				return __COUNT_BITS(instance.Enabled, instance.Active)
			end,
		},
		Workspace = {
			-- SignalBehavior2 = "SignalBehavior", -- * Both are NotScriptable so it doesn't make sense to keep
			CollisionGroupData = function()
				local collision_groups = game:GetService("PhysicsService"):GetRegisteredCollisionGroups()

				local col_groups_n = #collision_groups

				if col_groups_n == 0 then
					return "\1\0"
				end

				local buffer_size = 2 -- Initial size

				for _, group in collision_groups do
					buffer_size += 7 + #group.name
				end

				local b = buffer.create(buffer_size)

				buffer.writeu8(b, 0, 1) -- ? [CONSTANT] Version byte (likely)
				buffer.writeu8(b, 1, col_groups_n) -- Group count

				local TypeID_int32 = attr_Type_IDs["int32"]
				local offset = 2
				for i, group in collision_groups do
					local name, id, mask = group.name, i - 1, group.mask
					local name_len = #name

					buffer.writeu8(b, offset, id) -- ID
					offset += 1

					buffer.writeu8(b, offset, TypeID_int32) -- ? Type ID for int32 (0x04)
					offset += 1

					buffer.writei32(b, offset, mask) -- Mask value as signed 32-bit integer
					offset += 4

					buffer.writeu8(b, offset, name_len) -- Name length
					offset += 1
					buffer.writestring(b, offset, name) -- Name
					offset += name_len
				end

				return buffer.tostring(b)
			end,
		},
	}
	for _, enum_item in Enum.Material:GetEnumItems() do
		NotScriptableFixes.MaterialService[enum_item.Name .. "Name"] = function(instance)
			return instance:GetBaseMaterialOverride(enum_item)
		end
	end

	FetchAPI = function()
		-- Credits @MaximumADHD

		local API_Dump

		local Max_SecurityCapabilities = SecurityCapabilities.new(unpack(Enum.SecurityCapability:GetEnumItems()))
		local filter = { Security = Max_SecurityCapabilities, ExcludeDisplay = true, ExcludeInherited = true }

		-- ! exact version match is preferred, mismatched dump versions might result in saveinstance trying to save properties that your client doesn't have yet
		local APIDUMP_FETCHERS = {
			[1] = function()
				local res = readfile(FULL_VERSION)
				if res and res ~= "" and service.HttpService:JSONDecode(res) then
					return res
				end
			end,
			[2] = function() -- version-history.json -> exact_match -> zbeta -> LIVE -> sibling major matches
				local client_version_str = tostring(CLIENT_VERSION)
				local dump
				local matching_versions, matched, is_matched, exact_match = {}, {}
				local function process_line(line, noinsert)
					local file_version, patch_commit, version_hash =
						string.match(line, '"%d+%.(%d+)%.([^"]+)": "(version%-[^"]+)')
					if file_version == client_version_str then
						is_matched = true
						if version_hash and not matched[version_hash] then -- ! this might cause issues if different file_versions point to the same version_hash (never happened)
							matched[version_hash] = true
							if not noinsert then -- to avoid fetching duplicates
								table.insert(matching_versions, version_hash) -- ? Retain the order (by latest)
							end
							if string.sub(FULL_VERSION, -#patch_commit) == patch_commit then
								return version_hash -- exact match
							end
						end
					elseif is_matched then
						return false -- stop iteration
					end
				end

				-- ! Assumes Normal dumps never include Default; Full dumps always do.
				local function isFullDump(classes)
					if not classes then
						return false
					end
					for _, class in classes do
						for _, member in class.Members do
							if member.MemberType == "Property" then
								return member.Default ~= nil
							end
						end
					end
					return false -- no properties found at all; treat as inconclusive/not full
				end

				local function tryFetchDump(url)
					local ok, decoded = pcall(function()
						local raw = game:HttpGet(url, true)
						return service.HttpService:JSONDecode(raw)
					end)
					return ok and decoded or nil
				end

				local function fetchFullApiDump(hash)
					-- Primary: Roblox CDN (only WindowsStudio64 hashes seem supported here)
					local decoded = tryFetchDump("https://setup.rbxcdn.com/" .. hash .. "-Full-API-Dump.json")
					if decoded and isFullDump(decoded.Classes) then
						return service.HttpService:JSONEncode(decoded.Classes) -- minify it
					end

					-- Fallback: our own archived full dumps, in case Roblox's endpoint
					-- silently returned a normal dump instead of a full one (or 404'd).
					decoded = tryFetchDump(
						"https://raw.githubusercontent.com/setup-rbxcdn/roblox-full-api-dumps/refs/heads/main/full-dumps/"
							.. hash
							.. "-Full-API-Dump.json"
					)
					if decoded and isFullDump(decoded.Classes) then -- isFullDump check is useless here but why not
						return service.HttpService:JSONEncode(decoded.Classes)
					end

					return nil
				end

				do
					local o, r = pcall(
						game.HttpGet,
						game,
						"https://raw.githubusercontent.com/setup-rbxcdn/setup-rbxcdn.github.io/refs/heads/main/version-history/Windows/Studio64.json",
						true
					)
					if o then
						local version_history = string.split(r, "\n")
						version_history[#version_history] = nil -- the "}"
						-- 1. version-history pass (bottom-up)
						for i = #version_history, 2, -1 do -- 2 to avoid "{"
							local res = process_line(version_history[i])
							if res == false then
								break
							elseif res then
								exact_match = res
							end
						end
					end
				end
				do -- ? this might happen when user is on a new version but Roblox-Client-Tracker hasn't updated version-history.json yet
					local function fallback_channel(channel)
						local ok, res = pcall(function()
							return service.HttpService:JSONDecode(
								game:HttpGet(
									"https://clientsettingscdn.roblox.com/v2/client-version/WindowsStudio64"
										.. (channel and "/channel/" .. channel or ""),
									true
								)
							)
						end)
						if not ok then
							return
						end
						if res.version and res.clientVersionUpload then -- just in case
							local line = '"' .. res.version .. '": "' .. res.clientVersionUpload
							return process_line(line, true)
						end
					end
					if not exact_match then
						exact_match = fallback_channel("zbeta") or fallback_channel() -- LIVE
					end
				end
				if exact_match then
					dump = fetchFullApiDump(exact_match)
				end
				if not dump then
					for _, version_hash in matching_versions do -- TODO ideally match nearest by Commit segment of version(), new>old
						dump = fetchFullApiDump(version_hash)
						if dump then
							break
						end
					end
				end
				return dump
			end,
			[3] = function()
				-- ! Some executors (like Xeno) error on ReflectionService.GetClasses due to their ProxyService
				-- TODO At the time of writing this is missing a way to confirm NotCreatable & NotScriptable
				-- also is missing some classes like UserGameSettings, not that important though as none of them appear under DataModel
				local classes, classes_size = {}, 1

				for _, api_class in service.ReflectionService:GetClasses(filter) do
					local members, members_size = {}, 1
					local className = api_class.Name

					local class = {
						Name = className,
						Members = members,
						Superclass = api_class.Superclass or "<<<ROOT>>>",
					}
					local permits = api_class.Permits

					local tags = {}
					if api_class.Service then
						table.insert(tags, "Service")
					elseif permits and permits["GetService"] then
						table.insert(tags, "Service")
					elseif not permits or not permits["New"] then -- Some services can be Instance.new so it's better to include them
						table.insert(tags, "NotCreatable")
					end

					if #tags ~= 0 then
						class.Tags = tags
					end

					local o, r = pcall(
						service.ReflectionService.GetPropertiesOfClass,
						service.ReflectionService,
						className,
						filter
					) -- ? Might produce errors (ex. RolloutValidation) therefore pcall
					if o then
						for _, property in r do
							local propertyName = property.Name

							local valueType = property.Type
							local valueType_Name = valueType.EngineType

							local category = valueType.Category

							local member_tags = {}

							if not next(property.Permits) then
								table.insert(member_tags, "NotScriptable")
							end

							if valueType_Name == "Enum" then
								category, valueType_Name = "Enum", valueType.EnumType
							elseif valueType_Name == "RefType" then
								category, valueType_Name = "Class", valueType.InstanceType
							else
								local renames = {
									CoordinateFrame = "CFrame",
									Rect2D = "Rect",
									Vector3Int16 = "Vector3int16",
									Vector2Int16 = "Vector2int16",
									Region3Int16 = "Region3int16",
								}
								valueType_Name = renames[valueType_Name] or valueType_Name
							end

							-- property.Display.DeprecationMessage can be used to track Deprecated tag (not always though)

							local member = {
								Name = propertyName,
								MemberType = "Property",
								ValueType = { Name = valueType_Name, Category = category },
								Serialization = { CanLoad = property.Serialized, CanSave = property.Serialized },
								-- Default = Member.Default,
								-- Special = Special,
								-- Tags = MemberTags,
							}

							if #member_tags ~= 0 then
								member.Tags = member_tags
							end

							members[members_size] = member
							members_size += 1
						end
						-- else
						-- warn("Missing", className, r)
					end
					classes[classes_size] = class
					classes_size += 1
				end

				return service.HttpService:JSONEncode(classes)
			end,
			[4] = function()
				return service.HttpService:JSONEncode(
					service.HttpService:JSONDecode(
						game:HttpGet(
							"https://raw.githubusercontent.com/MaximumADHD/Roblox-Client-Tracker/roblox/Mini-API-Dump.json",
							true
						)
					).Classes
				)
			end,
		}

		for i, fetcher in APIDUMP_FETCHERS do
			local o, r = pcall(fetcher)
			if o and r then
				API_Dump = r
				if i == 2 then -- relies on [2] being the same
					if writefile then
						writefile(FULL_VERSION, API_Dump)
					end
				end
				break
			elseif r ~= false and 2 < i then
				warn("[DEBUG] Failed to get", FULL_VERSION, "version API Dump, trying fallbacks..")
				warn("[DEBUG] Method number:", i, "Reason:", r)
			end
		end

		local classList = {}
		local tmp_classDict = {}

		local ClassesWhitelist, ClassesBlacklist = ClassPropertyExceptions.Whitelist, ClassPropertyExceptions.Blacklist

		local API_Dump_Decoded = service.HttpService:JSONDecode(API_Dump)

		-- First pass (prep)
		for _, API_Class in API_Dump_Decoded do
			local ClassName = API_Class.Name
			local props = {}

			for _, Member in API_Class.Members do
				local MemberType = Member.MemberType
				if MemberType == "Property" or MemberType == "Function" then
					props[Member.Name] = {
						ValueType = MemberType == "Property" and Member.ValueType.Name,
						MemberType = MemberType,
						-- Serialization = Member.Serialization,
					}
				end
			end

			tmp_classDict[ClassName] = props
		end

		-- Second pass (actual)
		for _, API_Class in API_Dump_Decoded do
			local ClassProperties, ClassProperties_size = {}, 1
			local Class = {
				Properties = ClassProperties,
				Superclass = API_Class.Superclass,
				-- Tags = {},
				NotCreatable = nil,
			}

			local ClassName = API_Class.Name
			local ClassTags = API_Class.Tags

			if ClassTags then
				local Tags = ArrayToDict(ClassTags, nil, nil, "string")
				-- Class.Tags = Tags -- or {}
				Class.NotCreatable = Tags.NotCreatable
				Class.Service = Tags.Service
			end

			local NotScriptableFixClass = NotScriptableFixes[ClassName]

			-- ? Check 96ea8b2a755e55a78aedb55a7de7e83980e11077 commit - If a NotScriptableFix is needed that relies on another NotScriptable Property (which doesn't really make sense in the first place)

			local ClassWhitelist, ClassBlacklist = ClassesWhitelist[ClassName], ClassesBlacklist[ClassName]

			local ContentProperties
			for _, Member in API_Class.Members do
				if Member.MemberType == "Property" then
					local Serialization = Member.Serialization

					if Serialization.CanLoad then -- If Roblox doesn't save it why should we; If Roblox doesn't load it we don't need to save it
						--[[
							-- ! CanSave replaces "Tags.Deprecated" check because there are some old properties which are deprecated yet have CanSave.
							Example: Humanoid.Health is CanSave false due to Humanoid.Health_XML being CanSave true (obsolete properties basically) - in this case both of them will Load. (aka PropertyPatches)
							CanSave being on same level as CanLoad also fixes potential issues with overlapping properties like Color, Color3 & Color3uint8 of BasePart, out of which only Color3uint8 should save
							This also fixes everything in IgnoreClassProperties automatically without need to hardcode :)
							A very simple fix for many problems that saveinstance scripts encounter!
						--]]
						local PropertyName = Member.Name

						local ValueType = Member.ValueType
						local ValueType_Name = ValueType.Name

						if ValueType_Name == "Content" or ValueType_Name == "AssetContentMap" then -- TODO Can Skip this if our dump was fetched from ReflectionService (make it explicit), currently ReflectionService dump isn't written to file
							-- ? This filters out Content DataType properties that Roblox doesn't serialize (even if they have CanSave/CanLoad true), takes less space, time & prevents potential property conflicts (Content vs ContentId)
							if not ContentProperties then
								ContentProperties = {}

								local o, properties = pcall(
									service.ReflectionService.GetPropertiesOfClass,
									service.ReflectionService,
									ClassName,
									filter
								) -- ? Might produce errors (ex. RolloutValidation) therefore pcall
								if o then
									for _, property in properties do -- * might as well check all properties, not just Content type
										ContentProperties[property.Name] = property.Serialized
									end
								end
							end
							if ContentProperties[PropertyName] ~= nil then
								Serialization.CanSave = ContentProperties[PropertyName]
							end
						end

						if
							(Serialization.CanSave or ClassWhitelist and ClassWhitelist[PropertyName])
							and not (ClassBlacklist and ClassBlacklist[PropertyName])
						then
							local MemberTags = Member.Tags

							local Special, PreferredDescriptorName

							if MemberTags then
								for _, tag in MemberTags do
									if type(tag) == "table" then
										PreferredDescriptorName = tag.PreferredDescriptorName
										if PreferredDescriptorName and Special then
											break
										end
									elseif tag == "NotScriptable" then
										Special = true
										if PreferredDescriptorName then
											break
										end
									end
								end
							end

							local preferredDescriptorProp
							if PreferredDescriptorName then
								preferredDescriptorProp = tmp_classDict[ClassName][PreferredDescriptorName]

								if -- Prevents type mismatch
									preferredDescriptorProp == nil
									or (
										preferredDescriptorProp.MemberType == "Property"
										and ValueType_Name ~= preferredDescriptorProp.ValueType
									)
								then -- For ex. (if they were notscriptable) CollisionGroupId (int) -> CollisionGroup (string)
									PreferredDescriptorName = nil
								end
							end

							-- if not Special then
							local Property = {
								Name = PropertyName,
								Category = ValueType.Category,
								-- Default = Member.Default,
								-- Tags = MemberTags,
								ValueType = ValueType_Name,

								Special = Special,

								CanRead = nil,
							}

							if string.sub(ValueType_Name, 1, 8) == "Optional" then
								-- Extract the string after "Optional"
								Property.Optional = string.sub(ValueType_Name, 9)
							end

							local NotScriptableFix = NotScriptableFixClass and NotScriptableFixClass[PropertyName]
							local accessFunc = PreferredDescriptorName
								and (
									preferredDescriptorProp.MemberType == "Property"
										and function(instance)
											return instance[PreferredDescriptorName]
										end
									or function(instance) -- Assume MemberType is "Function"
										return instance[PreferredDescriptorName](instance)
									end
								)

							Property.Fallback = NotScriptableFix
									and (type(NotScriptableFix) == "function" and NotScriptableFix or accessFunc and function(
										instance
									)
										local o, r = pcall(accessFunc, instance)
										if o then
											return r
										end
										return instance[NotScriptableFix]
									end or function(instance)
										return instance[NotScriptableFix]
									end)
								or accessFunc

							ClassProperties[ClassProperties_size] = Property
							ClassProperties_size += 1

							-- end
						end
					end
				end
			end

			classList[ClassName] = Class
		end

		return classList
	end
end

local GLOBAL_ENV = getgenv and getgenv() or _G or shared

--[=[
    @class SynSaveInstance
    Represents the options for saving instances with custom settings using the synsaveinstance function.
]=]

--- @interface CustomOptions table
--- * Structure of the main CustomOptions table.
--- * Note: Options are case-insensitive, meaning you can type `NilInstances` option as `nilInStaNces` and it still will be valid.
--- @within SynSaveInstance
--- @field __DEBUG_MODE boolean -- This will print debug logs to console about unusual scenarios. Recommended to enable if you wish to help us improve our products and find bugs / issues with it! ___Default:___ false
--- @field ReadMe boolean --___Default:___ true
--- @field SafeMode boolean -- Explicit opt-in: kicks the local player before saving. ___Default:___ false
--- @field KillAllScripts boolean -- Explicit opt-in: attempts to stop other scripts. ___Default:___ false
--- @field BoostFPS boolean -- Massively boosts FPS by disabling 3D rendering. Other options also enable it, like: SafeMode. ___Default:___ false
--- @field ShutdownWhenDone boolean -- Shuts the game down after saveinstance is finished. ___Default:___ false
--- @field AntiIdle boolean -- Sends input while saving to prevent idle disconnection. ___Default:___ false
--- .Anonymous {boolean|table{UserId = string, Name = string}} -- * **RISKY:** Cleans the file of any info related to your account like: Name, UserId. This is useful for some games that might store that info in GUIs or other Instances. Might potentially mess up parts of strings that contain characters that match your Name or parts of numbers that match your UserId. Can also be a table with UserId & Name keys. ___Default:___ false
--- @field ShowStatus boolean -- ___Default:___ true
--- @field Callback function -- If set, the serialized data will be sent to the callback function instead of to file. ___Default:___ false
--- @field mode string -- Valid modes: full, optimized, scripts. Change this to invalid mode like "invalid" if you only want ExtraInstances. "optimized" mode is **NOT** supported with *@Object* option. ___Default:___ `"optimized"`
--- @field Decompile boolean -- Opt-in script decompilation using the built-in Synapse v2.7 decompiler. ___Default:___ false
--- @field scriptcache boolean -- Use decompiled script cache to avoid decompiling duplicate scripts. ___Default:___ true
--- @field DecompileTimeout number -- If the decompilation run time exceeds this value it gets cancelled. Set to -1 to disable timeout (unreliable). ___Default:___ 10
--- @field DecompileJobless boolean -- Includes already decompiled code in the output. No new scripts are decompiled. ___Default:___ false
--- @field SaveBytecode boolean -- Includes bytecode in the output. Useful if you wish to be able to decompile it yourself later. ___Default:___ false
--- .DecompileIgnore {Instance | Instance.ClassName | [Instance.ClassName] = {Instance.Name}} -- * Ignores match & it's descendants by default. To Ignore only the instance itself set the value to `= false`. Examples: "Chat", - Matches any instance with "Chat" ClassName, Players = {"MyPlayerName"} - Matches "Players" Class AND "MyPlayerName" Name ONLY, `workspace` - matches Instance by reference, `[workspace] = false` - matches Instance by reference and only ignores the instance itself and not it's descendants. ___Default:___ {TextChatService}
--- .IgnoreList {Instance | Instance.ClassName | [Instance.ClassName] = {Instance.Name}} -- Structure is similar to **@DecompileIgnore** except `= false` meaning if you ignore one instance it will automatically ignore it's descendants. ___Default:___ {CoreGui, CorePackages}
--- .ExtraInstances {Instance} -- If used with any invalid mode (like "invalidmode") it will only save these instances. ___Default:___ {}
--- @field IgnoreProperties table -- Ignores properties by Name. ___Default:___ {}
--- @field SaveCacheInterval number -- The less the value the more often it saves, but that would mean less performance due to constantly saving. ___Default:___ 0x1600 * 10
--- @field FilePath string -- Must only contain the name (can include path) of the file, no file extension. ___Default:___ false
--- @field AvoidFileOverwrite boolean -- Prevents writing to place file that already exists. ___Default:___ true
--- @field Object Instance -- * If provided, saves as .rbxmx (Model file) instead. If Object is game, it will be saved as a .rbxl file. **MUST BE AN INSTANCE REFERENCE, FOR EXAMPLE - *game.Workspace***. `"optimized"` mode is **NOT** supported with this option. If IsModel is set to false then Object specified here will be saved as a place file. ___Default:___ false
--- @field IsModel boolean -- If Object is specified then sets to true automatically, unless you set it to false. ___Default:___ false
--- @field NilInstances boolean -- Save instances that aren't Parented (Parented to nil). ___Default:___ false
--- .NilInstancesFixes {[Instance.ClassName] = function} -- * This can cause some Classes to be fixed even though they might not need the fix (better be safe than sorry though). For example, Bones inherit from Attachment if we dont define them in the NilInstancesFixes then this will catch them anyways. **TO AVOID THIS BEHAVIOR USE THIS EXAMPLE:** {ClassName_That_Doesnt_Need_Fix = false}. ___Default:___ {Animator = function, AdPortal = function, BaseWrap = function, Attachment = function}
--- @field IgnoreDefaultProperties boolean -- Ignores default properties during saving.  ___Default:___ true
--- @field IgnoreNotArchivable boolean -- Ignores the Archivable property and saves Non-Archivable instances. ___Default:___ true
--- @field IgnorePropertiesOfNotScriptsOnScriptsMode boolean -- Ignores property of every instance that is not a script in "scripts" mode. ___Default:___ false
--- @field IgnoreSpecialProperties boolean -- Prevents calls to `gethiddenproperty` and uses fallback methods instead. This also helps with crashes. If your file is corrupted after saving, you can try turning this on. ___Default:___ false
--- @field IsolateStarterPlayer boolean -- Saves StarterPlayer as separate folder, children of the original instance will be ignored. ___Default:___ false
--- @field IsolatePlayers boolean -- Saves All Players as separate folder, children of the original instance will be ignored. ___Default:___ false
--- @field IsolateLocalPlayer boolean -- Saves LocalPlayer as separate folder, original instance will be ignored. ___Default:___ false
--- @field IsolateLocalPlayerCharacter boolean -- Saves LocalPlayer.Character as separate folder, original instance will be ignored. ___Default:___ false
--- @field SavePlayerCharacters boolean -- Ignore player characters while saving. ___Default:___ false
--- @field SaveNotCreatable boolean -- * Includes non-serializable instances as Folder objects (Name is misleading as this is mostly a fix for certain NilInstances and isn't always related to NotCreatable). Other options also enable it, like: IsolatePlayers, IsolateLocalPlayer, etc. ___Default:___ false
--- .NotCreatableFixes table<Instance.ClassName> -- * {"Player"} is the same as {Player = "Folder"}; Format like {SpawnLocation = "Part"} is only to be used when SpawnLocation inherits from "Part" AND "Part" is Creatable. ___Default:___ { "", "Player", "PlayerScripts", "PlayerGui", "TouchTransmitter" }
--- @field AlternativeWritefile boolean -- * Splits file content string into segments and writes them using appendfile. This might help with crashes when it starts writing to file. Though there is a risk of appendfile working incorrectly on some executors. ___Default:___ true
--- @field IgnoreDefaultPlayerScripts boolean -- * **RISKY: Ignores Default PlayerScripts like PlayerModule & RbxCharacterSounds. Prevents crashes on certain Executors. ___Default:___ true
--- @field IgnoreSharedStrings boolean -- * **RISKY: FIXES CRASHES (TEMPORARY, TESTED ON ROEXEC ONLY). FEEL FREE TO DISABLE THIS TO SEE IF IT WORKS FOR YOU**. ___Default:___ true
--- @field SharedStringOverwrite boolean -- * **RISKY:** if the process is not finished aka crashed then none of the affected values will be available. SharedStrings can also be used for ValueTypes that aren't `SharedString`, this behavior is not documented anywhere but makes sense (Could create issues though, due to _potential_ ValueType mix-up, only works on certain types which are all base64 encoded so far). Reason: Allows for potential smaller file size (can also be bigger in some cases). ___Default:___ false
--- @field TreatUnionsAsParts boolean -- * **RISKY:** Converts all UnionOperations to Parts. Useful if your Executor isn't able to save (read) Unions, because otherwise they will be invisible. ___Default:___ false (except Solara)

--- @interface OptionsAliases
--- @within SynSaveInstance
--- Alias â†’ Canonical option mapping for the [SynSaveInstance.CustomOptions] table.
--- Format: { Alias = CanonicalOption }
--- These are resolved before user options are processed and cannot be modified at runtime.
--- @field timeout string -- DecompileTimeout
--- @field FileName string -- FilePath
--- @field IgnoreArchivable string -- IgnoreNotArchivable
--- @field IgnoreDefaultProps string -- IgnoreDefaultProperties
--- @field InstancesBlacklist string -- IgnoreList
--- @field SaveLocalPlayer string -- IsolateLocalPlayer
--- @field IsolatePlayerGui string -- IsolateLocalPlayer
--- @field SavePlayerGui string -- IsolateLocalPlayer
--- @field SavePlayers string -- IsolatePlayers
--- @field SaveNonCreatable string -- SaveNotCreatable
--- @field SaveCharacters string -- SavePlayerCharacters

--- @interface OptionsAliasesInverse
--- @within SynSaveInstance
--- Alias â†’ Canonical option mapping with boolean inversion.
--- Format: { Alias = CanonicalOption }
--- These aliases invert the provided boolean value before applying it.
--- Example: noscripts = true â†’ Decompile = false
--- @field noscripts string -- Decompile
--- @field RemovePlayers string -- IsolatePlayers
--- @field RemovePlayerCharacters string -- SavePlayerCharacters

--[=[
	@function saveinstance
	Saves instances with specified options. Example:
	```lua
	local Params = {
		RepoURL = "https://raw.githubusercontent.com/luau/UniversalSynSaveInstance/main/",
		SSI = "saveinstance",
	}

	local synsaveinstance = loadstring(game:HttpGet(Params.RepoURL .. Params.SSI .. ".luau", true), Params.SSI)()

	local CustomOptions = { SafeMode = true, DecompileTimeout = 15, SaveBytecode = true }

	synsaveinstance(CustomOptions)
	```
	@within SynSaveInstance
	@yields
	@param Parameter_1 variant<table, table<Instance>> -- Can either be [SynSaveInstance.CustomOptions table] or a filled with instances ({Instance}), (then it will be treated as ExtraInstances with an invalid mode and IsModel will be true).
	@param Parameter_2 table -- [OPTIONAL] If present, then Parameter_2 will be assumed to be [SynSaveInstance.CustomOptions table]. And then if the Parameter_1 is an Instance, then it will be assumed to be [SynSaveInstance.CustomOptions table].Object. If Parameter_1 is a table filled with instances ({Instance}), then it will be assumed to be [SynSaveInstance.CustomOptions table].ExtraInstances and IsModel will be true). This exists for sake compatibility with `saveinstance(game, {})`
]=]

-- @contract save-progress-reporter-start
local function make_save_progress_reporter(enabled, clock, append, path)
	if not enabled then return function() end end
	local started = clock()
	local last_report = started
	return function(stage, instances, properties, class_name, force, metrics)
		local now = clock()
		if not force and now - last_report < 2 then return end
		last_report = now
		pcall(append, path, string.format("%.3f\t%s\t%d\t%d\t%s\t%d\t%.3f\t%d\t%.3f\t%d\t%.3f"
			.. "\t%d\t%.3f\t%d\t%d\t%d\t%.3f\t%d\t%.3f\t%d\t%.3f\n",
			now - started, stage, instances, properties, class_name or "",
			metrics and metrics.yields or 0, metrics and metrics.wait_seconds or 0,
			metrics and metrics.reads or 0, metrics and metrics.read_seconds or 0,
			metrics and metrics.fallbacks or 0, metrics and metrics.fallback_seconds or 0,
			metrics and metrics.reader_compiles or 0,
			metrics and metrics.reader_compile_seconds or 0,
			metrics and metrics.reader_cache_hits or 0,
			metrics and metrics.reader_cache_fallbacks or 0,
			metrics and metrics.hidden_calls or 0, metrics and metrics.hidden_seconds or 0,
			metrics and metrics.direct_calls or 0, metrics and metrics.direct_seconds or 0,
			metrics and metrics.probe_calls or 0, metrics and metrics.probe_seconds or 0))
	end
end
-- @contract save-progress-reporter-end

-- @contract save-request-runner-start
-- A checker may cancel the thread waiting for saveinstance. Keep the actual
-- save and its cleanup in an owned task so cancellation cannot strand USSI.
local function run_save_owned(task_spawn, task_wait, run, cleanup)
	local caller = coroutine.running()
	local completed, outcome = false, nil
	local function check_caller()
		if coroutine.status(caller) == "dead" then
			error("saveinstance: caller was cancelled", 0)
		end
	end
	local spawned, spawn_error = pcall(task_spawn, function()
		outcome = table.pack(xpcall(function()
			return run(check_caller)
		end, function(failure)
			return debug.traceback(tostring(failure), 2)
		end))
		local cleaned, cleanup_error = pcall(cleanup)
		if not cleaned then
			outcome = table.pack(false, tostring(cleanup_error))
		end
		completed = true
	end)
	if not spawned then
		cleanup()
		error(spawn_error, 0)
	end
	while not completed do task_wait() end
	if not outcome[1] then error(outcome[2], 0) end
	return table.unpack(outcome, 2, outcome.n)
end
-- @contract save-request-runner-end

local save_in_progress = false
local function synsaveinstance(CustomOptions, CustomOptions2)
	local previous_busy = rawget(GLOBAL_ENV, "USSI")
	if save_in_progress or previous_busy then error("saveinstance: another save is already running", 2) end
	local lock_token = {}
	rawset(GLOBAL_ENV, "USSI", lock_token)
	save_in_progress = true
	local locked_path, previous_path_lock
	local original_hidden_property = gethiddenproperty
	local StatusText, StatusGui, Loading, previous_status_gui
	local render_service, previous_rendering
	local Connections, request_threads = {}, {}
	local request_closed = false
	local function spawn_request(callback, ...)
		assert(not request_closed, "saveinstance request has ended")
		local thread = task.spawn(callback, ...)
		request_threads[#request_threads + 1] = thread
		return thread
	end
	local function delay_request(seconds, callback, ...)
		assert(not request_closed, "saveinstance request has ended")
		local thread = task.delay(seconds, callback, ...)
		request_threads[#request_threads + 1] = thread
		return thread
	end
	local function Cleanup()
		if request_closed then return end
		request_closed = true
		for _, connection in Connections do
			pcall(function() connection:Disconnect() end)
		end
		for _, thread in request_threads do
			pcall(task.cancel, thread)
		end
		if Loading then pcall(task.cancel, Loading) end
		if render_service then
			pcall(function() render_service:Set3dRenderingEnabled(previous_rendering) end)
		end
		gethiddenproperty = original_hidden_property
		if StatusText then pcall(function() StatusText:Destroy() end) end
		if StatusGui then
			if rawget(GLOBAL_ENV, "_statustext") == StatusGui then
				rawset(GLOBAL_ENV, "_statustext", previous_status_gui)
			end
			pcall(function() StatusGui:Destroy() end)
		end
		if locked_path and rawget(GLOBAL_ENV, locked_path) == lock_token then
			rawset(GLOBAL_ENV, locked_path, previous_path_lock)
		end
		if rawget(GLOBAL_ENV, "USSI") == lock_token then
			rawset(GLOBAL_ENV, "USSI", previous_busy)
		end
		-- These identifiers and strong Instance references belong to one output.
		table.clear(referents)
		ref_size = 0
		table.clear(SharedStrings)
		SharedString_identifier = 1e15
		save_in_progress = false
	end
	local function run_save(check_caller)
	check_caller()
	local inherited_properties = {}
	local trace_path = rawget(GLOBAL_ENV, "__synx_saveinstance_trace_path")
	local trace_enabled = type(trace_path) == "string" and trace_path ~= ""
		and type(writefile) == "function" and type(appendfile) == "function"
	local trace_instances, trace_properties, trace_class = 0, 0, ""
	local trace_metrics = trace_enabled and {
		yields = 0, wait_seconds = 0, reads = 0, read_seconds = 0,
		fallbacks = 0, fallback_seconds = 0,
		reader_compiles = 0, reader_compile_seconds = 0,
		reader_cache_hits = 0, reader_cache_fallbacks = 0,
		hidden_calls = 0, hidden_seconds = 0,
		direct_calls = 0, direct_seconds = 0,
		probe_calls = 0, probe_seconds = 0,
	} or nil
	local hidden_timings = trace_enabled and {} or nil
	local function flush_hidden_timings()
		if not hidden_timings then return end
		local rows = {}
		for name, timing in hidden_timings do
			rows[#rows + 1] = { name = name, calls = timing.calls, seconds = timing.seconds }
		end
		table.sort(rows, function(a, b) return a.seconds > b.seconds end)
		local lines = { "property\tcalls\tseconds" }
		for _, row in rows do
			lines[#lines + 1] = string.format("%s\t%d\t%.3f", row.name, row.calls, row.seconds)
		end
		pcall(writefile, trace_path .. ".hidden", table.concat(lines, "\n") .. "\n")
	end
	local function record_hidden_timing(name, seconds)
		if not hidden_timings then return end
		local timing = hidden_timings[name]
		if not timing then
			timing = { calls = 0, seconds = 0 }
			hidden_timings[name] = timing
		end
		timing.calls += 1
		timing.seconds += seconds
		if trace_metrics.hidden_calls % 128 == 0 then flush_hidden_timings() end
	end
	local trace_save = make_save_progress_reporter(trace_enabled, os.clock, appendfile, trace_path)
	if trace_enabled then
		pcall(writefile, trace_path, "elapsed\tstage\tinstances\tproperties\tclass\tyields\twait_seconds\treads\tread_seconds\tfallbacks\tfallback_seconds"
			.. "\treader_compiles\treader_compile_seconds\treader_cache_hits\treader_cache_fallbacks"
			.. "\thidden_calls\thidden_seconds\tdirect_calls\tdirect_seconds\tprobe_calls\tprobe_seconds\n")
		trace_save("setup", 0, 0, "", true, trace_metrics)
	end
	-- do -- ? Causes issues on SirHurt (Kick lacking Capability "Consequences"), let threads operate on their default/preferred identity set by the developers
	-- 	local setthreadidentity = global_container.setthreadidentity
	-- 	if setthreadidentity then
	-- 		pcall(setthreadidentity, 8) -- ? Arceus X Fix
	-- 	end
	-- end

	local totalsize, chunks = 0, table.create(1)
	local savebuffer, savebuffer_size = {}, 1
	local header =
		'<roblox version="4"><!-- Saved by UniversalSynSaveInstance (Join to Copy Games) https://discord.gg/wx4ThpAsmw -->'

	local OPTIONS = {
		mode = "optimized",
		Decompile = false, -- Opt in when using the built-in Synapse v2.7 decompiler.
		scriptcache = true,
		-- decomptype = "",
		DecompileTimeout = 10,
		-- * New:
		__DEBUG_MODE = false,

		-- Binary = false, -- true in syn newer versions (false in our case because no binary support yet), Description: Saves everything in Binary Mode (rbxl/rbxm).
		Callback = false,
		--Clipboard/CopyToClipboard = false, -- Description: If set to true, the serialized data will be set to the clipboard, which can be later pasted into studio easily. Useful for saving models. (Binary Only)
		-- MaxThreads = 3 -- Description: The number of decompilation threads that can run at once. More threads means it can decompile for scripts at a time.
		-- DisableCompression = false, --Description: Disables compression in the binary output

		DecompileJobless = false,
		DecompileIgnore = { -- * Clean these up (merged Old Syn and New Syn)
			-- "Chat",
			"TextChatService",
			ModuleScript = nil,
		},
		IgnoreDefaultPlayerScripts = true,
		SaveBytecode = false,

		IgnoreProperties = {},

		IgnoreList = { "CoreGui", "CorePackages" },

		ExtraInstances = {},
		NilInstances = false,
		NilInstancesFixes = {},

		SaveCacheInterval = 0x1600 * 10,
		ShowStatus = true,
		KillAllScripts = false,
		SafeMode = false,
		BoostFPS = false,
		ShutdownWhenDone = false,
		AntiIdle = false,
		Anonymous = false,
		ReadMe = true,
		FilePath = false,
		AvoidFileOverwrite = true,
		Object = false,
		IsModel = false,

		IgnoreDefaultProperties = true,
		IgnoreNotArchivable = true,
		IgnorePropertiesOfNotScriptsOnScriptsMode = false,
		IgnoreSpecialProperties = ArrayToDict({ "Fluxus", "Delta", "Solara" })[EXECUTOR_NAME] or false, -- ! Please submit more Executors that crash on gethiddenproperty (with this disabled basically)

		IsolateLocalPlayer = false, --  #service.StarterGui:GetChildren() == 0
		IsolateLocalPlayerCharacter = false,
		IsolatePlayers = false,
		IsolateStarterPlayer = false,
		SavePlayerCharacters = false,

		SaveNotCreatable = false,
		NotCreatableFixes = {
			-- "InputObject",
			-- "LodDataEntity",
			-- "Path",
			"", -- * FilteredSelection
			"AdvancedDragger",
			"AnimationTrack",
			"Dragger",
			"Player",
			"PlayerGui",
			"PlayerMouse",
			"PlayerMouse",
			"PlayerScripts",
			"ScreenshotHud",
			"StudioData",
			"TextChatMessage",
			"TextSource",
			"TouchTransmitter",
			"Translator",
			CloudLocalizationTable = "LocalizationTable",
			Platform = "Part",
			Status = "Model", -- gets created by studio automatically usually so there will be duplicates due to this
			-- CoreScript = "Script", -- useless
			-- ChatWindowMessageProperties = "TextChatMessageProperties", -- ? Not needed as this can be derived with ChatWindowConfiguration.DeriveNewMessageProperties
		},

		-- ! Risky

		IgnoreSharedStrings = EXECUTOR_NAME ~= "Wave",
		SharedStringOverwrite = false,
		TreatUnionsAsParts = EXECUTOR_NAME == "Solara", -- TODO Temporary true (once removed, remove Note from docs too)
		AlternativeWritefile = not ArrayToDict({ "WRD", "Xeno", "Zorara" })[EXECUTOR_NAME],

		OptionsAliases = { -- You can't really modify these as a user (because they're read before user's Options are loaded)
			timeout = "DecompileTimeout",
			FileName = "FilePath",
			IgnoreArchivable = "IgnoreNotArchivable",
			IgnoreDefaultProps = "IgnoreDefaultProperties",
			InstancesBlacklist = "IgnoreList",
			SaveLocalPlayer = "IsolateLocalPlayer",
			IsolatePlayerGui = "IsolateLocalPlayer",
			SavePlayerGui = "IsolateLocalPlayer",
			SaveNonCreatable = "SaveNotCreatable",
			SavePlayers = "IsolatePlayers",
			SaveCharacters = "SavePlayerCharacters",
		},
		OptionsAliasesInverse = {
			noscripts = "Decompile",
			RemovePlayers = "IsolatePlayers",
			RemovePlayerCharacters = "SavePlayerCharacters",
		},
	}
	local OPTIONS_lowercase, OptionsAliasesInverse_lowercase, CustomOptions_valid = {}, {}, {}

	do
		local function buildMap(dest, source, warnLabel)
			for k, v in source do
				local key = string.lower(k)

				if dest[key] then
					warn("DUPLICATE " .. warnLabel, k)
				else
					dest[key] = v
				end
			end
		end

		-- base options
		for o in OPTIONS do
			local option = string.lower(o)
			if OPTIONS_lowercase[option] then
				warn("DUPLICATE OPTION", o)
			else
				OPTIONS_lowercase[option] = o
			end
		end

		-- aliases
		buildMap(OPTIONS_lowercase, OPTIONS.OptionsAliases, "ALIAS")

		-- inverse aliases
		buildMap(OptionsAliasesInverse_lowercase, OPTIONS.OptionsAliasesInverse, "INVERSE ALIAS")
	end

	do -- * Load Settings
		local function construct_NilinstanceFix(Name, ClassName, Separate)
			return function(instance, instancePropertyOverrides)
				local Exists

				if not Separate then
					Exists = OPTIONS.NilInstancesFixes[Name]
				end

				local Fix

				local DoesntExist = not Exists
				if DoesntExist then
					Fix = Instance.new(ClassName)
					if not Separate then
						OPTIONS.NilInstancesFixes[Name] = Fix
					end
					-- Fix.Name = Name

					instancePropertyOverrides[Fix] =
						{ __SaveSpecific = true, __Children = { instance }, Properties = { Name = Name } }
				else
					Fix = Exists
					table.insert(instancePropertyOverrides[Fix].__Children, instance)
				end

				-- InstancesOverrides[instance].Parent = AnimationController
				if DoesntExist then
					return Fix
				end
			end
		end

		-- TODO: Merge BaseWrap & Attachment & AdPortal fix (put all under MeshPart container)
		-- TODO?:
		-- DebuggerWatch DebuggerWatch must be a child of ScriptDebugger
		-- PluginAction Parent of PluginAction must be Plugin or PluginMenu that created it!
		OPTIONS.NilInstancesFixes.Animator = construct_NilinstanceFix(
			"Animator has to be placed under Humanoid or AnimationController",
			"AnimationController"
		)
		OPTIONS.NilInstancesFixes.AdPortal = construct_NilinstanceFix("AdPortal must be parented to a Part", "Part")
		OPTIONS.NilInstancesFixes.Attachment =
			construct_NilinstanceFix("Attachments must be parented to a BasePart or another Attachment", "Part") -- * Bones inherit from Attachments
		OPTIONS.NilInstancesFixes.BaseWrap =
			construct_NilinstanceFix("BaseWrap must be parented to a MeshPart", "MeshPart")
		OPTIONS.NilInstancesFixes.PackageLink =
			construct_NilinstanceFix("Package already has a PackageLink", "Folder", true)

		if CustomOptions2 and type(CustomOptions2) == "table" then
			local tmp = CustomOptions
			local Type = typeof(tmp)
			CustomOptions = CustomOptions2
			if Type == "Instance" then
				CustomOptions.Object = tmp
			elseif Type == "table" and typeof(tmp[1]) == "Instance" then
				CustomOptions.ExtraInstances = tmp
				OPTIONS.IsModel = true
			end
		end

		local Type = typeof(CustomOptions)

		if Type == "table" then
			if typeof(CustomOptions[1]) == "Instance" then
				OPTIONS.mode = "invalidmode"
				OPTIONS.ExtraInstances = CustomOptions
				OPTIONS.IsModel = true
				CustomOptions = {}
			else
				for key, value in CustomOptions do
					local k = string.lower(key)

					local option = OPTIONS_lowercase[k]
					local invert = false

					if not option then
						option = OptionsAliasesInverse_lowercase[k]
						invert = option ~= nil
					end

					if option then
						local finalValue
						if invert then
							finalValue = not value
						else
							finalValue = value
						end

						OPTIONS[option] = finalValue
						CustomOptions_valid[option] = true
					end
				end
			end
		elseif Type == "Instance" then
			OPTIONS.mode = "invalidmode"
			OPTIONS.Object = CustomOptions
			CustomOptions = {}
		else
			CustomOptions = {}
		end
	end

	if not writefile and not OPTIONS.Callback then
		-- appendfile could be used a fallback but what kind of exec has appendfile without writefile
		local function coreCall(method, ...)
			local StarterGui = service.StarterGui
			method = StarterGui[method]
			if not method then
				return
			end

			for _ = 1, 10 do -- maxtries
				local success, result = pcall(method, StarterGui, ...)
				if success then
					return result
				end
				task.wait(1)
			end
		end

		local text = 'Function "writefile" is NOT available\nUse the Option "Callback" instead for now (check docs)'

		coreCall("SetCore", "SendNotification", {
			Title = "SAVEINSTANCE ERROR",
			Text = text,
			Duration = 15,
			Icon = "rbxassetid://9072920609",
		})
		coreCall("SetCore", "SendNotification", {
			Title = "SAVEINSTANCE ERROR",
			Text = "Please ask your executor's developers to add writefile",
			Duration = 15,
			Icon = "rbxassetid://9072920609",
		})

		warn(text)

		error(text, 0)
	end

	if OPTIONS.IgnoreDefaultPlayerScripts then
		-- TODO This is a bad workaround, find a better automatic way
		-- TODO Look into https://robloxapi.github.io/ref/class/LuaSourceContainer.html#member-isPlayerScript
		local DecompileIgnore = OPTIONS.DecompileIgnore

		local default_scripts = ArrayToDict({
			ModuleScript = { "PlayerModule" },
			LocalScript = {
				"BubbleChat",
				"ChatScript",
				"PlayerScriptsLoader",
				"RbxCharacterSounds",
			},
		}, true)

		local function ignorePath(path)
			if path then
				for _, child in path:GetChildren() do
					local class_match = default_scripts[child.ClassName]
					if class_match then
						local name_match = class_match[child.Name]
						if name_match then
							table.insert(DecompileIgnore, child)
						end
					end
				end
			end
		end

		ignorePath(service.StarterPlayer:FindFirstChildOfClass("StarterPlayerScripts"))

		local LocalPlayer = service.Players.LocalPlayer
		if LocalPlayer then
			ignorePath(LocalPlayer:FindFirstChildOfClass("PlayerScripts"))
		end
	end

	local InstancesOverrides = {}

	local DecompileIgnore, IgnoreList, IgnoreProperties, NotCreatableFixes =
		ArrayToDict(OPTIONS.DecompileIgnore, true),
		ArrayToDict(OPTIONS.IgnoreList, true),
		ArrayToDict(OPTIONS.IgnoreProperties),
		ArrayToDict(OPTIONS.NotCreatableFixes, true, "Folder")

	local __DEBUG_MODE = OPTIONS.__DEBUG_MODE

	if __DEBUG_MODE and type(__DEBUG_MODE) ~= "function" then
		__DEBUG_MODE = warn
	end

	local LP_UserId, LP_Name, ANON_UserId, ANON_Name, AnonymizableTypes

	do
		local anonymous = OPTIONS.Anonymous
		local lp = service.Players.LocalPlayer

		if anonymous and lp then
			AnonymizableTypes = ArrayToDict({ "double", "float", "int", "int64", "string" })
			LP_UserId, LP_Name = lp.UserId, lp.Name

			local istable = type(anonymous) == "table"
			ANON_UserId = istable and anonymous.UserId or 1
			ANON_Name = istable and anonymous.Name or "Roblox"
		end
	end

	local FilePath = OPTIONS.FilePath
	local SaveCacheInterval = OPTIONS.SaveCacheInterval
	local ToSaveInstance = OPTIONS.Object
	local IsModel = OPTIONS.IsModel

	if ToSaveInstance and CustomOptions.IsModel == nil then
		IsModel = true
	end

	local IgnoreDefaultProperties = OPTIONS.IgnoreDefaultProperties
	local IgnoreNotArchivable = not OPTIONS.IgnoreNotArchivable
	local IgnorePropertiesOfNotScriptsOnScriptsMode = OPTIONS.IgnorePropertiesOfNotScriptsOnScriptsMode

	if OPTIONS.IgnoreSpecialProperties and gethiddenproperty then
		gethiddenproperty = nil
	end

	local SaveNotCreatable = OPTIONS.SaveNotCreatable
	local TreatUnionsAsParts = OPTIONS.TreatUnionsAsParts

	local DecompileJobless = OPTIONS.DecompileJobless
	if DecompileJobless then
		OPTIONS.scriptcache = true
	end
	local ScriptCache = OPTIONS.scriptcache and getscriptbytecode

	local DecompileTimeout = OPTIONS.DecompileTimeout

	local IgnoreSharedStrings = OPTIONS.IgnoreSharedStrings
	local SharedStringOverwrite = OPTIONS.SharedStringOverwrite

	local ldeccache = GLOBAL_ENV.scriptcache

	local DecompileIgnoring, ToSaveList, ldecompile, placename, elapse_t, SaveNotCreatableWillBeEnabled, RecoveredScripts

	if OPTIONS.ReadMe then
		RecoveredScripts = {}
	end

	if ScriptCache and not ldeccache then
		ldeccache = {}
		GLOBAL_ENV.scriptcache = ldeccache
	end

	if ToSaveInstance == game then
		OPTIONS.mode = "full"
		ToSaveInstance = nil
		IsModel = nil
	end

	local function isLuaSourceContainer(instance)
		return instance:IsA("LuaSourceContainer")
	end

	do
		local mode = string.lower(OPTIONS.mode)
		local tmp = table.clone(OPTIONS.ExtraInstances)

		local PlaceName = game.PlaceId

		pcall(function()
			PlaceName ..= " " .. service.MarketplaceService:GetProductInfoAsync(PlaceName).Name
		end)

		local function sanitizeFileName(str)
			return string.sub(string.gsub(string.gsub(string.gsub(str, "[^%w _]", ""), " +", " "), " +$", ""), 1, 240)
		end

		if ToSaveInstance then
			if mode == "optimized" then -- ! NOT supported with Model file mode
				mode = "full"
			end

			for _, key in
				{
					"IsolateLocalPlayer",
					"IsolateLocalPlayerCharacter",
					"IsolatePlayers",
					"IsolateStarterPlayer",
					"NilInstances",
				}
			do
				if CustomOptions_valid[key] == nil then
					OPTIONS[key] = false
				end
			end
		end

		local filetype = IsModel and ".rbxmx" or ".rbxlx"

		if FilePath then
			placename = FilePath
		elseif IsModel then
			placename =
				sanitizeFileName("model " .. PlaceName .. " " .. (ToSaveInstance or tmp[1] or game):GetFullName())
		else
			placename = sanitizeFileName("place " .. PlaceName)
		end

		if OPTIONS.AvoidFileOverwrite and isfile then
			local counter = 0
			local temp = placename

			while isfile(temp .. filetype) do
				counter += 1
				temp = placename .. "(" .. counter .. ")"
			end

			placename = temp .. filetype
		else
			placename = placename .. filetype
		end

		previous_path_lock = rawget(GLOBAL_ENV, placename)
		if previous_path_lock then
			error("saveinstance: output path is already in use: " .. placename, 0)
		end

		locked_path = placename
		rawset(GLOBAL_ENV, placename, lock_token)

		if mode ~= "scripts" then
			IgnorePropertiesOfNotScriptsOnScriptsMode = nil
		end

		local TempRoot = ToSaveInstance or game

		if mode == "full" then
			if not ToSaveInstance then
				local Children = TempRoot:GetChildren()
				if 0 < #Children then
					local tmp_dict = ArrayToDict(tmp)
					for _, child in Children do
						if not tmp_dict[child] then
							table.insert(tmp, child)
						end
					end
				end
			end
		elseif mode == "optimized" then -- ! Incompatible with .rbxmx (Model file) mode
			-- if IsolatePlayers then
			-- 	table.insert(_list_0, "Players")
			-- end
			local tmp_dict = ArrayToDict(tmp)

			for _, serviceName in
				{
					"Workspace",
					"Players",
					"Lighting",
					"MaterialService",
					"ReplicatedFirst",
					"ReplicatedStorage",

					"ServerScriptService", -- LoadStringEnabled property (doesn't replicate); Just in case
					"ServerStorage", -- Just in case

					"StarterGui",
					"StarterPack",
					"StarterPlayer",
					"Teams",
					"SoundService",
					"Chat",
					"TextChatService",

					"LocalizationService", -- For LocalizationTables
					-- "InsertService",
					"JointsService",

					-- "TestService",
					-- "VoiceChatService",
				}
			do
				local _service = game:FindService(serviceName)
				if _service and not tmp_dict[_service] then
					table.insert(tmp, _service)
				end
			end
		elseif mode == "scripts" then
			-- TODO: Only save paths that lead to scripts (nothing else)
			-- Currently saves paths along with children of each tree
			local unique = {}
			for _, instance in TempRoot:GetDescendants() do
				if isLuaSourceContainer(instance) then
					local Parent = instance.Parent
					while Parent and Parent ~= TempRoot do
						instance = instance.Parent
						Parent = instance.Parent
					end
					if Parent then
						unique[instance] = true
					end
				end
			end
			for instance in unique do
				table.insert(tmp, instance)
			end
		end

		ToSaveList = tmp

		if ToSaveInstance then
			table.insert(ToSaveList, 1, ToSaveInstance)
		end
	end

	local IsolateLocalPlayer = OPTIONS.IsolateLocalPlayer
	local IsolateLocalPlayerCharacter = OPTIONS.IsolateLocalPlayerCharacter
	local IsolatePlayers = OPTIONS.IsolatePlayers
	local IsolateStarterPlayer = OPTIONS.IsolateStarterPlayer
	local NilInstances = OPTIONS.NilInstances

	if NilInstances and enablenilinstances then -- ? Solara fix
		enablenilinstances()
	end
	local function get_size_format()
		local Size

		for i, unit in
			{
				"B",
				"KB",
				"MB",
				"GB",
				"TB",
			}
		do
			if totalsize < 0x400 ^ i then
				Size = math.floor(totalsize / (0x400 ^ (i - 1)) * 10) / 10 .. " " .. unit
				break
			end
		end

		return Size
	end

	local function wait_for_render()
		-- Status updates need one scheduler turn, even when rendering is paused.
		check_caller()
		task.wait()
		check_caller()
	end

	local function run_with_loading(text, keepStatus, waitForRender, taskFunction, ...)
		local previousStatus

		if StatusText then
			if keepStatus then
				previousStatus = StatusText.Text
			end
			Loading = spawn_request(function()
				local spinner_count = 0
				local chars = { "|", "/", "â€”", "\\" }
				local chars_size = #chars

				local function getLoadingText()
					spinner_count += 1

					if chars_size < spinner_count then
						spinner_count = 1
					end

					return chars[spinner_count]
				end

				text ..= " "

				while true do
					StatusText.Text = text .. getLoadingText()
					task.wait(0.25)
				end
			end)
			if waitForRender then
				wait_for_render()
			end
		end

		local result = { taskFunction(...) }

		if Loading then
			task.cancel(Loading)
			Loading = nil
			if previousStatus then
				StatusText.Text = previousStatus
			end
		end

		return unpack(result)
	end

	local function construct_TimeoutHandler(timeout, f, timeout_return)
		return timeout < 0 and function(script)
			return pcall(f, script)
		end or function(script) -- TODO Ideally use ... (vararg) instead of `script` in case this is reused for something other than `decompile` & `getscriptbytecode`
			local thread = coroutine.running()
			local timeoutThread, isCancelled

			timeoutThread = delay_request(timeout, function()
				isCancelled = true -- TODO task.cancel
				coroutine.resume(thread, nil, timeout_return)
			end)

			spawn_request(function()
				local ok, result = pcall(f, script)

				if isCancelled then
					return
				end

				task.cancel(timeoutThread)

				while coroutine.status(thread) ~= "suspended" do
					task.wait()
				end

				coroutine.resume(thread, ok, result)
			end)

			return coroutine.yield()
		end
	end

	local getbytecode
	if getscriptbytecode then
		getbytecode = construct_TimeoutHandler(3, getscriptbytecode) -- ? Solara fix
	end

	local SaveBytecode
	if OPTIONS.SaveBytecode and getscriptbytecode then
		SaveBytecode = function(script)
			local s, bytecode = getbytecode(script)

			if s and bytecode and bytecode ~= "" then
				return "-- Bytecode (Base64):\n-- " .. base64encode(bytecode) .. "\n\n"
			end
		end
	end

	do
		if not OPTIONS.Decompile then
			ldecompile = function()
				return "-- Decompiling is disabled"
			end
		elseif decompile then
			local decomp = construct_TimeoutHandler(DecompileTimeout, decompile, "Decompiler timed out")

			ldecompile = function(script)
				-- local name = scr.ClassName .. scr.Name
				local bytecode
				if ScriptCache then
					local s
					s, bytecode = getbytecode(script)
					local cached

					if s then
						if not bytecode or bytecode == "" then
							return "-- The Script is Empty"
						end
						cached = ldeccache[bytecode]
					else
						bytecode = nil
					end

					if cached then
						if __DEBUG_MODE then
							__DEBUG_MODE("Found in Cache", script:GetFullName())
						end
						return cached
					end
				else
					if DecompileJobless then
						return "-- Not found in already decompiled ScriptCache"
					end

					-- task.wait() -- TODO Maybe remove?
				end

				local ok, result = run_with_loading("Decompiling " .. script.Name, true, nil, decomp, script)
				if not result then
					ok, result = false, "Empty Output"
				end

				local output
				if ok then
					result = string.gsub(result, "\0", "\\0") -- ? Some decompilers sadly output \0 which prevents files from opening
					output = result
				else
					output = "--[[ Failed to decompile. Reason:\n" .. (result or "") .. "\n]]"
				end

				if ScriptCache and bytecode then -- TODO there might(?) be an edgecase where it manages to decompile (built-in) even though getscriptbytecode failed, and the output won't get cached
					ldeccache[bytecode] = output -- ? Should we cache even if it timed out?
					if __DEBUG_MODE then
						__DEBUG_MODE("Cached", script:GetFullName())
					end
				end

				return output
			end
		else
			ldecompile = function()
				return "-- Your Executor does NOT have a Decompiler"
			end
		end
	end

	local function GetLocalPlayer()
		return service.Players.LocalPlayer
			or service.Players:GetPropertyChangedSignal("LocalPlayer"):Wait()
			or service.Players.LocalPlayer
	end

	local function filterLinkedSource(str)
		local o, r = pcall(service.HttpService.JSONDecode, service.HttpService, str)
		if o and r.errors then
			return
		end
		return true
	end

	local function replaceClassName(instance, InstanceName, ClassName)
		local InstanceOverride
		if InstanceName ~= ClassName then -- TODO Compare against default instance instead (TouchTransmitter is called TouchInterest by default)
			InstanceOverride = InstancesOverrides[instance]
			if not InstanceOverride then
				InstanceOverride = { Properties = { Name = "[" .. ClassName .. "] " .. InstanceName } }
				InstancesOverrides[instance] = InstanceOverride
			end
		end
		return InstanceOverride
	end

	local function gsubCaseInsensitive(input, search, replacement) -- * Credits to friends
		local inputLower = string.lower(input)
		search = string.lower(search)

		if not string_find(input, search) then
			return input
		end

		local lastFinish = 0
		local subStrings = {}
		local search_len = #search
		local input_len = #input
		while search_len <= input_len - lastFinish do
			local init = lastFinish + 1

			local start, finish = string_find(inputLower, search, init)

			if start == nil then
				break
			end

			table.insert(subStrings, string.sub(input, init, start - 1))

			lastFinish = finish
		end

		if lastFinish == 0 then
			return input
		end

		table.insert(subStrings, string.sub(input, lastFinish + 1))

		return table.concat(subStrings, replacement)
	end

	local function filterPropVal(result, propertyName, category) -- ? raw == nil thanks to SerializedDefaultAttributes; "can't get value" - due to WriteOnly tag;  "Invalid value for enum " - "StreamingPauseMode" (old games probably) Roexec
		return result == nil
			or result == "can't get value"
			or type(result) == "string"
				and (category == "Enum" or string_find(result, "Unable to get property " .. propertyName))
	end

	-- @contract save-property-readers-start
	local property_readers = {}
	local failed_reader_batches = {}
	local property_reader_count = 0
	local MAX_PROPERTY_READERS = 2048
	local PROPERTY_READER_BATCH = 32
	local function read_indexed_property(instance, propertyName)
		if type(propertyName) ~= "string" then return index(instance, propertyName) end
		local reader = property_readers[propertyName]
		if reader == nil then
			reader = false
			if #propertyName <= 128
				and property_reader_count < MAX_PROPERTY_READERS and type(loadstring) == "function" then
				property_reader_count += 1
				local source = "return function(object) return object["
					.. string.format("%q", propertyName) .. "] end"
				local compile_started = trace_enabled and os.clock()
				local loaded, chunk = pcall(loadstring, source, "saveinstance_property_reader")
				if loaded and type(chunk) == "function" then
					local built, candidate = pcall(chunk)
					if built and type(candidate) == "function" then reader = candidate end
				end
				if trace_enabled then
					trace_metrics.reader_compiles += 1
					trace_metrics.reader_compile_seconds += os.clock() - compile_started
				end
			end
			property_readers[propertyName] = reader
		elseif trace_enabled and reader then
			trace_metrics.reader_cache_hits += 1
		end
		if reader then return reader(instance) end
		if trace_enabled then trace_metrics.reader_cache_fallbacks += 1 end
		return index(instance, propertyName)
	end
	local function precompile_property_readers(properties)
		if type(loadstring) ~= "function" then return end
		local pending, seen = {}, {}
		for _, property in properties do
			local name = property.Name
			if type(name) == "string" and #name <= 128 and
				property_readers[name] == nil and not failed_reader_batches[name]
				and not seen[name] and
				property_reader_count + #pending < MAX_PROPERTY_READERS then
				seen[name] = true
				pending[#pending + 1] = name
			end
		end
		for first = 1, #pending, PROPERTY_READER_BATCH do
			local last = math.min(first + PROPERTY_READER_BATCH - 1, #pending)
			local parts = {"return {"}
			for offset = first, last do
				local quoted = string.format("%q", pending[offset])
				parts[#parts + 1] = "[" .. quoted
					.. "]=function(object) return object[" .. quoted .. "] end,"
			end
			parts[#parts + 1] = "}"
			local compile_started = trace_enabled and os.clock()
			local loaded, chunk = pcall(loadstring, table.concat(parts),
				"saveinstance_property_reader_batch")
			local built, readers = false, nil
			if loaded and type(chunk) == "function" then
				built, readers = pcall(chunk)
			end
			if trace_enabled then
				trace_metrics.reader_compiles += last - first + 1
				trace_metrics.reader_compile_seconds += os.clock() - compile_started
			end
			for offset = first, last do
				local name = pending[offset]
				local reader = built and type(readers) == "table"
					and rawget(readers, name) or nil
				if type(reader) == "function" then
					property_readers[name] = reader
					property_reader_count += 1
				else
					-- A broken batch must not be retried for each later class.
					-- The single-property reader remains available on first use.
					failed_reader_batches[name] = true
				end
			end
		end
	end
	-- @contract save-property-readers-end
	-- @contract save-hidden-fast-start
	-- These aliases matched the native getter on Part, SpawnLocation and
	-- TrussPart samples in Roblox build 22294. An inherited property is cloned
	-- per concrete class; verify its first value before using the public getter.
	local fast_hidden_aliases = {
		DefinesCapabilities = { Part = true, SpawnLocation = true, TrussPart = true,
			read = function(object) return object.Sandboxed end },
		size = { Part = true, SpawnLocation = true, TrussPart = true,
			read = function(object) return object.Size end },
		shape = { Part = true, SpawnLocation = true,
			read = function(object) return object.Shape end },
		formFactorRaw = { Part = true,
			read = function(object) return object.FormFactor end },
		style = { TrussPart = true,
			read = function(object) return object.Style end },
	}
	-- The native bridge reports these exact names as missing or unsupported on
	-- the sampled classes. A failed native read still takes the ordinary fallback.
	-- Retry periodically so a later instance can disprove the class-local miss.
	local retryable_hidden_misses = {
		MaterialVariantSerialized = true,
		SerializedOverrides = true,
		AttributesSerialize = true,
		Color3uint8 = true,
	}
	local function should_try_hidden(property, propertyName)
		if not retryable_hidden_misses[propertyName]
			or (property.HiddenUnavailableCount or 0) < 3 then return true end
		local skipped = (property.HiddenUnavailableSkips or 0) + 1
		property.HiddenUnavailableSkips = skipped
		return skipped % 64 == 0
	end
	local function observe_hidden_result(property, propertyName, ok, result)
		if not retryable_hidden_misses[propertyName] then return end
		if ok then
			property.HiddenUnavailableCount = nil
			property.HiddenUnavailableSkips = nil
		elseif type(result) == "string" and (
			string_find(result, "gethiddenproperty: property does not exist")
			or string_find(result, "gethiddenproperty: property type or getter is unavailable")) then
			property.HiddenUnavailableCount = (property.HiddenUnavailableCount or 0) + 1
		else
			property.HiddenUnavailableCount = nil
			property.HiddenUnavailableSkips = nil
		end
	end
	-- @contract save-hidden-fast-end

	local function ReadProperty(instance, property, propertyName, special, category, optional)
		local raw = __BREAK

		local InstanceOverride = InstancesOverrides[instance]
		if InstanceOverride then
			local PropertiesOverride = InstanceOverride.Properties
			if PropertiesOverride then
				local PropertyOverride = PropertiesOverride[propertyName]
				if PropertyOverride ~= nil then
					return PropertyOverride
				end
			end
		end

		local CanRead = property.CanRead

		if CanRead == false then -- * Skips because we've checked this property before
			return __BREAK
		end

		if special then
			if gethiddenproperty then
				local fast_alias = fast_hidden_aliases[propertyName]
				local fast_reader = fast_alias and fast_alias[instance.ClassName]
					and fast_alias.read
				if fast_reader
					and property.FastHiddenAlias ~= false then
					local fast_ok, fast_value = pcall(fast_reader, instance)
					if property.FastHiddenAlias == true and fast_ok
						and not filterPropVal(fast_value, propertyName, category) then
						return fast_value
					end
					if not fast_ok then
						property.FastHiddenAlias = false
					else
						property.FastHiddenCandidate = fast_value
					end
				end
				local ok, result
				if should_try_hidden(property, propertyName) then
					local hidden_started = trace_enabled and os.clock()
					ok, result = pcall(gethiddenproperty, instance, propertyName)
					if trace_enabled then
						trace_metrics.hidden_calls += 1
						local elapsed = os.clock() - hidden_started
						trace_metrics.hidden_seconds += elapsed
						record_hidden_timing(propertyName, elapsed)
					end
					observe_hidden_result(property, propertyName, ok, result)
				end
				if property.FastHiddenCandidate ~= nil then
					local candidate = property.FastHiddenCandidate
					property.FastHiddenCandidate = nil
					property.FastHiddenAlias = ok and result ~= nil
						and typeof(candidate) == typeof(result) and candidate == result
				end

				if ok then
					raw = result
				end

				if filterPropVal(raw, propertyName, category) then
					-- * Skip next time we encounter this too perhaps (unless there's a chance for it to be readable on other instance, somehow)

					if result ~= nil or not optional then
						if __DEBUG_MODE then
							__DEBUG_MODE("Filtered", propertyName)
						end
						-- Property.Special = false
						property.CanRead = false
					end

					return __BREAK -- ? We skip it because even if we use "" it will just reset to default in most cases, unless it's a string tag for example (same as not being defined)
				end
			end
		else
			if CanRead then
				local direct_started = trace_enabled and os.clock()
				raw = read_indexed_property(instance, propertyName)
				if trace_enabled then
					trace_metrics.direct_calls += 1
					trace_metrics.direct_seconds += os.clock() - direct_started
				end
			else -- Assuming CanRead == nil (untested)
				local probe_started = trace_enabled and os.clock()
				local ok, result = pcall(read_indexed_property, instance, propertyName)
				if trace_enabled then
					trace_metrics.probe_calls += 1
					trace_metrics.probe_seconds += os.clock() - probe_started
				end

				if ok then
					raw = result
				elseif gethiddenproperty then -- ! Be careful with this 'and gethiddenproperty' logic
					local hidden_started = trace_enabled and os.clock()
					ok, result = pcall(gethiddenproperty, instance, propertyName)
					if trace_enabled then
						trace_metrics.hidden_calls += 1
						local elapsed = os.clock() - hidden_started
						trace_metrics.hidden_seconds += elapsed
						record_hidden_timing(propertyName, elapsed)
					end

					if ok then
						raw = result

						property.Special = true
					end
				end

				property.CanRead = ok

				if not ok or filterPropVal(raw, propertyName, category) then
					return __BREAK
				end
			end
		end

		return raw
	end

	local function ReturnItem(className, instance)
		return '<Item class="' .. className .. '" referent="' .. GetRef(instance) .. '"><Properties>' -- TODO: Ideally this shouldn't return <Properties> as well as the line below to close it IF  IgnorePropertiesOfNotScriptsOnScriptsMode is Enabled OR If all properties are default (reduces file size by at least 1.4%)
	end

	local function ReturnProperty(tag, propertyName, value)
		return "<" .. tag .. ' name="' .. propertyName .. '">' .. value .. "</" .. tag .. ">"
	end

	local function ReturnValueAndTag(raw, valueType, descriptor)
		local value, tag = (descriptor or XML_Descriptors[valueType])(raw)

		return value, tag or valueType
	end

	local function InheritsFix(fixes, className, instance)
		local Fix = fixes[className]
		if Fix then
			return Fix
		elseif Fix == nil then
			for class_name, fix in fixes do
				if instance:IsA(class_name) then
					return fix
				end
			end
		end
	end

	local function GetInheritedProps(className)
		local cached = inherited_properties[className]
		if cached then
			return cached
		end

		local prop_list = {}
		local layer = ClassList[className]
		while layer do
			-- Access checks mutate CanRead/Special/GHPFFailed/Fallback. Keep
			-- cached API metadata pristine so later saves can try again.
			for _, property in layer.Properties do
				prop_list[#prop_list + 1] = table.clone(property)
			end

			layer = ClassList[layer.Superclass]
		end
		precompile_property_readers(prop_list)
		inherited_properties[className] = prop_list
		return prop_list
	end

	local function save_cache()
		local savestr = table.concat(savebuffer)

		local savestr_len = #savestr
		totalsize += savestr_len

		-- store chunk as-is (NO concatenation accumulation)
		table.insert(chunks, savestr)

		table.clear(savebuffer)
		savebuffer_size = 1

		if StatusText then
			StatusText.Text = "Saving.. Size: " .. get_size_format()
		end

		wait_for_render() -- ? Needed for at least 1fps (status text)
	end

	local function save_specific(className, properties)
		local Ref = Instance.new(className) -- ! Assuming anything passed here is Creatable
		local Item = ReturnItem(Ref.ClassName, Ref)

		for propertyName, val in properties do
			local whitelisted, value, tag

			-- TODO: Improve all sort of overrides & exceptions in the code (code below is awful)
			if propertyName == "Source" then
				tag = "ProtectedString"
				value = XML_Descriptors.__PROTECTEDSTRING(val)
				whitelisted = true
			elseif propertyName == "Name" then
				whitelisted = true
				value, tag = ReturnValueAndTag(val, "string") -- * Doubt ValueType will change
			end

			if whitelisted then
				Item ..= ReturnProperty(tag, propertyName, value)
			end
		end
		Item ..= "</Properties>"
		return Item
	end

	local UGCValidationService
	local function gethiddenproperty_fallback(instance, propertyName)
		if not UGCValidationService then
			UGCValidationService = service.UGCValidationService
		end
		-- A nil class-property result remains ambiguous in this engine API.
		return UGCValidationService:GetPropertyValue(instance, propertyName)
	end

	-- @contract save-hierarchy-yield-start
	-- Bound stalls without paying a frame of scheduler delay for every small batch.
	local SAVE_HIERARCHY_YIELD_SECONDS = 0.2
	local last_hierarchy_yield_clock = os.clock()
	local function maybe_yield_save_hierarchy()
		check_caller()
		if os.clock() - last_hierarchy_yield_clock < SAVE_HIERARCHY_YIELD_SECONDS then
			return
		end
		if not coroutine.isyieldable() then
			last_hierarchy_yield_clock = os.clock()
			return
		end
		local wait_started = trace_enabled and os.clock()
		task.wait()
		check_caller()
		last_hierarchy_yield_clock = os.clock()
		if trace_enabled then
			trace_metrics.yields += 1
			trace_metrics.wait_seconds += last_hierarchy_yield_clock - wait_started
		end
	end
	-- @contract save-hierarchy-yield-end
	local function save_hierarchy(hierarchy)
		for _, instance in hierarchy do
			maybe_yield_save_hierarchy()
			local InstanceOverride, ClassTagOverride, ClassNameOverride

			if not InstanceOverride then
				InstanceOverride = InstancesOverrides[instance]
				if InstanceOverride then
					ClassTagOverride = InstanceOverride.__ClassName
				end
			end
			local ClassName = instance.ClassName
			if trace_enabled then
				trace_instances += 1
				trace_class = ClassName
				trace_save("hierarchy", trace_instances, trace_properties, trace_class, false, trace_metrics)
			end

			local InstanceName = instance.Name
			local SkipEntirely

			if not ClassTagOverride then -- ! Assuming anything that has __ClassName comes from save_extra
				if IgnoreNotArchivable and not instance.Archivable then
					continue
				end

				SkipEntirely = IgnoreList[instance]
				if SkipEntirely then
					continue
				end

				do
					local OnIgnoredList = IgnoreList[ClassName]
					if OnIgnoredList and (OnIgnoredList == true or OnIgnoredList[InstanceName]) then
						continue
					end
				end

				if not DecompileIgnoring then
					DecompileIgnoring = DecompileIgnore[instance]

					if DecompileIgnoring == nil then
						local DecompileIgnored = DecompileIgnore[ClassName]
						if DecompileIgnored then
							DecompileIgnoring = DecompileIgnored == true or DecompileIgnored[InstanceName]
						end
					end

					if DecompileIgnoring then
						DecompileIgnoring = instance
					elseif DecompileIgnoring == false then
						DecompileIgnoring = 1 -- Ignore one instance
					end
				end

				do
					local Fix = NotCreatableFixes[ClassName]

					if Fix then
						if SaveNotCreatable then
							ClassName, InstanceOverride = Fix, replaceClassName(instance, InstanceName, ClassName)
						else
							continue -- They won't show up in Studio anyway (Enable SaveNotCreatable if you wish to bypass this)
						end
					else -- ! Assuming nothing that is a PartOperation or inherits from it is in NotCreatableFixes
						if TreatUnionsAsParts and instance:IsA("PartOperation") then
							ClassName, InstanceOverride = "Part", replaceClassName(instance, InstanceName, ClassName)
							ClassNameOverride = "BasePart" -- * Mutual Superclass for PartOperation and Part; For properties only
						elseif not ClassList[ClassName] then -- ? API Dump is outdated then
							if __DEBUG_MODE then
								__DEBUG_MODE("Class not Found", ClassName)
							end

							ClassTagOverride = ClassName -- ? To at least retain .ClassName unlike the rest of the class-specific properties
							ClassName = "Folder" -- ? replaceClassName is not needed because of the ClassTagOverride
						end
					end
				end
			end
			-- ? The reason we only save .Name (and few other props in save_specific) is because
			-- ? we can be sure this is a custom container (ex. NilInstancesFixes)
			-- ? However, in case of NotCreatableFixes, the Instance might have Tags, Attributes etc. that can potentially be saved (even though it's a Folder)
			if InstanceOverride and InstanceOverride.__SaveSpecific then
				savebuffer[savebuffer_size] = save_specific(ClassName, InstanceOverride.Properties) -- ! Assuming anything that has __SaveSpecific will have .Properties
				savebuffer_size += 1
			else
				-- local Properties =
				savebuffer[savebuffer_size] = ReturnItem(ClassTagOverride or ClassName, instance) -- TODO: Ideally this shouldn't return <Properties> as well as the line below to close it IF  IgnorePropertiesOfNotScriptsOnScriptsMode is ENABLED
				savebuffer_size += 1
				if not (IgnorePropertiesOfNotScriptsOnScriptsMode and not isLuaSourceContainer(instance)) then
					local default_instance, new_def_inst

					if IgnoreDefaultProperties then
						default_instance = default_instances[ClassName]
						if not default_instance then
							local Class = ClassList[ClassName]
							if not Class.NotCreatable then -- __api_dump_class_not_creatable__ also indicates this
								-- NotCreatableFixes are exceptions to the check above meaning if we don't keep the NotCreatableFixes updated then Instance.new below might start erroring in the future potentially; HOWEVER IsPropertyModified solves this issue and no updates are really needed as NotCreatableFixes is up-to-date as of VERSION-HERE (which is when IPM gets enabled)
								local ok, result = pcall(Instance.new, ClassName) -- ! pcall is needed for level 3 execs (for example TestService); EXCEPTION NOTED ABOVE (irrelevant)

								if ok then
									new_def_inst = result

									default_instance = {}

									default_instances[ClassName] = default_instance
								else
									Class.NotCreatable = true
									if __DEBUG_MODE then
										__DEBUG_MODE("Failed to create default Instance", ClassName, result)
									end
								end
							elseif __DEBUG_MODE then
								__DEBUG_MODE("Unable to create default Instance (NotCreatable)", ClassName)
							end
						end
					end

					for _, Property in GetInheritedProps(ClassNameOverride or ClassName) do
						if trace_enabled then
							trace_properties += 1
							trace_save("properties", trace_instances, trace_properties, trace_class, false, trace_metrics)
						end
						maybe_yield_save_hierarchy()
						local PropertyName = Property.Name

						if IgnoreProperties[PropertyName] then
							continue
						end

						local ValueType = Property.ValueType

						if IgnoreSharedStrings and ValueType == "SharedString" then -- ? More info in Options
							continue
						end

						local Special, Category, Optional = Property.Special, Property.Category, Property.Optional
						local raw
						if
							not (
								ValueType == "ProtectedString"
								and PropertyName == "Source"
								and isLuaSourceContainer(instance)
							)
						then
						local read_started = trace_enabled and os.clock()
							raw = ReadProperty(instance, Property, PropertyName, Special, Category, Optional)
						if trace_enabled then
							trace_metrics.reads += 1
							trace_metrics.read_seconds += os.clock() - read_started
						end

							if raw == __BREAK then -- ! Assuming __BREAK is always returned when there's a failure to read a property
								local GHPFFailed, Fallback = Property.GHPFFailed, Property.Fallback
								if GHPFFailed and not Fallback then
									continue
								end

								if not GHPFFailed then
									local fallback_started = trace_enabled and os.clock()
									local ok, result = pcall(gethiddenproperty_fallback, instance, PropertyName) -- * This helps in reading: Vector3int16, OptionalCoordinateFrame DataTypes. It also acts as an almost entire fallback for gethiddenproperty in case it is missing
									if trace_enabled then
										trace_metrics.fallbacks += 1
										trace_metrics.fallback_seconds += os.clock() - fallback_started
									end
									if result == nil and not Optional then
										ok = nil
									end

									if ok then
										raw = result
									else
										GHPFFailed = true
										Property.GHPFFailed = GHPFFailed
									end
								end

								if GHPFFailed and Fallback then
									local ok, result = pcall(Fallback, instance)

									if ok then
										raw = result
									else
										Property.Fallback = nil -- Low level execs might fail due to lack of some Capabilities
										if __DEBUG_MODE then
											__DEBUG_MODE("Fix Failed", PropertyName, result)
										end
										continue
									end
								end

								if raw == __BREAK then
									continue
								end
							end

							-- Special = Property.Special -- ? Read TODO below (must be updated if it's used frequently afterwards)

							if
								default_instance
								and Property.CanRead
								and not Property.Special -- TODO: .Special is checked more than once (because it might be updated during ReadProperty)
							then -- ? Could be not just "Source" in the future
								if new_def_inst then
									default_instance[PropertyName] = read_indexed_property(new_def_inst, PropertyName)
								end
								if default_instance[PropertyName] == raw then
									continue
								end
							end
						end
						-- Serialization start

						if SharedStringOverwrite and ValueType == "BinaryString" then -- TODO: Convert this to table if more types are added
							ValueType = "SharedString"
						end

						if AnonymizableTypes and AnonymizableTypes[ValueType] then
							-- TODO This might cause issues on non-unique Usernames (ex. "Cake" if game is about cakes then everything supposedly related to your name will be replaced with "Roblox"); Certain UserIds might also affect numbers, like if your UserId is 2481848 and there is some number that matches 2481848 then that number will be replaced with 1, potentially making the number incorrect.
							-- TODO So for now it's best to keep this disabled by default

							if ValueType == "string" then
								raw = gsubCaseInsensitive(raw, LP_Name, ANON_Name)
							elseif raw == LP_UserId then
								raw = ANON_UserId
							end
						end

						local tag, value
						if Category == "Class" then
							tag = "Ref"
							if raw then
								if SaveNotCreatableWillBeEnabled then
									local Fix = NotCreatableFixes[raw.ClassName]
									if
										Fix
										and (
											PropertyName == "PlayerToHideFrom"
											or ValueType ~= "Instance" and ValueType ~= Fix
										)
									then -- * To avoid errors
										continue
									end
								end

								value = GetRef(raw)
							else
								value = "null"
							end
						elseif Category == "Enum" then -- ! We do this order (Enums before Descriptors) specifically because Font Enum might get a Font Descriptor despite having Enum Category, unlike Font DataType which that Descriptor is meant for
							value, tag = XML_Descriptors.EnumItem(raw)
						else
							local Descriptor = XML_Descriptors[ValueType]

							if Descriptor then
								value, tag = ReturnValueAndTag(raw, ValueType, Descriptor)
							elseif ValueType == "ProtectedString" then -- TODO: Try fitting this inside Descriptors
								tag = ValueType

								if PropertyName == "Source" then
									if DecompileIgnoring then -- ? Should this really prevent extraction of the original source if present ?
										if DecompileIgnoring == 1 then
											DecompileIgnoring = nil
										end
										value = "-- Ignored"
									else
										local should_decompile = true
										local LinkedSource
										local o, LinkedSource_Url = pcall(index, instance, "LinkedSource") -- ! AuroraScript has Source but not LinkedSource
										if not o then
											LinkedSource_Url = ""
										end
										local hasLinkedSource = LinkedSource_Url ~= ""
										local LinkedSource_type
										if hasLinkedSource then
											local Path = instance:GetFullName()
											if RecoveredScripts then
												table.insert(RecoveredScripts, Path)
											end

											LinkedSource = string.match(LinkedSource_Url, "%w+$") -- TODO: No sure if this pattern matches all possible cases. Example is: 'rbxassetid://0&hash=cd73dd2fe5e5013137231c227da3167e'
											if LinkedSource then
												if ScriptCache then
													local cached = ldeccache[LinkedSource]

													if cached then
														value = cached
														should_decompile = nil
													end
												end
												if should_decompile then
													if DecompileJobless then
														value = "-- Not found in LinkedSource ScriptCache"
														should_decompile = nil
													end

													LinkedSource_type = string.find(LinkedSource, "%a") and "hash"
														or "id"

													local asset = LinkedSource_type .. "=" .. LinkedSource

													local ok, source = pcall(function()
														-- Credits @halffalse
														return game:HttpGet(
															"https://assetdelivery.roblox.com/v1/asset/?" .. asset
														)
													end)

													if ok and filterLinkedSource(source) then
														if ScriptCache then
															ldeccache[LinkedSource] = source
														end

														value = source

														should_decompile = nil
													end
												end
											else --if __DEBUG_MODE then -- * We print this anyway because very important
												warn(
													"FAILED TO EXTRACT ORIGINAL SCRIPT SOURCE (OPEN A GITHUB ISSUE): ",
													instance:GetFullName(),
													LinkedSource_Url
												)
											end
										end

										if should_decompile then
											local isLocalScript = instance:IsA("LocalScript")
											if
												isLocalScript and instance.RunContext == Enum.RunContext.Server
												or not isLocalScript
													and instance:IsA("Script")
													and instance.RunContext ~= Enum.RunContext.Client
											then
												value = "-- [FilteringEnabled] Server Scripts are IMPOSSIBLE to save" -- TODO: Could be not just server scripts in the future
											else
												value = ldecompile(instance)
												if SaveBytecode then
													local output = SaveBytecode(instance)
													if output then
														value = output .. value
													end
												end
											end
										end

										value = "-- Saved by UniversalSynSaveInstance (Join to Copy Games) https://discord.gg/wx4ThpAsmw\n\n"
											.. (hasLinkedSource and "-- Original Source: https://assetdelivery.roblox.com/v1/asset/?" .. (LinkedSource_type or "id") .. "=" .. (LinkedSource or LinkedSource_Url) .. "\n\n" or "")
											.. value
									end
								end
								value = XML_Descriptors.__PROTECTEDSTRING(value)
							else
								--OptionalCoordinateFrame and so on, we make it dynamic

								if Optional then
									Descriptor = XML_Descriptors[Optional]

									if Descriptor then
										if raw == nil then
											-- * It can be empty, because it's optional
											-- ? Though why even save it if it's empty considering it's optional
											continue
										-- value, tag = "", ValueType
										else
											value, tag = ReturnValueAndTag(raw, ValueType, Descriptor)
										end
									end
								end
							end
						end

						if tag then
							savebuffer[savebuffer_size] = ReturnProperty(tag, PropertyName, value)
							savebuffer_size += 1
						else --if __DEBUG_MODE then -- * We print this anyway because very important
							warn("UNSUPPORTED TYPE (OPEN A GITHUB ISSUE): ", ValueType, ClassName, PropertyName)
						end
					end
				end
				savebuffer[savebuffer_size] = "</Properties>"
				savebuffer_size += 1

				if SaveCacheInterval < savebuffer_size then
					save_cache()
				end
			end

			if SkipEntirely ~= false then -- ? We save instance without it's descendants in this case (== false)
				local Children = InstanceOverride and InstanceOverride.__Children or instance:GetChildren()

				if #Children ~= 0 then
					save_hierarchy(Children)
				end
			end

			if DecompileIgnoring and DecompileIgnoring == instance then
				DecompileIgnoring = nil
			end

			savebuffer[savebuffer_size] = "</Item>"
			savebuffer_size += 1
		end
	end

	local function save_extra(name, instanceOrTable, saveProps, customClassName, source)
		if not customClassName then
			customClassName = "Folder"
		end

		local properties = { Name = name, Source = source }
		local hierarchy

		if instanceOrTable then
			if type(instanceOrTable) == "table" then
				hierarchy = instanceOrTable
			else
				hierarchy = instanceOrTable:GetChildren()
				if saveProps then
					-- IgnoreList[instanceOrTable] = nil
					-- IgnoreNotArchivable = false

					InstancesOverrides[instanceOrTable] = {
						__ClassName = customClassName, -- ! Assuming any class that contains ProtectedString is never passed, because it expects bytecode, not normal code
						-- __Children = hierarchy,
						Properties = properties,
					}

					save_hierarchy({ instanceOrTable })
				end
			end
		end

		if not saveProps then
			savebuffer[savebuffer_size] = save_specific(customClassName, properties)
			savebuffer_size += 1
			if hierarchy then
				save_hierarchy(hierarchy)
			end
			savebuffer[savebuffer_size] = "</Item>"
			savebuffer_size += 1
		end
	end

	local function save_game()
		check_caller()
		do
			if IsModel then
				--[[
			-- ? Roblox encodes the following additional attributes. These are not required. Moreover, any defined schemas are ignored, and not required for a file to be valid: xmlns:xmime="http://www.w3.org/2005/05/xmlmime" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" xsi:noNamespaceSchemaLocation="http://www.roblox.com/roblox.xsd"
			Also http can be converted to https but not sure if Roblox cares
			-- ? <External>null</External><External>nil</External>  - <External> is a legacy concept that is no longer used.
		]]
				header ..= '<Meta name="ExplicitAutoJoints">true</Meta>'
			end
			if writefile and not OPTIONS.Callback then
				writefile(placename, header) -- TODO This is sort of useless if writefile will be used at the end (like if AlternativeWritefile and Callback are unused)
			end
		end
		if trace_enabled then trace_save("hierarchy_start", trace_instances, trace_properties, trace_class, true, trace_metrics) end

		-- TODO Find a better solution for this
		SaveNotCreatableWillBeEnabled = SaveNotCreatable
			or (IsolateLocalPlayer or IsolateLocalPlayerCharacter) and IsolateLocalPlayer
			or IsolatePlayers
			or NilInstances and global_container.getnilinstances -- ! Make sure this accurately reflects everything below

		save_hierarchy(ToSaveList)
		check_caller()
		if trace_enabled then flush_hidden_timings() end
		if trace_enabled then trace_save("hierarchy_done", trace_instances, trace_properties, trace_class, true, trace_metrics) end

		if IsolateLocalPlayer or IsolateLocalPlayerCharacter then
			local LocalPlayer = service.Players.LocalPlayer
			if LocalPlayer then
				if IsolateLocalPlayer then
					SaveNotCreatable = true
					save_extra("LocalPlayer", LocalPlayer, true)
				end
				if IsolateLocalPlayerCharacter then
					local LocalPlayerCharacter = LocalPlayer.Character
					if LocalPlayerCharacter then
						save_extra("LocalPlayer Character", LocalPlayerCharacter, true, "Model")
					end
				end
			end
		end

		if IsolateStarterPlayer then
			-- SaveNotCreatable = true -- TODO: Enable if StarterPlayerScripts or StarterCharacterScripts stop showing up in isolated folder in Studio
			save_extra("StarterPlayer", service.StarterPlayer) -- no reason to saveprops as you can see the props on the original instance
		end

		if IsolatePlayers then
			SaveNotCreatable = true
			save_extra("Players", service.Players) -- no reason to saveprops as you can see the props on the original instance
		end

		if NilInstances and global_container.getnilinstances then
			local nil_instances, nil_instances_size = {}, 1

			local NilInstancesFixes = OPTIONS.NilInstancesFixes

			for _, instance in global_container.getnilinstances() do
				if instance == game then
					instance = nil
					-- break
				else
					local ClassName = instance.ClassName

					local Fix = InheritsFix(NilInstancesFixes, ClassName, instance)

					if Fix then
						instance = Fix(instance, InstancesOverrides)
						-- continue
					end

					local Class = ClassList[ClassName]
					if Class then
						if Class.Service then -- For CSGDictionaryService, NonReplicatedCSGDictionaryService, LogService, ProximityPromptService, TestService & more
							-- instance.Parent = game
							instance = nil
							-- continue
						end
					end
				end
				if instance then
					nil_instances[nil_instances_size] = instance
					nil_instances_size += 1
				end
			end
			SaveNotCreatable = true
			save_extra("Nil Instances", nil_instances)
		end

		if OPTIONS.ReadMe then
			save_extra(
				"README",
				nil,
				nil,
				"Script",
				"--[[\n"
					.. (#RecoveredScripts ~= 0 and "\t\tIMPORTANT: Original Source of these Scripts was Recovered: " .. service.HttpService:JSONEncode(
						RecoveredScripts
					) .. "\n" or "")
					.. [[
		Thank you for using UniversalSynSaveInstance (Join to Copy Games) https://discord.gg/wx4ThpAsmw.

		If you didn't save in Binary (rbxl) - it's recommended to save the game right away to take advantage of the binary format & to preserve values of certain properties if you used IgnoreDefaultProperties setting (as they might change in the future).
		You can do that by going to FILE -> Save to File As -> Make sure File Name ends with .rbxl -> Save

		ServerStorage, ServerScriptService and Server Scripts are IMPOSSIBLE to save because of FilteringEnabled.

		If your player cannot spawn into the game, please move the scripts in StarterPlayer somewhere else or delete them. Then run `game:GetService("Players").CharacterAutoLoads = true`.
		And use "Play Here" to start game instead of "Play" to spawn your Character where your Camera currently is.

		If the chat system does not work, please use the explorer and delete everything inside the TextChatService/Chat service(s). 
		Or run `game:GetService("Chat"):ClearAllChildren() game:GetService("TextChatService"):ClearAllChildren()`
				
		If Union and MeshPart collisions don't work, run the script below in the Studio Command Bar:
				
				
		local C = game:GetService("CoreGui")
		local D = Enum.CollisionFidelity.Default
				
		for _, v in game:GetDescendants() do
			if v:IsA("TriangleMeshPart") and not v:IsDescendantOf(C) then
				v.CollisionFidelity = D
			end
		end
		print("Done")
				
		If you can't move the Camera, run this script in the Studio Command Bar:
			
		workspace.CurrentCamera.CameraType = Enum.CameraType.Fixed
		
		Or Destroy the Camera.

		This file was generated with the following settings:
		]]
					.. service.HttpService:JSONEncode(OPTIONS)
					.. "\n\n\t\tElapsed time: "
					.. os.clock() - elapse_t
					.. " Date (UTC): "
					.. DateTime.now():FormatUniversalTime("LL LTS", "en-gb")
					.. " PlaceId: "
					.. game.PlaceId
					.. " PlaceVersion: "
					.. game.PlaceVersion
					.. " Client Version: "
					.. FULL_VERSION
					.. " Platform: "
					.. (
						select(
							2,
							pcall(function()
								return service.UserInputService:GetPlatform().Name -- Won't work on lvl 2 execs but we can safely assume they're on PC (and likely Windows)
							end)
						) or "Unknown"
					)
					.. " Executor: "
					.. (identify_executor and table.concat({ identify_executor() }, " ") or "Unknown")
					.. "\n]]"
			)
		end
		do
			local tmp = { "<SharedStrings>" }
			for value, identifier in SharedStrings do
				table.insert(tmp, '<SharedString md5="' .. identifier .. '">' .. value .. "</SharedString>")
			end

			if 1 < #tmp then -- next(SharedStrings) check also works but seems to be slower
				savebuffer[savebuffer_size] = table.concat(tmp)
				savebuffer_size += 1
				savebuffer[savebuffer_size] = "</SharedStrings>"
				savebuffer_size += 1
			end
		end

		savebuffer[savebuffer_size] =
			"</roblox><!-- Saved by UniversalSynSaveInstance (Join to Copy Games) https://discord.gg/wx4ThpAsmw -->"
		savebuffer_size += 1
		if trace_enabled then trace_save("cache_start", trace_instances, trace_properties, trace_class, true, trace_metrics) end
		save_cache()
		if trace_enabled then trace_save("cache_done", trace_instances, trace_properties, trace_class, true, trace_metrics) end
		do
			local function buildFinalString(chunks)
				local parts = table.create(#chunks + 1)
				parts[1] = header

				table.move(chunks, 1, #chunks, 2, parts)

				return table.concat(parts)
			end

			local Callback = OPTIONS.Callback
			if Callback then
				Callback(buildFinalString(chunks), chunks)
			elseif OPTIONS.AlternativeWritefile and appendfile then
				if trace_enabled then trace_save("append_start", trace_instances, trace_properties, trace_class, true, trace_metrics) end
				local SEGMENT_SIZE = 4145728 -- Celery has an arbitrary savefile/appendfile size limit of ~4MB for reasons unknown. This is a workaround to save the file in segments.
				local totallen = 0
				for _, chunk in chunks do
					totallen += math.ceil(#chunk / SEGMENT_SIZE)
				end

				local currentlen = 0

				for _, chunk in chunks do
					local chunk_len = #chunk
					local offset = 1

					while offset <= chunk_len do
						local savestr = string.sub(chunk, offset, offset + SEGMENT_SIZE - 1)

						run_with_loading(
							"Writing to File " .. math.round(currentlen / totallen * 100) .. "% (Depends on Exec)",
							nil,
							true,
							appendfile,
							placename,
							savestr
						)

						currentlen += 1
						offset += SEGMENT_SIZE

						if offset <= chunk_len then
							task.wait()
						end
					end
				end
				if trace_enabled then trace_save("append_done", trace_instances, trace_properties, trace_class, true, trace_metrics) end
			else
				if trace_enabled then trace_save("write_start", trace_instances, trace_properties, trace_class, true, trace_metrics) end
				run_with_loading(
					"Writing " .. get_size_format() .. " to File (Depends on Exec)",
					nil,
					true,
					writefile,
					placename,
					buildFinalString(chunks)
				)
				if trace_enabled then trace_save("write_done", trace_instances, trace_properties, trace_class, true, trace_metrics) end
			end
		end
	end

	local function Connect(event, func)
		assert(not request_closed, "saveinstance request has ended")
		table.insert(Connections, event:Connect(func))
	end
	do
		local Players = service.Players

		if IgnoreList.Model ~= true then
			local function ignoreCharacter(player)
				Connect(player.CharacterAdded, function(character)
					IgnoreList[character] = true
				end)

				local Character = player.Character
				if Character then
					IgnoreList[Character] = true
				end
			end

			if not OPTIONS.SavePlayerCharacters then
				Connect(Players.PlayerAdded, function(player)
					ignoreCharacter(player)
				end)

				for _, player in Players:GetPlayers() do
					ignoreCharacter(player)
				end
			else
				IgnoreNotArchivable = false -- TODO Bad solution (Characters are NotArchivable); Also make sure the next solution is compatible with IsolateLocalPlayerCharacter
				if IsolateLocalPlayerCharacter then
					spawn_request(function()
						ignoreCharacter(GetLocalPlayer())
					end)
				end
			end
		end
		if IsolateLocalPlayer and IgnoreList.Player ~= true then
			spawn_request(function()
				IgnoreList[GetLocalPlayer()] = true
			end)
		end
	end

	if OPTIONS.KillAllScripts and not GLOBAL_ENV.USSI_KAS then
		GLOBAL_ENV.USSI_KAS = true
		-- * partial credits @centerepic
		game:GetService("ScriptContext"):SetTimeout(math.clamp(SaveCacheInterval * 0.000047, 20, 30))

		local self = coroutine.running()
		do
			local islclosure = islclosure
			local isexecutorclosure = isexecutorclosure or checkclosure or isourclosure
			local hookfunction = not ArrayToDict({ "SirHurt", "Volt" })[EXECUTOR_NAME] and hookfunction

			local function filterNkill(f)
				if not f then
					return
				end

				for _, v in table.clone(f()) do
					local _type = type(v)
					if _type == "thread" then
						if v ~= self then
							pcall(coroutine.close, v)
						end
					elseif _type == "function" then
						if
							(not islclosure or islclosure(v)) and (not isexecutorclosure or not isexecutorclosure(v))
						then
							if hookfunction then
								pcall(hookfunction, v, coroutine.yield)
							end
						end
					end
				end
			end

			filterNkill(debug and debug.getregistry or getreg or getregistry)
			filterNkill(getallthreads)
			filterNkill(getgc)
		end
	end

	if IsolateStarterPlayer then
		IgnoreList.StarterPlayer = false
	end

	if IsolatePlayers then
		IgnoreList.Players = false
	end

	if OPTIONS.ShowStatus then
		previous_status_gui = rawget(GLOBAL_ENV, "_statustext")
		StatusGui = Instance.new("ScreenGui")
		rawset(GLOBAL_ENV, "_statustext", StatusGui)

		StatusGui.DisplayOrder = 2e9
		pcall(function() -- ? Compatibility with level 2
			StatusGui.OnTopOfCoreBlur = true
		end)

		StatusText = Instance.new("TextLabel")

		StatusText.Text = "Saving..."

		StatusText.BackgroundTransparency = 1
		StatusText.Font = Enum.Font.Code
		StatusText.AnchorPoint = Vector2.new(1)
		StatusText.Position = UDim2.new(1)
		StatusText.Size = UDim2.new(0.3, 0, 0, 20)

		StatusText.TextColor3 = Color3.new(1, 1, 1)
		StatusText.TextScaled = true
		StatusText.TextStrokeTransparency = 0.7
		StatusText.TextXAlignment = Enum.TextXAlignment.Right
		StatusText.TextYAlignment = Enum.TextYAlignment.Top

		StatusText.Parent = StatusGui

		local function randomString()
			local length = math.random(10, 20)
			local randomarray = table.create(length)
			for i = 1, length do
				randomarray[i] = string.char(math.random(32, 126))
			end
			return table.concat(randomarray)
		end

		if global_container.gethui then
			StatusGui.Name = randomString()
			StatusGui.Parent = global_container.gethui()
		else
			if global_container.protectgui then
				StatusGui.Name = randomString()
				global_container.protectgui(StatusGui)
				StatusGui.Parent = game:GetService("CoreGui")
			else
				local RobloxGui = game:GetService("CoreGui"):FindFirstChild("RobloxGui")
				if RobloxGui then
					StatusGui.Parent = RobloxGui
				else
					StatusGui.Name = randomString()
					StatusGui.Parent = game:GetService("CoreGui")
				end
			end
		end
	end

	do
		if OPTIONS.SafeMode then
			spawn_request(function()
				local LocalPlayer = GetLocalPlayer()

				local PlayerScripts = LocalPlayer:FindFirstChildOfClass("PlayerScripts")
				if PlayerScripts then
					local function construct_InstanceOverride(instance)
						local children = instance:GetChildren()
						InstancesOverrides[instance] = {
							__Children = children,
						}
						for _, child in children do
							construct_InstanceOverride(child)
						end
					end
					construct_InstanceOverride(PlayerScripts)

					InstancesOverrides[LocalPlayer] = {
						__Children = LocalPlayer:GetChildren(),
						Properties = { Name = "[" .. LocalPlayer.ClassName .. "] " .. LocalPlayer.Name },
					}
				end
				local msg =
					"[SAVEINSTANCE SAFEMODE]\nSaving..\nDo NOT leave\nLVL7 Executor RECOMMENDED for more SAFETY\nTo Disable this: SafeMode=false (Less Protection)"
				local function Kick()
					LocalPlayer:Kick(msg)
				end

				Kick()
				pcall(function()
					Connect(service.GuiService.ErrorMessageChanged, function()
						if service.GuiService:GetErrorMessage() ~= msg then
							Kick()
						end
					end)
				end)
				wait_for_render()
				-- task.wait(5)
				-- task.delay(10, service.GuiService.ClearError, service.GuiService)
			end)

			if CustomOptions_valid["BoostFPS"] == nil then
				OPTIONS.BoostFPS = true
			end
		end

		if OPTIONS.BoostFPS then
			render_service = service.RunService
			local known, enabled = pcall(function() return render_service:Is3dRenderingEnabled() end)
			previous_rendering = not known or type(enabled) ~= "boolean" or enabled
			render_service:Set3dRenderingEnabled(false)
		end

		if OPTIONS.AntiIdle then
			local Idled = GetLocalPlayer().Idled
			Connect(Idled, function()
				service.VirtualInputManager:SendMouseWheelEvent(
					service.UserInputService:GetMouseLocation().X,
					service.UserInputService:GetMouseLocation().Y,
					true,
					game
				)
			end)
		end

		if not ClassList then -- means first run
			do -- * Load Region of DÃ©jÃ  Vu
				if gethiddenproperty then
					local o, r = pcall(gethiddenproperty, workspace, "StreamOutBehavior")
					if not o or r ~= nil and typeof(r) ~= "EnumItem" then -- * Tests if gethiddenproperty is broken
						gethiddenproperty = nil
					else
						o, r =
							pcall(gethiddenproperty, Instance.new("AnimationRigData", Instance.new("Folder")), "parent") -- * Tests how it reacts to property overlap (shadowing) due to AnimationRigData.parent; expected BinaryString

						if o and r ~= nil and type(r) ~= "string" then
							gethiddenproperty = nil
						end
					end
				end
				do
					-- Keep the stock bit32 table identity: protected loaders
					-- fingerprint both the table and its C closures against
					-- getrenv(). The byteswap shim is only for old builds and
					-- stays private to this scope.
					local private_bit32 = bit32
					if
						not private_bit32.byteswap
						or not (function()
							local o, r = pcall(private_bit32.byteswap, 2712847316)
							if not o then
								return -- It might be disabled on some builds
							end
							return r == 3569595041
						end)()
					then -- Because Fluxus is missing byteswap
						-- https://github.com/luau-lang/rfcs/blob/master/docs/function-bit32-byteswap.md
						private_bit32 = table.clone(bit32)

						private_bit32.byteswap = function(n)
							return bit32.bor(
								bit32.lshift(n, 24),
								bit32.band(bit32.lshift(n, 8), 0xFF0000),
								bit32.band(bit32.rshift(n, 8), 0xFF00),
								bit32.rshift(n, 24)
							)
						end
						if table.isfrozen(bit32) then
							private_bit32 = table.freeze(private_bit32)
						end
					end
					assert(type(private_bit32.byteswap) == "function",
						"saveinstance: bit32.byteswap unavailable")

					-- Use the installed encoder directly: no benchmark or optional
					-- EncodingService dependency is needed by this integration.
					assert(type(base64encode) == "function", "saveinstance: base64 encoder unavailable")
				end
			end
			do
				local ok, result = pcall(FetchAPI)
				if ok then
					ClassList = result
					if trace_enabled then trace_save("api_ready", trace_instances, trace_properties, trace_class, true, trace_metrics) end
				else
					error("saveinstance: failed to load the API dump: " .. tostring(result), 0)
				end
			end
		end

		elapse_t = os.clock()

		save_game()
		if OPTIONS.ShutdownWhenDone then
			Cleanup()
			game:Shutdown()
		end
		return placename
	end
	end -- run_save: every setup, serialization, and file-write failure is protected.
	return run_save_owned(task.spawn, task.wait, run_save, Cleanup)
end

return synsaveinstance

]======]
local function create_bundled_saveinstance()
    local compiled, reason = loadstring(SAVEINSTANCE_SOURCE, "synsaveinstance")
    assert(type(compiled) == "function", reason or "bundled saveinstance failed to compile")
    return compiled()
end
local bundled_saveinstance
local function copy_save_options(value, seen)
    if type(value) ~= "table" then return value end
    seen = seen or {}
    if seen[value] then return seen[value] end
    local copy = table.clone(value)
    seen[value] = copy
    for key, child in next, value do
        rawset(copy, key, copy_save_options(child, seen))
    end
    return copy
end
function saveinstance(options, more_options)
    assert(options == nil or type(options) == "table" or typeof(options) == "Instance"
        or type(options) == "string", "saveinstance expects options, an Instance, or a path")
    assert(more_options == nil or type(more_options) == "table", "saveinstance options must be a table")
    options, more_options = copy_save_options(options), copy_save_options(more_options)
    if type(options) == "string" then
        local normalized = more_options and table.clone(more_options) or {}
        normalized.FilePath = options
        options, more_options = normalized, nil
    end
    if bundled_saveinstance == nil then
        bundled_saveinstance = create_bundled_saveinstance()
        assert(type(bundled_saveinstance) == "function", "bundled saveinstance failed to initialize")
    end
    return bundled_saveinstance(options, more_options)
end
-- @vendor UniversalSynSaveInstance end


-- @section httpget-guard
do

local data_model, send_request = game, request
local function http_get(self, url, no_cache)
    assert(self == data_model, "HttpGet expects the DataModel as its first argument")
    assert(type(url) == "string", "HttpGet expects a URL string")
    assert(no_cache == nil or type(no_cache) == "boolean", "HttpGet NoCache flag must be a boolean")
    -- Loaders (Luarmor among them) embed a per-request timestamp/token in the
    -- response and reject a saved or replayed copy as outdated. Always fetch a
    -- fresh body; the engine performs its own safe caching where appropriate.
    local response = send_request({ Url = url, Method = "GET" })
    assert(response.Success, "HttpGet failed: HTTP " .. tostring(response.StatusCode))
    return response.Body
end
local function http_post(self, url, data, content_type)
    assert(self == data_model, "HttpPost expects the DataModel as its first argument")
    assert(type(url) == "string", "HttpPost expects a URL string")
    assert(type(data) == "string", "HttpPost expects a body string")
    assert(content_type == nil or type(content_type) == "string",
        "HttpPost content type must be a string")
    local response = send_request({Url = url, Method = "POST", Body = data,
        Headers = {["Content-Type"] = content_type or "application/json"}})
    assert(response.Success, "HttpPost failed: HTTP " .. tostring(response.StatusCode))
    return response.Body
end
local function is_http_get(method)
    return method == "HttpGet" or method == "HttpGetAsync"
end
local function is_http_post(method)
    return method == "HttpPost" or method == "HttpPostAsync"
end

local denied_by_class = {
    MarketplaceService = {
        "PerformPurchase", "PerformPurchaseV2", "PerformBulkPurchase",
        "PerformSubscriptionPurchase", "PerformSubscriptionPurchaseV2",
        "PerformCancelSubscription", "PrepareCollectiblesPurchase",
        "PromptPurchase", "PromptProductPurchase", "PromptGamePassPurchase",
        "PromptBundlePurchase", "PromptBulkPurchase", "PromptPremiumPurchase",
        "PromptSubscriptionPurchase", "PromptCancelSubscription",
        "PromptRobloxSubscriptionPurchase", "PromptVIPServerPurchase",
        "PromptCollectiblesPurchase", "PromptNativePurchase",
        "PromptNativePurchaseWithContext", "PromptNativePurchaseWithLocalPlayer",
        "PromptNativePurchaseWithLocalPlayerWithPaymentSessionId",
        "PromptNativePurchaseWithPaymentSessionId", "PromptRobloxPurchase",
        "PromptThirdPartyPurchase", "GetRobuxBalance",
        "GetUserSubscriptionPaymentHistoryAsync",
        "GetUserSubscriptionDetailsInternalAsync",
    },
    HttpRbxApiService = {
        "GetAsyncFullUrl", "GetAsync", "PostAsync", "PostAsyncFullUrl",
        "RequestAsync",
    },
    HttpService = { "RequestInternal", "requestInternal" },
    OpenCloudService = { "HttpRequestAsync", "InvokeAsync", "GetApiV1" },
    ContentProvider = { "SetBaseUrl" },
    AccountService = {
        "GetCredentialsHeaders", "GetDeviceAccessToken",
        "GetDeviceIntegrityToken", "GetDeviceIntegrityTokenYield",
    },
    CaptureService = {
        "RetrieveCaptures", "GetCaptureUploadDataAsync", "CreatePostAsync",
        "DeleteCapture", "DeleteCapturesAsync",
    },
    LinkingService = { "OpenUrl" },
    MessageBusService = {
        "Call", "Publish", "MakeRequest", "PublishProtocolMethodRequest",
        "PublishProtocolMethodResponse", "Subscribe", "GetLast",
    },
    BrowserService = { "OpenBrowserWindow", "ExecuteJavaScript", "OpenNativeOverlay" },
    GuiService = { "OpenBrowserWindow", "OpenNativeOverlay" },
    ScriptContext = { "AddCoreScriptLocal" },
    AvatarEditorService = {
        "NoPromptApplyProfileConfiguration", "NoPromptCreateOutfit",
        "NoPromptDeleteOutfit", "NoPromptRenameOutfit", "NoPromptSaveAvatar",
        "NoPromptSaveAvatarThumbnailCustomization", "NoPromptSetFavorite",
        "NoPromptUpdateOutfit", "PerformCreateOutfitWithDescription",
        "PerformRenameOutfit", "PerformSaveAvatarWithDescription",
        "PerformUpdateOutfit", "SetAllowInventoryReadAccess",
        "PerformDeleteOutfit", "PerformSetFavorite",
    },
    Players = { "ReportAbuse", "ReportAbuseV3" },
}
local denied_by_method = {}
for class, methods in denied_by_class do
    for _, method in methods do
        local owners = denied_by_method[method]
        if owners == nil then owners = {}; denied_by_method[method] = owners end
        owners[class] = true
    end
end

local renderstep_bindings = {}
function getrendersteppedlist()
    local result = {}
    for _, entry in pairs(renderstep_bindings) do
        local bound_thread = entry.Thread
        if type(bound_thread) ~= "thread" then
            bound_thread = coroutine.create(entry.Guarded or entry.Function)
        end
        result[#result + 1] = {Name = entry.Name, Priority = entry.Priority,
            Function = entry.Function, Thread = bound_thread}
    end
    table.sort(result, function(a, b)
        if a.Priority == b.Priority then return a.Name < b.Name end
        return a.Priority < b.Priority
    end)
    return result
end

local instance_ok, instance_mt = pcall(getrawmetatable, data_model)
assert(instance_ok and type(instance_mt) == "table", "Instance metatable is unavailable")
local originals = rawget(getgenv(), "__synx_instance_metamethods")
if type(originals) ~= "table" then
    originals = {
        index = rawget(instance_mt, "__index"),
        namecall = rawget(instance_mt, "__namecall"),
        newindex = rawget(instance_mt, "__newindex"),
    }
    rawset(getgenv(), "__synx_instance_metamethods", originals)
end
local original_index = originals.index
if type(original_index) ~= "function" then original_index = rawget(instance_mt, "__index") end
local original_namecall = originals.namecall
if type(original_namecall) ~= "function" then original_namecall = rawget(instance_mt, "__namecall") end
assert(type(original_index) == "function" and type(original_namecall) == "function",
    "Instance metamethods are unavailable")

local function denied(self, method)
    local owners = denied_by_method[method]
    if owners == nil or not checkcaller() or typeof(self) ~= "Instance" then return false end
    return owners[original_index(self, "ClassName")] == true
end
local function blocked(self, method)
    error("blocked privileged service method: " .. original_index(self, "ClassName") .. "." .. method, 2)
end

local function index_guard(self, key)
    if self == data_model and is_http_get(key) then return http_get end
    if self == data_model and is_http_post(key) then return http_post end
    if denied(self, key) then blocked(self, key) end
    return original_index(self, key)
end

local function namecall_guard(self, ...)
    local method = getnamecallmethod()
    if self == data_model and is_http_get(method) then
        return http_get(self, ...)
    end
    if self == data_model and is_http_post(method) then
        return http_post(self, ...)
    end
    if typeof(self) ~= "Instance" then return original_namecall(self, ...) end
    if denied_by_method[method] ~= nil then
        if denied(self, method) then blocked(self, method) end
        return original_namecall(self, ...)
    end
    if method == "BindToRenderStep" or method == "UnbindFromRenderStep" then
        if denied(self, method) then blocked(self, method) end
        if original_index(self, "ClassName") == "RunService" then
            local arguments = table.pack(...)
            local name = arguments[1]
            local callback = nil
            if method == "BindToRenderStep" and type(arguments[2]) == "number"
                and type(arguments[3]) == "function" then
                callback = arguments[3]
                arguments[3] = function(...)
                    return xpcall(callback, report_callback_error, ...)
                end
            end
            local returns = table.pack(original_namecall(self, table.unpack(arguments, 1, arguments.n)))
            if type(name) == "string" then
                if callback ~= nil then
                    local bound_thread = coroutine.running()
                    if type(bound_thread) ~= "thread" then
                        bound_thread = coroutine.create(arguments[3])
                    end
                    renderstep_bindings[name] = {Name = name, Priority = arguments[2],
                        Function = callback, Guarded = arguments[3], Thread = bound_thread}
                elseif method == "UnbindFromRenderStep" then
                    renderstep_bindings[name] = nil
                end
            end
            return table.unpack(returns, 1, returns.n)
        end
    end
    return original_namecall(self, ...)
end

local guard_factory = rawget(getgenv(), "__synx_metamethod_guard_raw")
assert(type(guard_factory) == "function", "metamethod guard backend is unavailable")
local function guard_specials(extra)
    local seen, names = {}, {}
    local function add(name)
        if type(name) == "string" and name ~= "" and not seen[name] then
            seen[name] = true
            names[#names + 1] = name
        end
    end
    for _, name in ipairs(extra) do add(name) end
    for name in pairs(denied_by_method) do add(name) end
    table.sort(names)
    return table.concat(names, "\0")
end
local function install_guard(method_name, original, handler, specials, mode)
    assert(type(original) == "function", "Instance " .. method_name .. " metamethod is unavailable")
    local guard = guard_factory(original, handler, specials, mode)
    assert(type(guard) == "function", "could not create Instance " .. method_name .. " guard")
    local readonly = isreadonly(instance_mt)
    if readonly then setreadonly(instance_mt, false) end
    local ok, reason = pcall(rawset, instance_mt, method_name, guard)
    if readonly then setreadonly(instance_mt, true) end
    assert(ok, reason)
end
install_guard("__index", original_index, index_guard,
    guard_specials({"HttpGet", "HttpGetAsync", "HttpPost", "HttpPostAsync"}), 0)
install_guard("__namecall", original_namecall, namecall_guard,
    guard_specials({"HttpGet", "HttpGetAsync", "HttpPost", "HttpPostAsync",
        "BindToRenderStep", "UnbindFromRenderStep"}), 2)

end

-- @section runtime-wrappers
-- @wrapper callback.WRAPPER
local callback_ref = __synx_getcallback_ref
local tracked_callbacks = setmetatable({}, { __mode = "k" })
rawset(getgenv(), "__synapse_callback_tracked", tracked_callbacks)
local callback_property_names = {
    OnInvoke = true, OnClientInvoke = true, OnServerInvoke = true,
    OnClientEvent = true, OnServerEvent = true, OnClose = true,
}
local function install_instance_newindex_guard()
    local mt_ok, mt = pcall(getrawmetatable, game)
    if not mt_ok or type(mt) ~= "table" then return end
    local originals = rawget(getgenv(), "__synx_instance_metamethods")
    if type(originals) ~= "table" then
        originals = {
            index = rawget(mt, "__index"),
            namecall = rawget(mt, "__namecall"),
            newindex = rawget(mt, "__newindex"),
        }
        rawset(getgenv(), "__synx_instance_metamethods", originals)
    end
    local previous_newindex = originals.newindex
    if type(previous_newindex) ~= "function" then return end
    local function newindex_handler(self, key, value)
        local result = previous_newindex(self, key, value)
        if type(key) == "string" and callback_property_names[key] then
            if type(value) == "function" then
                local entries = tracked_callbacks[self]
                if entries == nil then
                    entries = {}
                    tracked_callbacks[self] = entries
                end
                entries[key] = value
            else
                local entries = tracked_callbacks[self]
                if entries ~= nil then entries[key] = nil end
            end
        end
        return result
    end
    local factory = rawget(getgenv(), "__synx_metamethod_guard_raw")
    if type(factory) ~= "function" then return end
    local names = {}
    for name in pairs(callback_property_names) do names[#names + 1] = name end
    table.sort(names)
    local guard = factory(previous_newindex, newindex_handler, table.concat(names, "\0"), 1)
    if type(guard) ~= "function" then return end
    local readonly = isreadonly(mt)
    if readonly then setreadonly(mt, false) end
    local ok = pcall(rawset, mt, "__newindex", guard)
    if readonly then setreadonly(mt, true) end
    if not ok then rawset(mt, "__newindex", previous_newindex) end
end
install_instance_newindex_guard()
local function callback_name_known(instance, property)
    local class = instance.ClassName
    if class == "BindableFunction" then return property == "OnInvoke" end
    if class == "RemoteFunction" then
        return property == "OnClientInvoke" or property == "OnServerInvoke"
    end
    if class == "RemoteEvent" then
        return property == "OnClientEvent" or property == "OnServerEvent"
    end
    if class == "DataModel" then return property == "OnClose" end
    return false
end
function getcallbackvalue(instance, property)
    assert(typeof(instance) == "Instance" and type(property) == "string",
        "getcallbackvalue expects an Instance and property name")
    if not callback_name_known(instance, property) then
        error("getcallbackvalue: property is not a callback", 2)
    end
    local entries = tracked_callbacks[instance]
    if entries ~= nil and type(entries[property]) == "function" then
        return entries[property]
    end
    local reference = callback_ref(instance, property)
    if reference == nil then return nil end
    local callback = getreg()[reference]
    if typeof(callback) == "function" then return callback end
    return nil
end

-- @wrapper click.WRAPPER
local fire_raw = __synx_fireclickdetector_raw
function fireclickdetector(detector, distance, event)
    local ok, reason = fire_raw(detector, distance, event)
    assert(ok, reason or "fireclickdetector failed")
end

-- @wrapper console.WRAPPER
local create = __synx_console_create
local destroy = __synx_console_destroy
local clear = __synx_console_clear
local print_text = __synx_console_print
local set_title = __synx_console_title
local poll = __synx_console_poll
local report_output = __synx_console_output_raw
assert(type(report_output) == "function", "console output backend is unavailable")
local check_caller = checkcaller
local console_enabled_raw = __synx_console_enabled_raw
local originals = { print = print, warn = warn }
rawset(getgenv(), "__synx_console_originals", originals)
local function forward_original(name, ...)
    local callback = originals[name]
    if type(callback) == "function" then return callback(...) end
end

local function checked(operation, ...)
    local ok, reason = operation(...)
    assert(ok, reason or "Windows console operation failed")
end

local function format_values(...)
    local count = select("#", ...)
    if count == 0 then return "" end
    local values = {}
    for index = 1, count do
        local ok, text = pcall(tostring, select(index, ...))
        values[index] = ok and text or "<unprintable>"
    end
    return table.concat(values, "\t")
end

-- Game scripts share the hooked print/warn closures, so only executor-owned
-- threads feed the Synapse X console; game output stays in Roblox's console.
local function from_executor_thread()
    if type(check_caller) ~= "function" then return true end
    local ok, value = pcall(check_caller)
    return ok and value == true
end
local function console_enabled()
    if type(console_enabled_raw) ~= "function" then return true end
    local ok, value = pcall(console_enabled_raw)
    return not ok or value ~= false
end
-- @error-reporting start
-- One error path for executor callbacks. The native ring always gets the
-- record so the UI can persist it to errors.log even with its console off;
-- when the UI console is off the same error is forwarded to Roblox's console
-- exactly once. A failed ring write falls back to the UI console stream.
local error_titles = {
    syntax = "Syntax Error", runtime = "Runtime Error", timeout = "Execution Timed Out",
    environment = "Executor Environment Error", internal = "Internal Executor Error",
}
local function report_script_error(kind, source, message, trace)
    kind = tostring(kind or "runtime")
    source = tostring(source or "Synapse X User Script")
    message = tostring(message or "unknown error")
    trace = tostring(trace or message)
    local env = getgenv()
    local title = error_titles[string.lower(kind)] or "Runtime Error"
    local banner = "[Synapse X] " .. title .. "\n" .. trace
    local recorded = false
    local reporter = rawget(env, "__synx_report_script_error_raw")
    if type(reporter) == "function" then
        local ok, accepted = pcall(reporter, kind, source, message, trace)
        recorded = ok and accepted ~= nil and accepted ~= false
    end
    local enabled = rawget(env, "__synx_console_enabled_raw")
    local console_on = true
    if type(enabled) == "function" then
        local ok_on, on = pcall(enabled)
        if ok_on and on == false then console_on = false end
    end
    if not recorded and console_on then
        local output = rawget(env, "__synx_console_output_raw")
        if type(output) == "function" then
            local ok, accepted = pcall(output, 1, banner)
            recorded = ok and accepted ~= false
        end
    end
    if not console_on or not recorded then
        local originals = rawget(env, "__synx_console_originals")
        local forward = type(originals) == "table" and originals.warn or nil
        if type(forward) == "function" then
            pcall(forward, banner)
        end
    end
    return recorded
end
rawset(getgenv(), "__synx_report_error_raw", report_script_error)
-- @error-reporting end
local function report(level, text)
    if type(report_output) ~= "function" then return end
    if not from_executor_thread() or not console_enabled() then return end
    pcall(report_output, level, text)
end

function rconsolecreate() checked(create) end
function rconsoledestroy() checked(destroy) end
function rconsoleclear() checked(clear) end
function rconsoleprint(...)
    local text = format_values(...)
    report(0, text)
    checked(print_text, text)
end
function rconsolesettitle(title) checked(set_title, tostring(title)) end
function rconsoleinfo(...)
    local text = format_values(...)
    report(0, text)
    checked(print_text, text)
end
function rconsolewarn(...)
    local text = format_values(...)
    report(1, text)
    checked(print_text, text)
end
function rconsoleerr(...)
    local text = format_values(...)
    report(2, text)
    checked(print_text, text)
end
function print(...)
    local text = format_values(...)
    report(0, text)
    return forward_original("print", ...)
end
function warn(...)
    local text = format_values(...)
    report(1, text)
    return forward_original("warn", ...)
end
function rconsoleinput()
    while true do
        local line, reason = poll()
        assert(reason == nil, reason)
        if line ~= nil then return line end
        task.wait()
    end
end
rconsolename = rconsolesettitle
consolecreate = rconsolecreate
consoledestroy = rconsoledestroy
consoleclear = rconsoleclear
consoleprint = rconsoleprint
consolesettitle = rconsolesettitle
consoleinput = rconsoleinput
consoleinfo = rconsoleinfo
consolewarn = rconsolewarn
consoleerr = rconsoleerr
consoleerror = rconsoleerr
consolesinfo = rconsoleinfo
rconsole_info = rconsoleinfo
rconsole_warn = rconsolewarn
rconsole_err = rconsoleerr
rconsole_error = rconsoleerr
rconsoleerror = rconsoleerr

-- @wrapper crypto.WRAPPER
crypt = crypt or {}
local encode, decode = crypt.base64encode, crypt.base64decode
local function hex_encode_bytes(value) return __synx_hex_encode(value) end
local function raw_random(size)
    return assert(__synx_random_bytes(size))
end
local function hmac_raw_algorithm(key, text, algorithm)
    assert(type(key) == "string" and type(text) == "string", "hmac expects strings")
    local name = string.lower(string.gsub(tostring(algorithm or "sha256"), "_", "-"))
    local digest, reason = __synx_hmac(key, text, name)
    if digest == nil then error(reason or "hmac failed", 2) end
    return digest
end
local function hmac_raw_sha256(key, text)
    return hmac_raw_algorithm(key, text, "sha256")
end
local function u64_bytes(value)
    local bytes = {}
    for index = 8, 1, -1 do
        local byte = value % 256
        bytes[index] = string.char(byte)
        value = math.floor(value / 256)
    end
    return table.concat(bytes)
end

function crypt.generatebytes(size) return encode(raw_random(size)) end
function crypt.generatekey() return encode(raw_random(32)) end
function crypt.hash(data, algorithm) return assert(__synx_hash(data, algorithm or "sha384")) end
function crypt.hmac(key, text, algorithm)
    assert(type(key) == "string" and type(text) == "string", "crypt.hmac expects key and text")
    return encode(hmac_raw_algorithm(key, text, algorithm or "sha256"))
end
function crypt.random(size)
    assert(type(size) == "number" and size == math.floor(size) and size >= 0 and
        size <= 1024, "crypt.random size must be an integer from 0 to 1024")
    return raw_random(size)
end
function crypt.encrypt(data, key, iv, mode)
    local selected = mode == nil and "CBC" or string.upper(tostring(mode))
    assert(selected == "CBC" or selected == "CTR", "unsupported encryption mode")
    local rawiv = iv and decode(iv) or raw_random(16)
    rawiv = string.sub(rawiv, 1, 16)
    local encrypted
    if selected == "CTR" then
        encrypted = assert(__synx_aes_ctr(data, decode(key), rawiv))
    else
        encrypted = assert(__synx_aes_encrypt(data, decode(key), rawiv))
    end
    return encode(encrypted), encode(rawiv)
end
function crypt.decrypt(data, key, iv, mode)
    local selected = mode == nil and "CBC" or string.upper(tostring(mode))
    assert(selected == "CBC" or selected == "CTR", "unsupported encryption mode")
    if selected == "CTR" then
        return assert(__synx_aes_ctr(decode(data), decode(key), string.sub(decode(iv), 1, 16)))
    end
    return assert(__synx_aes_decrypt(decode(data), decode(key), string.sub(decode(iv), 1, 16)))
end

local CUSTOM_CIPHERS = {
    ["aes-cbc"] = true, ["aes-cfb"] = true, ["aes-ctr"] = true, ["aes-ofb"] = true,
    ["aes-gcm"] = true, ["aes-eax"] = true,
    ["bf-cbc"] = true, ["blowfish-cbc"] = true, ["bf-cfb"] = true, ["blowfish-cfb"] = true,
    ["bf-ofb"] = true, ["blowfish-ofb"] = true,
}
local function custom_cipher(cipher)
    assert(type(cipher) == "string", "custom cipher name must be a string")
    local normalized = string.lower(string.gsub(cipher, "_", "-"))
    assert(CUSTOM_CIPHERS[normalized], "unsupported encryption cipher: " .. normalized)
    return normalized
end
local custom = {}
function custom.hash(algorithm, data)
    assert(type(algorithm) == "string" and type(data) == "string",
        "custom.hash expects an algorithm and data")
    local digest, reason = __synx_custom_hash_raw(algorithm, data)
    if digest == nil then error(reason or "custom.hash failed", 2) end
    return digest
end
function custom.hmac(algorithm, data, key)
    assert(type(algorithm) == "string" and type(data) == "string" and type(key) == "string",
        "custom.hmac expects an algorithm, data and key")
    return encode(hmac_raw_algorithm(key, data, algorithm))
end
function custom.encrypt(cipher, data, key, iv)
    local normalized = custom_cipher(cipher)
    assert(type(data) == "string" and type(key) == "string" and type(iv) == "string",
        "custom.encrypt expects data, key and IV strings")
    local payload, reason = __synx_custom_encrypt_raw(normalized, data, key, iv)
    if payload == nil then error(reason or "custom.encrypt failed", 2) end
    return encode(payload)
end
function custom.decrypt(cipher, data, key, iv)
    local normalized = custom_cipher(cipher)
    assert(type(data) == "string" and type(key) == "string" and type(iv) == "string",
        "custom.decrypt expects data, key and IV strings")
    local plaintext, reason = __synx_custom_decrypt_raw(normalized, decode(data), key, iv)
    if plaintext == nil then error(reason or "custom.decrypt failed", 2) end
    return plaintext
end
crypt.custom = custom

local base64_namespace = { encode = encode, decode = decode }
local hex_namespace = {}
function hex_namespace.encode(data)
    assert(type(data) == "string", "hex.encode expects a string")
    return hex_encode_bytes(data)
end
function hex_namespace.decode(data)
    assert(type(data) == "string", "hex.decode expects a string")
    local decoded, reason = __synx_hex_decode(data)
    if decoded == nil then error(reason or "invalid hexadecimal input", 2) end
    return decoded
end
local url_namespace = {}
function url_namespace.encode(data)
    assert(type(data) == "string", "url.encode expects a string")
    return __synx_url_encode(data)
end
function url_namespace.decode(data)
    assert(type(data) == "string", "url.decode expects a string")
    return __synx_url_decode(data)
end
local lz4_namespace = {
    compress = function(data)
        assert(type(data) == "string", "lz4.compress expects a string")
        return lz4compress(data)
    end,
    decompress = function(data, size)
        assert(type(data) == "string", "lz4.decompress expects a string")
        return lz4decompress(data, size)
    end,
}
local zstd_namespace = {
    compress = function(data, level)
        assert(type(zstdcompress) == "function", "zstd is unavailable")
        return zstdcompress(data, level)
    end,
    decompress = function(data)
        assert(type(zstddecompress) == "function", "zstd is unavailable")
        return zstddecompress(data)
    end,
}

local v3crypt = {}
v3crypt.generatebytes = crypt.generatebytes
v3crypt.generatekey = crypt.generatekey
v3crypt.base64encode = encode
v3crypt.base64decode = decode
v3crypt.base64_encode = encode
v3crypt.base64_decode = decode
v3crypt.base64 = base64_namespace
v3crypt.hex = hex_namespace
v3crypt.url = url_namespace
v3crypt.lz4 = lz4_namespace
v3crypt.zstd = zstd_namespace
v3crypt.custom = custom
function v3crypt.random(size) return crypt.random(size) end
function v3crypt.encrypt(data, key, additional_data)
    assert(type(data) == "string" and type(key) == "string",
        "syn.crypt.encrypt expects data and key strings")
    assert(additional_data == nil or type(additional_data) == "string",
        "syn.crypt.encrypt additional data must be a string")
    local result, reason = __synx_v3crypt_encrypt_raw(data, key, additional_data)
    if result == nil then error(reason or "syn.crypt.encrypt failed", 2) end
    return result
end
function v3crypt.decrypt(ciphertext, key, additional_data)
    assert(type(ciphertext) == "string" and type(key) == "string",
        "syn.crypt.decrypt expects ciphertext and key strings")
    assert(additional_data == nil or type(additional_data) == "string",
        "syn.crypt.decrypt additional data must be a string")
    local result, reason = __synx_v3crypt_decrypt_raw(ciphertext, key, additional_data)
    if result == nil then error(reason or "syn.crypt.decrypt failed", 2) end
    return result
end
function v3crypt.hash(data, key)
    assert(type(data) == "string", "syn.crypt.hash expects data")
    assert(key == nil or (type(key) == "string" and #key <= 64), "syn.crypt.hash key is invalid")
    return assert(__synx_blake2b_raw(data, key or "", 32))
end
function v3crypt.hmac(data, key)
    assert(type(data) == "string" and type(key) == "string", "syn.crypt.hmac expects data and key")
    return hmac_raw_sha256(key, data)
end

local derive_expand, derive_key, derive_password
derive_expand = function(master, message, length)
    local output, reason = __synx_derive_expand_raw(master, message, length)
    if output == nil then error(reason or "derive failed", 2) end
    return output
end
derive_key = function(length, key, third, fourth)
    assert(type(length) == "number" and length == math.floor(length) and length >= 1 and length <= 1024,
        "syn.crypt.derive.key length must be an integer from 1 to 1024")
    assert(type(key) == "string", "syn.crypt.derive.key expects a key string")
    local message
    if fourth ~= nil then
        assert(type(third) == "number" and third == math.floor(third) and third >= 0 and third <= 2 ^ 52,
            "syn.crypt.derive.key sub_key_id must be an integer from 0 to 2^52")
        assert(type(fourth) == "string" and #fourth == 8,
            "syn.crypt.derive.key context must be an 8-byte string")
        message = fourth .. u64_bytes(third)
    else
        assert(type(third) == "string", "syn.crypt.derive.key expects a sub_key_id/context or id")
        message = "id\0" .. third
    end
    return derive_expand(key, message, length)
end
local function password_mode(value)
    if type(value) == "string" then return string.lower(value) end
    if type(value) == "number" then
        if value == 0 then return "interactive" end
        if value == 1 then return "moderate" end
        if value == 2 then return "sensitive" end
    end
    local ok, name = pcall(function() return value.Name end)
    if ok and type(name) == "string" then return string.lower(name) end
    return nil
end
derive_password = function(length, password, salt, mode_or_ops, mem_limit)
    assert(type(length) == "number" and length == math.floor(length) and length >= 1 and length <= 1024,
        "syn.crypt.derive.password length must be an integer from 1 to 1024")
    assert(type(password) == "string" and type(salt) == "string" and #salt == 16,
        "syn.crypt.derive.password expects a password and 16-byte salt")
    local iterations
    if mem_limit ~= nil then
        assert(type(mode_or_ops) == "number" and mode_or_ops == math.floor(mode_or_ops)
            and mode_or_ops >= 1 and mode_or_ops <= 2000000,
            "syn.crypt.derive.password ops_limit is invalid")
        assert(type(mem_limit) == "number" and mem_limit >= 0, "syn.crypt.derive.password mem_limit is invalid")
        iterations = mode_or_ops
    else
        local name = password_mode(mode_or_ops)
        if name == "interactive" then iterations = 10000
        elseif name == "moderate" then iterations = 100000
        elseif name == "sensitive" then iterations = 300000
        else error("syn.crypt.derive.password mode is invalid", 2) end
    end
    if type(task) == "table" and type(task.wait) == "function" and coroutine.isyieldable() then
        pcall(task.wait)
    end
    return assert(__synx_crypto_pbkdf2_raw(password, salt, iterations, length))
end
local derive = {}
function derive.key(length, key, third, fourth) return derive_key(length, key, third, fourth) end
function derive.password(length, password, salt, mode_or_ops, mem_limit)
    return derive_password(length, password, salt, mode_or_ops, mem_limit)
end
setmetatable(derive, { __call = function(_, value, length)
    assert(type(value) == "string" and type(length) == "number",
        "syn.crypt.derive expects a value and length")
    return derive_key(length, value, "legacy")
end })
v3crypt.derive = derive

local function user_mode(value)
    if type(value) == "string" then
        local normalized = string.lower(string.gsub(value, "[_%-%s]", ""))
        if normalized == "synaccount" then return 0 end
        if normalized == "windowsaccount" then return 1 end
        if normalized == "windowsmachine" then return 2 end
    elseif type(value) == "number" and value == math.floor(value) and value >= 0 and value <= 2 then
        return value
    else
        local ok, name = pcall(function() return value.Name end)
        if ok and name ~= nil then return user_mode(name) end
        local ok_value, raw = pcall(function() return value.Value end)
        if ok_value and type(raw) == "number" then return user_mode(raw) end
    end
    error("invalid UserEncryptionMode", 3)
end
local user = {}
local function user_hwid(mode_code)
    if mode_code ~= 2 then return "" end
    local ok, value = pcall(gethwid)
    if ok and type(value) == "string" then return value end
    return ""
end
function user.encrypt(data, mode, key)
    assert(type(data) == "string", "syn.crypt.user.encrypt expects data")
    assert(key == nil or type(key) == "string", "syn.crypt.user.encrypt key must be a string")
    local mode_code = user_mode(mode)
    local envelope, reason = __synx_user_encrypt_raw(data, mode_code, key, user_hwid(mode_code))
    if envelope == nil then error(reason or "syn.crypt.user.encrypt failed", 2) end
    return envelope
end
function user.decrypt(ciphertext, key)
    assert(type(ciphertext) == "string" and #ciphertext >= 2,
        "syn.crypt.user.decrypt expects ciphertext")
    assert(key == nil or type(key) == "string", "syn.crypt.user.decrypt key must be a string")
    local mode_code = string.byte(ciphertext, 1)
    if mode_code > 2 then error("syn.crypt.user.decrypt failed: ciphertext is invalid", 2) end
    local plaintext, reason = __synx_user_decrypt_raw(ciphertext, key, user_hwid(mode_code))
    if plaintext == nil then error(reason or "syn.crypt.user.decrypt failed: authentication failed", 2) end
    return plaintext
end
function user.sign(data)
    assert(type(data) == "string", "syn.crypt.user.sign expects data")
    local signature, reason = __synx_user_sign_raw(data)
    if signature == nil then error(reason or "syn.crypt.user.sign failed", 2) end
    return signature
end
function user.verify(data, signature)
    if type(data) ~= "string" or type(signature) ~= "string" then return false end
    return __synx_user_verify_raw(data, signature) == true
end
local user_prompt = {}
local function prompt_yield()
    if type(task) == "table" and type(task.wait) == "function" and coroutine.isyieldable() then
        pcall(task.wait)
    end
end
function user_prompt.encrypt(...) prompt_yield(); return user.encrypt(...) end
function user_prompt.decrypt(...) prompt_yield(); return user.decrypt(...) end
function user_prompt.sign(...) prompt_yield(); return user.sign(...) end
function user_prompt.verify(...) return user.verify(...) end
user.prompt = user_prompt
v3crypt.user = user

local SEAL_PUBLIC_PREFIX = "SYNSL-PUB1:"
local SEAL_SECRET_PREFIX = "SYNSL-SEC1:"
local SIGN_PUBLIC_PREFIX = "SYNSG-PUB1:"
local SIGN_SECRET_PREFIX = "SYNSG-SEC1:"
local seal = {}
function seal.keygen()
    local public_key, secret_key = __synx_crypto_seal_keygen_raw()
    assert(type(public_key) == "string" and type(secret_key) == "string", "seal.keygen failed")
    return SEAL_PUBLIC_PREFIX .. public_key, SEAL_SECRET_PREFIX .. secret_key
end
function seal.derive(key)
    assert(type(key) == "string", "seal.derive expects a key")
    return key, key
end
function seal.encrypt(data, public_key)
    assert(type(data) == "string" and type(public_key) == "string", "seal.encrypt expects data and a public key")
    local sealed, reason = __synx_seal_encrypt_raw(data, public_key)
    if sealed == nil then error(reason or "seal.encrypt failed", 2) end
    return sealed
end
function seal.decrypt(data, public_key, secret_key)
    assert(type(data) == "string" and type(public_key) == "string" and type(secret_key) == "string",
        "seal.decrypt expects ciphertext, a public key and a secret key")
    local plaintext, reason = __synx_seal_decrypt_raw(data, public_key, secret_key)
    if plaintext == nil then error(reason or "seal.decrypt failed", 2) end
    return plaintext
end
v3crypt.seal = seal

local detached = {}
local sign = {}
function sign.keygen()
    local public_key, secret_key = __synx_crypto_sign_keygen_raw()
    assert(type(public_key) == "string" and type(secret_key) == "string", "sign.keygen failed")
    return SIGN_PUBLIC_PREFIX .. public_key, SIGN_SECRET_PREFIX .. secret_key
end
function sign.derive(key)
    assert(type(key) == "string", "sign.derive expects a key")
    return key, key
end
function detached.create(data, secret_key)
    assert(type(data) == "string" and type(secret_key) == "string",
        "sign.detached.create expects data and a secret key")
    local signature, reason = __synx_sign_detached_create_raw(data, secret_key)
    if signature == nil then error(reason or "sign.detached.create failed", 2) end
    return signature
end
function detached.verify(data, signature, public_key)
    if type(data) ~= "string" or type(signature) ~= "string" or type(public_key) ~= "string" then
        return false
    end
    return __synx_sign_detached_verify_raw(data, signature, public_key) == true
end
function sign.create(data, secret_key)
    assert(type(data) == "string" and type(secret_key) == "string",
        "sign.create expects data and a secret key")
    local signed, reason = __synx_sign_create_raw(data, secret_key)
    if signed == nil then error(reason or "sign.create failed", 2) end
    return signed
end
function sign.open(data, public_key)
    assert(type(data) == "string" and type(public_key) == "string",
        "sign.open expects signed data and a public key")
    local message, reason = __synx_sign_open_raw(data, public_key)
    if message == nil then error(reason or "sign.open failed", 2) end
    return message
end
sign.detached = detached
v3crypt.sign = sign

local syn_table = rawget(getgenv(), "syn")
if type(syn_table) == "table" then
    syn_table.crypt = v3crypt
    syn_table.crypto = v3crypt
end
rawset(getgenv(), "__synx_v3_crypt", v3crypt)

-- @wrapper debug.WRAPPER
local builtin = debug
-- Luraph fingerprints the debug library's own keys; an __index proxy hides the
-- native functions from pairs/rawget and trips its anti-tamper loop.
local extended = {}
for key, value in pairs(builtin) do
    extended[key] = value
end
local function_names = setmetatable({}, { __mode = "k" })
local function_sources = setmetatable({}, { __mode = "k" })
local function_lines = setmetatable({}, { __mode = "k" })
local hidden_functions = setmetatable({}, { __mode = "k" })
local proxy_environment = getgenv()
local proto_proxies = rawget(proxy_environment, "__synapse_proto_proxies")
if type(proto_proxies) ~= "table" then
    proto_proxies = setmetatable({}, { __mode = "k" })
    rawset(proxy_environment, "__synapse_proto_proxies", proto_proxies)
end
local function proto_entry(value)
    if type(value) ~= "userdata" then return nil end
    local entry = rawget(proto_proxies, value)
    return type(entry) == "table" and entry or nil
end
local builtin_info = builtin.info
local builtin_error = error
local builtin_traceback = builtin.traceback
local original_aliases = rawget(getgenv(), "__synx_original_aliases")
if type(original_aliases) ~= "table" then
    original_aliases = setmetatable({}, { __mode = "k" })
end
local trampoline_shared = rawget(getgenv(), "__synx_trampoline_shared")
if type(trampoline_shared) ~= "table" then
    trampoline_shared = {}
    rawset(getgenv(), "__synx_trampoline_shared", trampoline_shared)
end
local bind_getfenv_trampoline = rawget(getgenv(), "__synx_bind_getfenv_trampoline_raw")
if type(bind_getfenv_trampoline) == "function" then
    bind_getfenv_trampoline(trampoline_shared)
end
local raw_coroutine_running = coroutine.running
if type(trampoline_shared.threads) ~= "table" then
    trampoline_shared.threads = setmetatable({}, { __mode = "k" })
end
if type(trampoline_shared.active_for_thread) ~= "function" then
    trampoline_shared.active_for_thread = function()
        local thread = raw_coroutine_running()
        if thread ~= nil then return rawget(trampoline_shared.threads, thread) end
        return rawget(trampoline_shared, "active")
    end
end
local current_trampoline_active = trampoline_shared.active_for_thread
local native_iscclosure = iscclosure
local native_getfenv = rawget(getgenv(), "__synx_getfenv_raw")
if type(native_getfenv) ~= "function" then native_getfenv = getfenv end
local MAX_DEBUG_LEVEL = 1000000

local function resolve_function(fn)
    if type(fn) == "function" then
        local mapped = original_aliases[fn]
        if mapped ~= nil then return mapped end
    end
    return fn
end
local function is_hidden_function(fn)
    return fn ~= nil and (hidden_functions[fn] or hidden_functions[resolve_function(fn)])
end
local function numeric_argument(value)
    if type(value) == "number" then return value end
    if type(value) == "string" then return tonumber(value) end
    return nil
end
local function integer_argument(value)
    if value ~= value then return -2147483648 end
    if value >= 2147483648 or value < -2147483648 then return -2147483648 end
    if value >= 0 then return math.floor(value) end
    return math.ceil(value)
end
local function raise_argument_error(message)
    builtin_error(message, 4)
end
local function validate_info_options(options, arg_index, supplied)
    if options == nil then
        if supplied then
            return nil, "invalid argument #" .. arg_index .. " to 'info' (string expected, got nil)"
        end
        return nil, "missing argument #" .. arg_index .. " to 'info' (string expected)"
    end
    local kind = type(options)
    if kind == "number" then
        options = tostring(options)
    elseif kind ~= "string" then
        return nil, "invalid argument #" .. arg_index .. " to 'info' (string expected, got " .. kind .. ")"
    end
    local seen = {}
    for index = 1, #options do
        local code = string.byte(options, index)
        if code >= 97 and code <= 122 then
            if seen[code] then
                return nil, "invalid argument #" .. arg_index .. " to 'info' (duplicate option)"
            end
            seen[code] = true
        end
        if code ~= 115 and code ~= 108 and code ~= 110 and code ~= 102 and code ~= 97 then
            return nil, "invalid argument #" .. arg_index .. " to 'info' (invalid option)"
        end
    end
    return options
end
local function remap_info_results(packed, options, name_override, source_override, line_override, func_override)
    if packed.n == 0 then return end
    local position = 1
    for index = 1, #options do
        local code = string.byte(options, index)
        if code == 102 and position <= packed.n then
            packed[position] = func_override or resolve_function(packed[position])
        elseif code == 110 and position <= packed.n and name_override ~= nil then
            packed[position] = name_override
        elseif code == 115 and position <= packed.n and source_override ~= nil then
            packed[position] = source_override
        elseif code == 108 and position <= packed.n and line_override ~= nil then
            packed[position] = line_override
        end
        if code == 97 then position += 2 else position += 1 end
    end
    return table.unpack(packed, 1, packed.n)
end
local function fake_entry_info(entry, options)
    local target = type(entry.func) == "function" and entry.func or nil
    local base_name, base_source, base_arity, base_variadic
    if target ~= nil then
        base_name = builtin_info(target, "n")
        base_source = builtin_info(target, "s")
        base_arity, base_variadic = builtin_info(target, "a")
    end
    local results = {}
    for index = 1, #options do
        local code = string.byte(options, index)
        if code == 110 then
            if target ~= nil then
                results[#results + 1] = base_name or ""
            elseif type(entry.name) == "string" then
                results[#results + 1] = entry.name
            else
                results[#results + 1] = ""
            end
        elseif code == 108 then
            results[#results + 1] = type(entry.currentline) == "number" and entry.currentline or -1
        elseif code == 102 then
            results[#results + 1] = target
        elseif code == 115 then
            if target ~= nil then
                results[#results + 1] = base_source or "[C]"
            elseif type(entry.source) == "string" then
                results[#results + 1] = entry.source
            else
                results[#results + 1] = "[C]"
            end
        elseif code == 97 then
            local arity, variadic
            if target ~= nil then
                arity, variadic = base_arity or 0, base_variadic == true
            else
                arity = type(entry.numparams) == "number" and entry.numparams or 0
                variadic = type(entry.is_vararg) == "boolean" and entry.is_vararg or false
            end
            results[#results + 1] = arity
            results[#results + 1] = variadic
        end
    end
    return table.unpack(results, 1, #results)
end
local function getinfo_from_fake_entry(entry)
    local target = type(entry.func) == "function" and entry.func or nil
    local base_source, base_line, base_name
    if target ~= nil then base_source, base_line, base_name = builtin_info(target, "sln") end
    local source
    local name
    if target ~= nil then
        source = base_source or "[C]"
        name = base_name or ""
    else
        source = type(entry.source) == "string" and entry.source or "[C]"
        name = type(entry.name) == "string" and entry.name or ""
    end
    local currentline = type(entry.currentline) == "number" and entry.currentline or -1
    local arity, variadic = 0, false
    if target ~= nil then
        arity, variadic = builtin_info(target, "a")
        arity, variadic = arity or 0, variadic == true
    else
        arity = type(entry.numparams) == "number" and entry.numparams or 0
        variadic = type(entry.is_vararg) == "boolean" and entry.is_vararg or false
    end
    local defined_line = target ~= nil and builtin_info(target, "l") or -1
    local is_c = target ~= nil and native_iscclosure(target) or false
    return {
        source = source,
        short_src = source,
        what = is_c and "C" or "Lua",
        currentline = currentline,
        linedefined = is_c and -1 or (defined_line or -1),
        lastlinedefined = -1,
        name = name,
        namewhat = "",
        func = target or entry.func,
        nups = target ~= nil and (__synx_debug_nups(target) or 0) or 0,
        nparams = arity,
        numparams = arity,
        isvararg = variadic,
        is_vararg = variadic and 1 or 0,
    }
end

local raw_newcclosure_native = rawget(getgenv(), "__synx_newcclosure_raw") or newcclosure
local marked_new_cclosures = setmetatable({}, { __mode = "k" })
function isnewcclosure(value)
    return type(value) == "function" and marked_new_cclosures[value] == true
end
function newcclosure(callback, name)
    local result
    if type(name) == "string" then
        result = raw_newcclosure_native(callback, name)
    else
        result = raw_newcclosure_native(callback)
    end
    if type(result) == "function" then marked_new_cclosures[result] = true end
    return result
end
is_new_cclosure = isnewcclosure

function extended.setinfo(fn, info)
    assert(type(fn) == "function", "debug.setinfo expects a function")
    assert(type(info) == "table", "debug.setinfo expects an info table")
    if info.name == nil then
        function_names[fn] = nil
    else
        assert(type(info.name) == "string", "debug.setinfo name must be a string")
        function_names[fn] = info.name
    end
    if info.source ~= nil then
        assert(type(info.source) == "string", "debug.setinfo source must be a string")
        function_sources[fn] = info.source
    elseif info.short_src ~= nil then
        assert(type(info.short_src) == "string", "debug.setinfo short_src must be a string")
        function_sources[fn] = info.short_src
    end
    if info.line ~= nil then
        assert(type(info.line) == "number", "debug.setinfo line must be a number")
        function_lines[fn] = info.line
    elseif info.linedefined ~= nil then
        assert(type(info.linedefined) == "number", "debug.setinfo linedefined must be a number")
        function_lines[fn] = info.linedefined
    end
end
extended.set_info = extended.setinfo
setinfo = extended.setinfo
set_info = extended.set_info

local function info_impl(...)
    local argument_count = select("#", ...)
    local first, second, third = ...
    if type(first) == "thread" then
        local level_value = numeric_argument(second)
        if level_value == nil then
            raise_argument_error("invalid argument #2 to 'info' (function or level expected)")
        end
        local level = integer_argument(level_value)
        if level < 0 then
            raise_argument_error("invalid argument #2 to 'info' (level can't be negative)")
        end
        local options, option_error = validate_info_options(third, 3, argument_count >= 3)
        if options == nil then raise_argument_error(option_error) end
        if level > MAX_DEBUG_LEVEL then return end
        return remap_info_results(table.pack(builtin_info(first, level, options)), options, nil)
    end
    local proxy = proto_entry(first)
    if type(first) == "function" or proxy ~= nil then
        local actual = proxy and proxy.source or first
        local options, option_error = validate_info_options(second, 2, argument_count >= 2)
        if options == nil then raise_argument_error(option_error) end
        local override = function_names[actual]
        if proxy ~= nil and type(proxy.name) == "string" then override = proxy.name end
        return remap_info_results(table.pack(builtin_info(actual, options)), options, override,
            function_sources[actual], function_lines[actual], proxy and first or nil)
    end
    local level_value = numeric_argument(first)
    if level_value == nil then
        raise_argument_error("invalid argument #1 to 'info' (function or level expected)")
    end
    local level = integer_argument(level_value)
    if level < 0 then
        raise_argument_error("invalid argument #1 to 'info' (level can't be negative)")
    end
    local options, option_error = validate_info_options(second, 2, argument_count >= 2)
    if options == nil then raise_argument_error(option_error) end
    if level > MAX_DEBUG_LEVEL then return end
    local active = current_trampoline_active()
    if active ~= nil and builtin_info(3, "f") == active.target then
        if level == 1 and active.line ~= nil then
            return fake_entry_info({ func = active.target, currentline = active.line }, options)
        end
        if level >= 2 then
            local entry = active.callstack[level - 1]
            if type(entry) ~= "table" then return end
            return fake_entry_info(entry, options)
        end
    end
    local raw = level + 2
    if level > 0 then
        while raw <= MAX_DEBUG_LEVEL + 3 do
            local fn = builtin_info(raw, "f")
            if fn == nil then break end
            if not is_hidden_function(fn) then break end
            raw += 1
        end
    end
    return remap_info_results(table.pack(builtin_info(raw, options)), options, nil)
end

local function getinfo_impl(first, second, third)
    local thread = nil
    local target = first
    local arg_base = 0
    local proxy_func = proto_entry(first) and first or nil
    if proxy_func ~= nil then target = proto_entry(first).source end
    if type(first) == "thread" then
        thread = first
        target = second
        arg_base = 1
        proxy_func = proto_entry(second) and second or nil
        if proxy_func ~= nil then target = proto_entry(second).source end
    end
    local active = current_trampoline_active()
    local active_frame = active ~= nil and thread == nil and builtin_info(3, "f") == active.target
    local spoof_current_line = nil
    local fn
    local is_frame = false
    local frame_raw = nil
    local frame_thread = nil
    local frame_level = nil
    if type(target) == "function" then
        fn = target
    else
        local level_value = numeric_argument(target)
        if level_value == nil then
            raise_argument_error("invalid argument #" .. (arg_base + 1) .. " to 'getinfo' (function or level expected)")
        end
        local level = integer_argument(level_value)
        if level < 0 or level > MAX_DEBUG_LEVEL then return nil end
        is_frame = true
        if active_frame then
            if level >= 2 then
                local entry = active.callstack[level - 1]
                if type(entry) ~= "table" then return nil end
                return getinfo_from_fake_entry(entry)
            end
            if level == 1 and active.line ~= nil then spoof_current_line = active.line end
        end
        if thread ~= nil then
            frame_thread = thread
            frame_level = level
            local candidate = builtin_info(thread, frame_level, "f")
            while candidate ~= nil and is_hidden_function(candidate) do
                frame_level += 1
                if frame_level > MAX_DEBUG_LEVEL then return nil end
                candidate = builtin_info(thread, frame_level, "f")
            end
            if candidate == nil then return nil end
            fn = candidate
        else
            frame_raw = level + 2
            local candidate = builtin_info(frame_raw, "f")
            while candidate ~= nil and is_hidden_function(candidate) do
                frame_raw += 1
                if frame_raw > MAX_DEBUG_LEVEL + 3 then return nil end
                candidate = builtin_info(frame_raw, "f")
            end
            if candidate == nil then return nil end
            fn = candidate
        end
    end
    local short_src, active_or_defined_line, frame_name
    if is_frame then
        if frame_thread ~= nil then
            short_src, active_or_defined_line, frame_name = builtin_info(frame_thread, frame_level, "sln")
        else
            short_src, active_or_defined_line, frame_name = builtin_info(frame_raw, "sln")
        end
    else
        short_src, active_or_defined_line, frame_name = builtin_info(fn, "sln")
    end
    local nparams, isvararg = builtin_info(fn, "a")
    local is_c = native_iscclosure(fn)
    local defined_line = function_lines[fn] or builtin_info(fn, "l")
    if function_sources[fn] ~= nil then short_src = function_sources[fn] end
    local current_line = -1
    if is_frame and not is_c then
        current_line = active_or_defined_line or -1
    end
    if spoof_current_line ~= nil then current_line = spoof_current_line end
    local linedefined = -1
    if not is_c then
        if is_frame then
            linedefined = defined_line or -1
        else
            linedefined = active_or_defined_line or -1
        end
    end
    local proxy = proxy_func and proto_entry(proxy_func) or nil
    local info_name = (proxy and proxy.name) or function_names[fn] or frame_name or ""
    return {
        source = short_src or "",
        short_src = short_src or "",
        what = is_c and "C" or "Lua",
        currentline = current_line,
        linedefined = linedefined,
        lastlinedefined = -1,
        name = info_name,
        namewhat = "",
        func = proxy_func or resolve_function(fn),
        nups = __synx_debug_nups(fn) or 0,
        nparams = nparams or 0,
        numparams = nparams or 0,
        isvararg = isvararg == true,
        is_vararg = isvararg == true and 1 or 0,
    }
end

local function traceback_impl(first, second, third)
    local thread = nil
    local message = first
    local raw_level = second
    local arg_base = 0
    if type(first) == "thread" then
        thread = first
        message = second
        raw_level = third
        arg_base = 1
    end
    if message ~= nil and type(message) ~= "string" and type(message) ~= "number" then
        raise_argument_error("invalid argument #" .. (arg_base + 1) .. " to 'traceback' (string expected, got " .. type(message) .. ")")
    end
    local level = 1
    if thread ~= nil then level = 0 end
    if raw_level ~= nil then
        local level_value = numeric_argument(raw_level)
        if level_value == nil then
            raise_argument_error("invalid argument #" .. (arg_base + 2) .. " to 'traceback' (number expected, got " .. type(raw_level) .. ")")
        end
        level = integer_argument(level_value)
    end
    if level < 0 then
        raise_argument_error("invalid argument #" .. (arg_base + 2) .. " to 'traceback' (level can't be negative)")
    end
    local normalized_message = message
    if type(message) == "number" then normalized_message = tostring(message) end
    if thread ~= nil then
        local found_hidden = false
        for index = 0, 4096 do
            local fn = builtin_info(thread, index, "f")
            if fn == nil then break end
            if is_hidden_function(fn) then found_hidden = true; break end
        end
        if not found_hidden then
            return builtin_traceback(thread, normalized_message, level)
        end
        local lines = {}
        if normalized_message ~= nil then lines[#lines + 1] = normalized_message end
        local raw = level
        while raw <= 4096 do
            local fn = builtin_info(thread, raw, "f")
            if fn == nil then break end
            if not is_hidden_function(fn) and not native_iscclosure(fn) then
                local short_src, currentline, frame_name = builtin_info(thread, raw, "sln")
                local text = short_src or ""
                if currentline ~= nil and currentline > 0 then
                    text ..= ":" .. tostring(currentline)
                end
                if frame_name ~= nil and frame_name ~= "" then
                    text ..= " function " .. frame_name
                end
                lines[#lines + 1] = text
            end
            raw += 1
        end
        if #lines == 0 then return "" end
        return table.concat(lines, "\n") .. "\n"
    end
    local found_hidden = false
    for raw = 2, 4096 do
        local fn = builtin_info(raw, "f")
        if fn == nil then break end
        if is_hidden_function(fn) then found_hidden = true; break end
    end
    if not found_hidden then
        return builtin_traceback(normalized_message, level + 2)
    end
    local lines = {}
    if normalized_message ~= nil then lines[#lines + 1] = normalized_message end
    local start_raw = 2
    if level > 0 then
        local remaining = level
        start_raw = 3
        while true do
            local fn = builtin_info(start_raw, "f")
            if fn == nil then start_raw = nil; break end
            if not is_hidden_function(fn) then
                remaining -= 1
                if remaining == 0 then break end
            end
            start_raw += 1
            if start_raw > 4096 then start_raw = nil; break end
        end
    end
    if start_raw ~= nil then
        local raw = start_raw
        while raw <= 4096 do
            local fn = builtin_info(raw, "f")
            if fn == nil then break end
            if not is_hidden_function(fn) and not native_iscclosure(fn) then
                local short_src, currentline, frame_name = builtin_info(raw, "sln")
                local text = short_src or ""
                if currentline ~= nil and currentline > 0 then
                    text ..= ":" .. tostring(currentline)
                end
                if frame_name ~= nil and frame_name ~= "" then
                    text ..= " function " .. frame_name
                end
                lines[#lines + 1] = text
            end
            raw += 1
        end
    end
    if #lines == 0 then return "" end
    return table.concat(lines, "\n") .. "\n"
end

local function error_impl(message, level)
    local adjusted
    if level == nil then
        local target = builtin_info(3, "f")
        if target ~= nil and is_hidden_function(target) then
            adjusted = 0
        else
            adjusted = 3
        end
    else
        local level_value = numeric_argument(level)
        if level_value == nil then
            raise_argument_error("invalid argument #2 to 'error' (number expected, got " .. type(level) .. ")")
        end
        local int_level = integer_argument(level_value)
        if int_level <= 0 then
            adjusted = 0
        else
            local raw = int_level + 2
            if raw > MAX_DEBUG_LEVEL + 3 then
                adjusted = MAX_DEBUG_LEVEL + 3
            else
                local target = builtin_info(raw, "f")
                if target ~= nil and is_hidden_function(target) then
                    adjusted = 0
                else
                    adjusted = raw
                end
            end
        end
    end
    return builtin_error(message, adjusted)
end

local function getfenv_impl(first)
    local active = current_trampoline_active()
    if type(first) == "function" then
        if active ~= nil and active.env ~= nil and rawequal(first, active.target) then
            return active.env
        end
        if native_iscclosure(first) then
            return native_getfenv(0)
        end
        return native_getfenv(first)
    end
    local level = 1
    if first ~= nil then
        local value = numeric_argument(first)
        if value == nil then
            raise_argument_error("invalid argument #1 to 'getfenv' (number expected, got " .. type(first) .. ")")
        end
        level = integer_argument(value)
        if level < 0 then
            raise_argument_error("invalid argument #1 to 'getfenv' (level must be non-negative)")
        end
    end
    if level > MAX_DEBUG_LEVEL then
        raise_argument_error("invalid argument #1 to 'getfenv' (invalid level)")
    end
    if active ~= nil and level >= 2 and builtin_info(3, "f") == active.target then
        local entry = active.callstack[level - 1]
        if type(entry) == "table" then
            if type(entry.env) == "table" then return entry.env end
            if type(entry.func) == "function" then
                if native_iscclosure(entry.func) then return native_getfenv(0) end
                local env_ok, environment = pcall(native_getfenv, entry.func)
                if env_ok and type(environment) == "table" then return environment end
            end
        end
    end
    local target = builtin_info(level + 2, "f")
    if target == nil then
        raise_argument_error("invalid argument #1 to 'getfenv' (invalid level)")
    end
    if active ~= nil and active.env ~= nil and rawequal(target, active.target) then
        return active.env
    end
    if native_iscclosure(target) then
        return native_getfenv(0)
    end
    return native_getfenv(target)
end

local exported_info = newcclosure(info_impl, "info")
local exported_traceback = newcclosure(traceback_impl, "traceback")
local exported_getinfo = newcclosure(getinfo_impl, "getinfo")
local exported_error = newcclosure(error_impl, "error")
local exported_getfenv = newcclosure(getfenv_impl, "getfenv")
extended.info = exported_info
extended.traceback = exported_traceback
extended.getinfo = exported_getinfo

function extended.isvalidlevel(level)
    assert(type(level) == "number" and level >= 0 and level <= 2147483646 and level % 1 == 0,
        "stack level must be a nonnegative integer")
    return extended.info(level + 1, "f") ~= nil
end
extended.validlevel = extended.isvalidlevel
isvalidlevel = extended.isvalidlevel
validlevel = extended.isvalidlevel

function extended.getcallstack(offset)
    offset = offset or 0
    assert(type(offset) == "number" and offset >= 0 and offset <= 2147483645 and offset % 1 == 0,
        "stack offset must be a nonnegative integer")
    local stack, level = {}, offset + 2
    while true do
        local fn = builtin_info(level, "f")
        if fn == nil then break end
        if not is_hidden_function(fn) then
            local source, line, name = builtin_info(fn, "sln")
            stack[#stack + 1] = {source = source, line = line, currentline = line,
                what = native_iscclosure(fn) and "C" or "Lua", name = name, func = resolve_function(fn)}
        end
        level += 1
    end
    return stack
end
getcallstack = extended.getcallstack

function setstackhidden(target, hidden)
    assert(type(target) == "function", "setstackhidden expects a function")
    assert(type(hidden) == "boolean", "setstackhidden expects a boolean")
    if hidden then hidden_functions[target] = true else hidden_functions[target] = nil end
end
sethiddenstack = setstackhidden
function isstackhidden(target)
    assert(type(target) == "function", "isstackhidden expects a function")
    return hidden_functions[target] == true
end
ishiddenstack = isstackhidden

local function debug_function(value, operation)
    if type(value) == "number" then
        assert(value >= 1 and value <= 128 and value % 1 == 0,
            operation .. ": stack level must be a positive integer")
        value = builtin.info(value + 2, "f")
    end
    local proxy = proto_entry(value)
    if proxy ~= nil then value = proxy.source end
    assert(type(value) == "function", operation .. ": expected a Luau function or valid stack level")
    assert(not iscclosure(value), operation .. ": C closures are not supported")
    return value
end
local function debug_index(index, maximum, operation)
    assert(type(index) == "number" and index >= 1 and index <= 2147483647 and index % 1 == 0,
        operation .. ": index must be a positive integer")
    assert(maximum == nil or index <= maximum, operation .. ": index is out of range")
    return index
end

function extended.getupvalue(fn, index)
    fn = debug_function(fn, "debug.getupvalue")
    debug_index(index, __synx_debug_nups(fn), "debug.getupvalue")
    return __synx_debug_getupvalue(fn, index)
end

function extended.getupvalues(fn)
    fn = debug_function(fn, "debug.getupvalues")
    local values = {}
    for index = 1, __synx_debug_nups(fn) do
        values[index] = __synx_debug_getupvalue(fn, index)
    end
    return values
end

function extended.getconstant(fn, index)
    fn = debug_function(fn, "debug.getconstant")
    debug_index(index, __synx_debug_numconstants(fn), "debug.getconstant")
    return __synx_debug_getconstant(fn, index)
end

function extended.getconstants(fn)
    fn = debug_function(fn, "debug.getconstants")
    local values = {}
    for index = 1, __synx_debug_numconstants(fn) do
        values[index] = __synx_debug_getconstant(fn, index)
    end
    return values
end

function extended.setconstant(fn, index, value)
    fn = debug_function(fn, "debug.setconstant")
    debug_index(index, __synx_debug_numconstants(fn), "debug.setconstant")
    local current = __synx_debug_getconstant(fn, index)
    if type(current) ~= type(value) then
        error("debug.setconstant: replacement constant type does not match", 2)
    end
    return __synx_debug_setconstant(fn, index, value)
end

function extended.setupvalue(fn, index, value)
    fn = debug_function(fn, "debug.setupvalue")
    debug_index(index, __synx_debug_nups(fn), "debug.setupvalue")
    return __synx_debug_setupvalue(fn, index, value)
end

function extended.getstack(level, index)
    debug_index(level, 128, "debug.getstack level")
    if index ~= nil then
        debug_index(index, __synx_debug_numstack(level + 1), "debug.getstack")
        return __synx_debug_getstack(level + 1, index)
    end
    local values = {}
    for slot = 1, __synx_debug_numstack(level + 1) do
        values[slot] = __synx_debug_getstack(level + 1, slot)
    end
    return values
end

function extended.setstack(level, index, value)
    debug_index(level, 128, "debug.setstack level")
    debug_index(index, __synx_debug_numstack(level + 1), "debug.setstack")
    return __synx_debug_setstack(level + 1, index, value)
end

function extended.getproto(fn, index, active)
    fn = debug_function(fn, "debug.getproto")
    debug_index(index, __synx_debug_numprotos(fn), "debug.getproto")
    assert(active == nil or type(active) == "boolean", "debug.getproto: active must be a boolean")
    if active then
        local values = __synx_debug_getactiveprotos(fn, index)
        assert(type(values) == "table", "debug.getproto could not enumerate live closures")
        if #values == 0 then
            local raw = __synx_debug_getproto(fn, index)
            if type(raw) == "function" and __synx_debug_nups(raw) == 0 then values[1] = raw end
        end
        return values
    end
    return __synx_debug_getproto(fn, index)
end

function extended.getprotos(fn)
    fn = debug_function(fn, "debug.getprotos")
    local values = {}
    for index = 1, __synx_debug_numprotos(fn) do
        values[index] = __synx_debug_getproto(fn, index)
    end
    return values
end

extended.getregistry = getreg
getregistry = getreg
debug = extended
error = exported_error
getinfo = exported_getinfo
local native_getfenv_provider = rawget(getgenv(), "__synx_getfenv_raw")
local bind_getfenv_trampoline = rawget(getgenv(), "__synx_bind_getfenv_trampoline_raw")
if type(native_getfenv_provider) == "function" and type(bind_getfenv_trampoline) == "function" then
    getfenv = native_getfenv_provider
else
    getfenv = exported_getfenv
end
getupvalue = extended.getupvalue
getupvalues = extended.getupvalues
getconstant = extended.getconstant
getconstants = extended.getconstants
setconstant = extended.setconstant
setupvalue = extended.setupvalue
getstack = extended.getstack
setstack = extended.setstack
getproto = extended.getproto
getprotos = extended.getprotos

do
    local ok, environments = pcall(function() return rawget(getgenv(), "__synx_gc_environments_raw")() end)
    if ok and type(environments) == "table" then
        local renv = getrenv()
        if rawget(renv, "_G") == nil or rawget(renv, "shared") == nil then
            for _, environment in ipairs(environments) do
                if type(environment) == "table" and environment ~= renv then
                    local sc = rawget(environment, "script")
                    if typeof(sc) == "Instance" then
                        local game_globals = rawget(environment, "_G")
                        local game_shared = rawget(environment, "shared")
                        if type(game_globals) == "table" and type(game_shared) == "table" then
                            if rawget(renv, "_G") == nil then rawset(renv, "_G", game_globals) end
                            if rawget(renv, "shared") == nil then rawset(renv, "shared", game_shared) end
                            break
                        end
                    end
                end
            end
        end
    end
end

local native_getgc = getgc
function getgc(include_tables)
    local result = native_getgc(include_tables == true)
    if type(result) == "table" then setmetatable(result, { __mode = "v" }) end
    return result
end
get_gc = getgc

local hidden_ui_holder
function gethui()
    local core = game:GetService("CoreGui")
    if hidden_ui_holder and hidden_ui_holder.Parent == core then return hidden_ui_holder end
    hidden_ui_holder = Instance.new("ScreenGui")
    hidden_ui_holder.Name = "Synapse X Hidden UI"
    hidden_ui_holder.ResetOnSpawn = false
    hidden_ui_holder.Parent = core
    return hidden_ui_holder
end
get_hidden_ui = gethui
get_hidden_gui = gethui
gethiddengui = gethui
get_hui = gethui

-- @wrapper drawing.WRAPPER
local native_new = __synx_drawing_new
local native_set = __synx_drawing_set
local native_remove = __synx_drawing_remove
local native_clear = __synx_drawing_clear
local live = {}
local methods = {}
function methods:Destroy()
    local state = live[self]
    if state then
        assert(native_remove(state.id), "Drawing object could not be removed")
        live[self] = nil
    end
end
methods.Remove = methods.Destroy
local mt = {
    __index = function(self, key)
        if key == "__OBJECT_EXISTS" then return live[self] ~= nil end
        if methods[key] then return methods[key] end
        local state = live[self]
        assert(state, "Drawing object was destroyed")
        local value = state.properties[key]
        assert(value ~= nil, "unsupported Drawing property: " .. tostring(key))
        return value
    end,
    __newindex = function(self, key, value)
        local state = live[self]
        assert(state, "Drawing object was destroyed")
        local t = typeof(value)
        if key == "TextBounds" then
            assert(t == "Vector2", "unsupported Drawing property: TextBounds")
            state.properties.TextBounds = value
            return
        elseif key == "Center" or key == "Outline" then
            assert(t == "boolean", "unsupported Drawing property: " .. tostring(key))
            state.properties[key] = value
            return
        elseif key == "Font" then
            assert(t == "number", "unsupported Drawing property: " .. tostring(key))
            state.properties[key] = value
            return
        elseif key == "OutlineColor" then
            assert(t == "Color3", "unsupported Drawing property: " .. tostring(key))
            state.properties[key] = value
            return
        end
        local ok
        if t == "Vector2" then
            ok = native_set(state.id, key, value.X, value.Y)
        elseif t == "Color3" then
            ok = native_set(state.id, key, value.R, value.G, value.B)
        else
            ok = native_set(state.id, key, value)
        end
        assert(ok, "unsupported Drawing property: " .. tostring(key))
        state.properties[key] = value
    end,
}
Drawing = Drawing or {}
Drawing.Fonts = { UI = 0, System = 1, Plex = 2, Monospace = 3 }
function Drawing.new(kind)
    local id = native_new(kind)
    assert(id, "Drawing kind is not rendered: " .. tostring(kind))
    local object = setmetatable({}, mt)
    local properties = {
        Visible = false, Color = Color3.new(1, 1, 1), Transparency = 1, ZIndex = 1,
    }
    if kind == "Square" or kind == "Rectangle" then
        properties.Position = Vector2.new(0, 0)
        properties.Size = Vector2.new(0, 0)
        properties.Filled = false
        properties.Thickness = 1
    elseif kind == "Line" then
        properties.From = Vector2.new(0, 0)
        properties.To = Vector2.new(0, 0)
        properties.Thickness = 1
    elseif kind == "Circle" then
        properties.Position = Vector2.new(0, 0)
        properties.Radius = 0
        properties.NumSides = 64
        properties.Filled = false
        properties.Thickness = 1
    elseif kind == "Text" then
        properties.Position = Vector2.new(0, 0)
        properties.Text = ""
        properties.TextBounds = Vector2.new(0, 0)
        properties.Size = 14
        properties.Center = false
        properties.Font = 0
        properties.Outline = false
        properties.OutlineColor = Color3.new(0, 0, 0)
    elseif kind == "Image" then
        properties.Position = Vector2.new(0, 0)
        properties.Size = Vector2.new(0, 0)
        properties.Data = ""
    elseif kind == "Triangle" or kind == "Quad" then
        properties.PointA = Vector2.new(0, 0)
        properties.PointB = Vector2.new(0, 0)
        properties.PointC = Vector2.new(0, 0)
        if kind == "Quad" then properties.PointD = Vector2.new(0, 0) end
        properties.Filled = false
        properties.Thickness = 1
    end
    live[object] = { id = id, properties = properties }
    return object
end
function isrenderobj(object) return live[object] ~= nil end
function getrenderproperty(object, property)
    assert(isrenderobj(object), "not a Drawing object")
    return object[property]
end
function setrenderproperty(object, property, value)
    assert(isrenderobj(object), "not a Drawing object")
    object[property] = value
end
function cleardrawcache()
    assert(native_clear(), "Drawing cache could not be cleared")
    live = {}
end

-- @wrapper fflag.WRAPPER
local natives = rawget(getgenv(), "__synx_natives")
assert(type(natives) == "table" and type(__synx_getfflag_raw) == "function"
    and type(__synx_setfflag_raw) == "function", "FastFlag provider registration failed")
rawset(natives, "getfflag", __synx_getfflag_raw)
rawset(natives, "setfflag", __synx_setfflag_raw)
function getfflag(name)
    local value = __synx_getfflag_raw(name)
    assert(value ~= nil, "FastFlag is unknown or its storage is unsupported")
    return value
end
function setfflag(name, value)
    assert(type(value) == "string", "setfflag expects a string value")
    assert(__synx_setfflag_raw(name, value),
        "FastFlag is unknown, its value is invalid, or its storage is unsupported")
    return true
end

-- @wrapper fpscap.WRAPPER
function setfpscap(fps)
    assert(type(fps) == "number" and fps == fps and fps >= 0 and fps <= 2147483647,
        "FPS cap is outside the supported range")
    assert(__synapse_setfpscap_raw(math.floor(fps)), "FPS cap storage is unavailable")
end

function getfpscap()
    local stored = __synapse_getfpscap_raw()
    assert(type(stored) == "number", "FPS cap storage is unavailable")
    return stored == 0 and 60 or math.min(stored, 240)
end

-- @wrapper fs.LISTFILES_WRAPPER
local listfiles_raw = __synx_listfiles_raw
local function checked(raw, ...)
    local value, reason = raw(...)
    if value == nil then error(reason or "filesystem operation failed", 3) end
    return value
end
local read_raw, write_raw, append_raw = __synx_readfile_raw, __synx_writefile_raw, __synx_appendfile_raw
local file_raw, folder_raw = __synx_isfile_raw, __synx_isfolder_raw
local mkdir_raw, unlink_raw, rmdir_raw = __synx_makefolder_raw, __synx_delfile_raw, __synx_delfolder_raw
local size_raw, rename_raw, move_raw = __synx_getfilesize_raw, __synx_renamefile_raw, __synx_movefile_raw
assert(type(size_raw) == "function" and type(rename_raw) == "function"
    and type(move_raw) == "function", "filesystem metadata registration failed")
function readfile(path) return checked(read_raw, path) end
function writefile(path, data) checked(write_raw, path, data) end
function appendfile(path, data) checked(append_raw, path, data) end
function isfile(path) return checked(file_raw, path) end
function isfolder(path) return checked(folder_raw, path) end
function makefolder(path) checked(mkdir_raw, path) end
function delfile(path) checked(unlink_raw, path) end
function delfolder(path) checked(rmdir_raw, path) end
function getfilesize(path) return checked(size_raw, path) end
function renamefile(old_path, new_path)
    if type(old_path) == "string" and type(new_path) == "string" and
        not string.find(new_path, "[/\\]") then
        local folder = string.match(old_path, "^(.*)[/\\][^/\\]+$")
        if folder then new_path = folder .. "/" .. new_path end
    end
    checked(rename_raw, old_path, new_path)
end
function movefile(old_path, new_path) checked(move_raw, old_path, new_path) end
function listfiles(path, recursive)
    local result = {}
    local function collect(folder)
        local entries = {}
        for entry in string.gmatch(checked(listfiles_raw, folder), "[^%z]+") do
            entries[#entries + 1] = entry
        end
        for _, entry in ipairs(entries) do
            result[#result + 1] = entry
            if recursive == true then
                local ok, is_folder = pcall(isfolder, entry)
                if ok and is_folder then
                    local ok2, nested = pcall(listfiles, entry, true)
                    if ok2 and type(nested) == "table" then
                        for _, child in ipairs(nested) do result[#result + 1] = child end
                    end
                end
            end
        end
    end
    collect(path)
    return result
end
function writecustomasset(path, data)
    writefile(path, data)
    return getcustomasset(path)
end
write_custom_asset = writecustomasset
openfiledialog = openfiledialog or function(options) return nil end
savefiledialog = savefiledialog or function(content, options) return nil end
open_file_dialog = openfiledialog
save_file_dialog = savefiledialog
function dofile(path)
    local compiled, reason = loadfile(path)
    if not compiled then error(reason, 2) end
    return compiled()
end

-- @wrapper fs.LOADSTRING_WRAPPER
local loadstring_raw = __synx_loadstring_raw
local loadfile_raw = __synx_loadfile_raw
local readfile_raw = __synx_readfile_raw
local compile_start = __synx_compile_start_raw
local compile_poll = __synx_compile_poll_raw
local owner_info = debug and debug.info
assert(type(loadstring_raw) == "function" and type(loadfile_raw) == "function"
    and type(compile_start) == "function" and type(compile_poll) == "function",
    "loadstring compiler registration failed")

local function can_yield_for_compile()
    if type(task) ~= "table" or type(task.wait) ~= "function"
        or not coroutine.isyieldable() then return false end
    local environment = getgenv()
    local owns_thread = rawget(environment, "checkcaller")
    if type(owns_thread) == "function" then
        local ok, owned = pcall(owns_thread)
        if ok and owned then return true end
    end
                                                                              
                                                                              
    local owns_closure = rawget(environment, "isexecutorclosure")
    if type(owner_info) ~= "function" or type(owns_closure) ~= "function" then
        return false
    end
    local caller = owner_info(4, "f")
    if type(caller) ~= "function" then return false end
    local checked, owned = pcall(owns_closure, caller)
    return checked and owned == true
end

                                                                         
                                                                                 
function loadstring(source, chunk_name)
    if type(source) ~= "string" or #source < 16384 or not can_yield_for_compile() then
        return loadstring_raw(source, chunk_name)
    end
    local job, reason = compile_start(source, chunk_name)
    while job == false do
        task.wait()
        job, reason = compile_start(source, chunk_name)
    end
    if job == nil then return nil, reason end
                                                                             
                                                                         
                                                                        
    local pending_closure
    while true do
        local done, compiled, compile_error = compile_poll(job, pending_closure)
        if compiled ~= nil then
            assert(type(compiled) == "function", "loadstring returned an invalid closure")
            assert(pending_closure == nil or pending_closure == compiled,
                "loadstring pending closure changed")
            pending_closure = compiled
        end
        if done then
            if compile_error ~= nil then return nil, compile_error end
            if pending_closure ~= nil then return pending_closure end
            return nil, "loadstring returned no closure"
        end
        task.wait()
    end
end

function loadfile(path)
    if not can_yield_for_compile() then return loadfile_raw(path) end
    local source, reason = readfile_raw(path)
    if source == nil then
        if type(reason) == "string" and string.sub(reason, 1, 9) == "readfile:" then
            reason = "loadfile:" .. string.sub(reason, 10)
        end
        return nil, reason
    end
    if #source > 10 * 1024 * 1024 then return nil, "file is too large" end
    return loadstring(source, "loadfile")
end

-- @wrapper function_hash.WRAPPER
local provider = __synx_getfunctionhash_raw
local bytecode_provider = __synx_getfunctionbytecode_raw
local natives = rawget(getgenv(), "__synx_natives")
assert(type(provider) == "function" and type(bytecode_provider) == "function"
    and type(natives) == "table", "function hash provider registration failed")
rawset(natives, "getfunctionhash", provider)
rawset(natives, "getfunctionbytecode", bytecode_provider)
function getfunctionhash(fn)
    return assert(provider(fn))
end
function getfunctionbytecode(fn)
    return assert(bytecode_provider(fn))
end

-- @wrapper hidden.WRAPPER
local property_info_raw = __synapse_property_info_raw
local set_scriptable_raw = setscriptable
local function toggle_property_scriptable(instance, property, enabled)
    local ok, result = pcall(set_scriptable_raw, instance, property, enabled)
    return ok and result == true
end
function gethiddenproperty(instance, property)
    assert(type(property) == "string",
        "gethiddenproperty expects an Instance and property name")
    local exists, scriptable, kind = property_info_raw(instance, property)
    if exists ~= true then
        error("gethiddenproperty: property or type is unavailable", 2)
    end
    local hidden = scriptable ~= true
    if kind == 18 or kind == 30 or kind == 63 then
        local value, second, third, rawHidden, rawKind =
            __synapse_gethiddenproperty_raw(instance, property)
        if value == nil then
            error("gethiddenproperty: can't get value (Unable to get property "
                .. property .. ")", 2)
        end
        if rawKind == 18 then
            return Color3.new(value, second, third), rawHidden == true
        end
        return value, rawHidden == true
    end
    if hidden and not toggle_property_scriptable(instance, property, true) then
        error("gethiddenproperty: property or type is unavailable", 2)
    end
    local ok, value = pcall(function() return instance[property] end)
    if hidden then pcall(set_scriptable_raw, instance, property, false) end
    if not ok then
        error("gethiddenproperty: can't get value (" .. tostring(value) .. ")", 2)
    end
    return value, hidden
end
function sethiddenproperty(instance, property, value)
    assert(type(property) == "string",
        "sethiddenproperty expects an Instance and property name")
    local exists, scriptable = property_info_raw(instance, property)
    if exists ~= true then
        error("sethiddenproperty: property, type, or value is unavailable", 2)
    end
    local hidden = scriptable ~= true
    if hidden and not toggle_property_scriptable(instance, property, true) then
        error("sethiddenproperty: property, type, or value is unavailable", 2)
    end
    local ok = pcall(function() instance[property] = value end)
    if hidden then pcall(set_scriptable_raw, instance, property, false) end
    if not ok then
        error("sethiddenproperty: property, type, or value is unavailable", 2)
    end
    return hidden
end

-- @wrapper hook.WRAPPER
local raw_hook = __synx_hookfunction_raw
local raw_restore = __synx_restorefunction_raw
-- Verify return propagation before any engine metamethod is replaced.
local bridge_results = table.pack(newcclosure(function(...) return ... end)(42, nil, "bridge"))
assert(bridge_results.n == 3 and bridge_results[1] == 42 and bridge_results[2] == nil
    and bridge_results[3] == "bridge", "native closure bridge did not preserve return values")
local lua_dispatcher = assert(loadstring("return function(...) return __synx_lua_dispatch(...) end", "=synx_hook_dispatch"))()
local hook_states = {}
local handle_records = {}
local handle_counter = 0
local original_aliases = setmetatable({}, { __mode = "k" })
rawset(getgenv(), "__synx_original_aliases", original_aliases)
local protected_functions = rawget(getgenv(), "__synx_protected_functions")
if type(protected_functions) ~= "table" then
    protected_functions = setmetatable({}, { __mode = "k" })
    rawset(getgenv(), "__synx_protected_functions", protected_functions)
end
local function make_handle()
    handle_counter += 1
    local a = math.floor(handle_counter / 65536) % 65536
    local b = handle_counter % 65536
    return string.format("%04x%04x-%04x-%04x-%04x-%04x%04x%04x",
        a, b, math.random(0, 65535), math.random(0, 65535), math.random(0, 65535),
        math.random(0, 65535), math.random(0, 65535), math.random(0, 65535))
end
local function hook_debug_table()
    local ok, environment = pcall(function() return getgenv() end)
    if ok and type(environment) == "table" then
        local current = rawget(environment, "debug")
        if type(current) == "table" then return current end
    end
    return debug
end
local function preserve_function_info(target, name, source, line)
    local info = {}
    if type(name) == "string" then info.name = name end
    if type(source) == "string" then info.source = source end
    if type(line) == "number" then info.line = line end
    if next(info) == nil then return end
    local library = hook_debug_table()
    local setinfo_fn = type(library) == "table" and library.setinfo or nil
    if type(setinfo_fn) == "function" then
        pcall(setinfo_fn, target, info)
    end
end
local function capture_function_info(target)
    local ok, name, source, line = pcall(debug.info, target, "nsl")
    if not ok then return nil, nil, nil end
    return name, source, line
end
local function read_function_name(target)
    local library = hook_debug_table()
    local info_fn = type(library) == "table" and library.info or nil
    if type(info_fn) == "function" then
        local ok, name = pcall(info_fn, target, "n")
        if ok and type(name) == "string" then return name end
    end
    return nil
end
local function install_native(target, replacement, restore_env)
    local _ = restore_env
    return raw_hook(target, replacement,
        islclosure(target) and lua_dispatcher or nil)
end
local function valid_metamethod_call(method, ...)
    local count = select("#", ...)
    if method == "__index" then
        if count < 2 then return false end
        local self, key = ...
        if type(self) ~= "userdata" and type(self) ~= "table" then return false end
        if type(self) == "userdata" and type(key) ~= "string" then return false end
        return true
    elseif method == "__namecall" then
        if count < 1 then return false end
        local self = ...
        if type(self) ~= "userdata" and type(self) ~= "table" then return false end
        if type(getnamecallmethod) ~= "function" then return true end
        local ok, current = pcall(getnamecallmethod)
        return ok and type(current) == "string" and current ~= ""
    end
    return true
end
local function remove_layer(state, layer)
    if not layer.active then return false end
    layer.active = false
    local top
    for index = #state.layers, 1, -1 do
        local candidate = state.layers[index]
        if candidate.active then top = candidate; break end
    end
    if top == nil then
        local restored = raw_restore(state.target)
        if hook_states[state.target] == state then hook_states[state.target] = nil end
        state.current_top = nil
        return restored
    end
    if top ~= state.current_top then
        local native_original = install_native(state.target, top.installed or top.replacement,
            state.target_environment)
        if not native_original then return false end
        state.current_top = top
    end
    return true
end
local function hookfunction_impl(target, replacement, metamethod)
    assert(type(target) == "function", "hookfunction expects a function to hook")
    assert(type(replacement) == "function", "hookfunction expects a replacement function")
    if protected_functions[target] then
        error("hookfunction: this function cannot be hooked", 2)
    end
    local state = hook_states[target]
    if state ~= nil then
        for index = #state.layers, 1, -1 do
            local candidate = state.layers[index]
            if candidate.proxy == replacement then
                for other = #state.layers, 1, -1 do
                    local entry = state.layers[other]
                    if entry.active and entry.order >= candidate.order then entry.active = false end
                end
                local top
                for other = #state.layers, 1, -1 do
                    local entry = state.layers[other]
                    if entry.active then top = entry; break end
                end
                if top == nil then
                    local restored = raw_restore(target)
                    if hook_states[target] == state then hook_states[target] = nil end
                    state.current_top = nil
                    return replacement, candidate.handle, restored
                end
                local native_original = install_native(target, top.installed or top.replacement,
                    state.target_environment)
                assert(native_original, "hookfunction could not restore the closure dispatcher")
                state.current_top = top
                return replacement, candidate.handle
            end
        end
    end
    local original_name, original_source, original_line = capture_function_info(target)
    if original_name == nil then original_name = read_function_name(target) end
    local target_environment
    if state ~= nil then
        target_environment = state.target_environment
    elseif islclosure(target) then
        local env_ok, env = pcall(getfenv, target)
        if env_ok and type(env) == "table" then target_environment = env end
    end
    local installed = replacement
    if metamethod ~= nil and iscclosure(target) then
        installed = function(...)
            if not valid_metamethod_call(metamethod, ...) then
                return state.base_original(...)
            end
            return replacement(...)
        end
    end
    local native_original = install_native(target, installed, target_environment)
    assert(native_original, "hookfunction could not install the closure dispatcher")
    if state == nil then
        state = { target = target, base_original = native_original, layers = {}, order = 0,
            current_top = nil, target_environment = target_environment }
        hook_states[target] = state
        original_aliases[native_original] = target
    end
    state.order += 1
    local handle = make_handle()
    local layer = { replacement = replacement, installed = installed,
        order = state.order, handle = handle, active = true }
    layer.proxy = function(...)
        for index = #state.layers, 1, -1 do
            local candidate = state.layers[index]
            if candidate.active and candidate.order < layer.order then
                return candidate.replacement(...)
            end
        end
        return state.base_original(...)
    end
    if target_environment ~= nil then
        pcall(setfenv, layer.proxy, target_environment)
    end
    state.layers[#state.layers + 1] = layer
    state.current_top = layer
    handle_records[handle] = { state = state, layer = layer, target = target }
    preserve_function_info(target, original_name, original_source, original_line)
    return layer.proxy, handle
end
function hookfunction(target, replacement)
    return hookfunction_impl(target, replacement, nil)
end
local hook_metamethod_impl = function(target, replacement, method)
    return hookfunction_impl(target, replacement, method)
end
rawset(getgenv(), "__synx_hookfunction_metamethod", hook_metamethod_impl)
rawset(getgenv(), "__synx_call_original_function", function(fn)
    local state = hook_states[fn]
    if state ~= nil and type(state.base_original) == "function" then
        return state.base_original
    end
    return fn
end)
rawset(getgenv(), "__synx_protected_functions_table", protected_functions)
replaceclosure = hookfunction
hook_closure, hook_func, hook_function, hookclosure, hookfunc, replace_closure = hookfunction, hookfunction, hookfunction, hookfunction, hookfunction, hookfunction
function restorefunction(target, handle)
    if handle ~= nil then
        assert(type(target) == "function", "restorefunction expects a function and a hook handle")
        assert(type(handle) == "string", "restorefunction hook handle must be a string")
        local record = handle_records[handle]
        if record == nil or record.target ~= target or not record.layer.active then
            error("restorefunction: hook handle does not belong to that function", 2)
        end
        return remove_layer(record.state, record.layer)
    end
    if type(target) == "string" then
        local record = handle_records[target]
        if record == nil or not record.layer.active then return false end
        return remove_layer(record.state, record.layer)
    end
    assert(type(target) == "function", "restorefunction expects a function or hook handle")
    local state = hook_states[target]
    if state == nil then
        error("restorefunction: function is not hooked", 2)
    end
    for _, layer in ipairs(state.layers) do layer.active = false end
    local restored = raw_restore(target)
    if hook_states[target] == state then hook_states[target] = nil end
    state.current_top = nil
    return restored
end
restore_func, restore_function, restorefunc, unhook_function, unhookfunction = restorefunction, restorefunction, restorefunction, restorefunction, restorefunction
function isfunctionhooked(target)
    assert(type(target) == "function", "isfunctionhooked expects a function")
    local state = hook_states[target]
    if state == nil then return false end
    for _, layer in ipairs(state.layers) do
        if layer.active then return true end
    end
    return false
end
is_function_hooked = isfunctionhooked
ishooked = isfunctionhooked

-- @wrapper http.WRAPPER
local start_request = __synx_http_start
local poll_request = __synx_http_poll
local cancel_request = __synx_http_cancel
local hardware_id, data_model = gethwid, game
local function token(value)
    return type(value) == "string" and #value > 0 and not string.find(value, "[^!#$%%&'*+%.%^_`|~%w%-]")
end
function request(options)
    if type(options) == "string" then options = { Url = options } end
    assert(type(options) == "table", "request expects an options table")
    assert(type(options.Url) == "string", "request.Url must be a string")
    assert(options.Headers == nil or type(options.Headers) == "table", "request.Headers must be a table")
    assert(options.Cookies == nil or type(options.Cookies) == "table", "request.Cookies must be a table")
    assert(options.Body == nil or type(options.Body) == "string", "request.Body must be a string")
    local method = options.Method or "GET"
    assert(token(method), "request.Method must be an HTTP token")
    local headers = {}
    local header_names = {}
    local cookie_header
    for key, value in pairs(options.Headers or {}) do
        assert(token(key) and type(value) == "string" and not string.find(value, "[\r\n%z]"), "invalid request header")
        header_names[string.lower(key)] = true
        if string.lower(key) == "cookie" then cookie_header = value
        else headers[#headers + 1] = key .. ": " .. value end
    end
    if not header_names["syn-fingerprint"] and
        not header_names["synapsex-fingerprint"] and type(hardware_id) == "function" then
        local ok, fingerprint = pcall(hardware_id)
        if ok and type(fingerprint) == "string" and #fingerprint > 0 and
            not string.find(fingerprint, "[\r\n%z]") then
            headers[#headers + 1] = "Syn-Fingerprint: " .. fingerprint
        end
    end
    if not header_names["synapsex-user-identifier"] and data_model ~= nil then
        local ok, identifier = pcall(function()
            local player = data_model:GetService("Players").LocalPlayer
            return player and player.UserId
        end)
        if ok and type(identifier) == "number" and identifier > 0 and
            identifier < math.huge and identifier % 1 == 0 then
            headers[#headers + 1] = "SynapseX-User-Identifier: " .. string.format("%.0f", identifier)
        end
    end
    if data_model ~= nil and
        (not header_names["roblox-game-id"] or not header_names["roblox-session-id"]) then
        local ok, job_id = pcall(function() return data_model.JobId end)
        if ok and type(job_id) == "string" and #job_id > 0 and
            not string.find(job_id, "[\r\n%z]") then
            if not header_names["roblox-game-id"] then
                headers[#headers + 1] = "Roblox-Game-Id: " .. job_id
            end
            if not header_names["roblox-session-id"] then
                local session = { GameId = job_id }
                local place_ok, place_id = pcall(function() return data_model.PlaceId end)
                if place_ok and type(place_id) == "number" and place_id > 0 and
                    place_id < math.huge and place_id % 1 == 0 then
                    session.PlaceId = string.format("%.0f", place_id)
                end
                local encoded_ok, encoded = pcall(function()
                    return data_model:GetService("HttpService"):JSONEncode(session)
                end)
                if encoded_ok and type(encoded) == "string" and #encoded > 0 and
                    not string.find(encoded, "[\r\n%z]") then
                    headers[#headers + 1] = "Roblox-Session-Id: " .. encoded
                end
            end
        end
    end
    local cookies = {}
    if cookie_header then cookies[#cookies + 1] = cookie_header end
    for key, value in pairs(options.Cookies or {}) do
        assert(token(key) and type(value) == "string" and not string.find(value, "[\r\n%z;]"), "invalid request cookie")
        cookies[#cookies + 1] = key .. "=" .. value
    end
    if #cookies > 0 then headers[#headers + 1] = "Cookie: " .. table.concat(cookies, "; ") end
    assert(coroutine.isyieldable(), "request requires a yieldable thread; call it from task.spawn or task.defer")
    local handle, reason = start_request(
        options.Url, string.upper(method), options.Body or "", table.concat(headers, "\r\n"))
    assert(handle, reason)
    local code, body, rawheaders, success, status_message
    local completed, wait_error = pcall(function()
        local pending_polls = 0
        while true do
            local ready
            ready, code, body, rawheaders, success, status_message = poll_request(handle)
            if ready then break end
            pending_polls = pending_polls + 1
            local delay = 0.01 * 2 ^ math.min(pending_polls - 1, 4)
            if delay > 0.1 then delay = 0.1 end
            task.wait(delay)
        end
    end)
    if not completed then
        pcall(cancel_request, handle)
        error(wait_error, 0)
    end
    assert(code, body)
    local parsed, response_cookies, names = {}, {}, {}
    for key, value in string.gmatch(rawheaders, "([^\r\n:]+):[ \t]*([^\r\n]*)") do
        local lower = string.lower(key)
        local name = names[lower] or key
        names[lower] = name
        parsed[name] = parsed[name] and parsed[name] .. ", " .. value or value
        if lower == "set-cookie" then
            local cookie_name, cookie_value = string.match(value, "^([^=; ]+)=([^;]*)")
            if cookie_name then response_cookies[cookie_name] = cookie_value end
        end
    end
    return { StatusCode = code, StatusMessage = status_message, Body = body, Headers = parsed,
        Cookies = response_cookies, Success = success }
end
http = http or {}
http.request = request
http_request = request

-- @wrapper identity.WRAPPER
local set_identity_raw = __synapse_setthreadidentity_raw
function setthreadidentity(identity)
    assert(type(identity) == "number", "setthreadidentity expects a number")
    if identity ~= identity or identity == math.huge or identity == -math.huge
        or identity ~= math.floor(identity) or identity == 1 or identity < 0 or identity > 8 then
        return false
    end
    local ok, reason = set_identity_raw(identity)
    assert(ok, reason or "setthreadidentity failed")
    return true
end
setidentity = setthreadidentity
setthreadcontext = setthreadidentity

-- @wrapper interaction.WRAPPER
local touch_raw = __synx_firetouchinterest_raw
local prompt_raw = __synx_fireproximityprompt_raw
function firetouchinterest(part, other, toggle)
    local ok, reason = touch_raw(part, other, toggle)
    assert(ok, reason or "firetouchinterest failed")
end
function fireproximityprompt(prompt)
    local ok, reason = prompt_raw(prompt)
    assert(ok, reason or "fireproximityprompt failed")
end

-- @wrapper metamethod.WRAPPER
local raw_getmetatable = getrawmetatable
local raw_setmetatable = setrawmetatable
local raw_setreadonly = setreadonly
local raw_isreadonly = isreadonly

function getrawmetatable(...)
    assert(select("#", ...) >= 1, "getrawmetatable expects a value")
    return raw_getmetatable(...)
end

function isreadonly(object)
    assert(type(object) == "table", "isreadonly expects a table")
    return raw_isreadonly(object)
end

function setreadonly(object, readonly)
    assert(type(object) == "table", "setreadonly expects a table")
    assert(type(readonly) == "boolean", "setreadonly expects a boolean")
    raw_setreadonly(object, readonly)
    assert(raw_isreadonly(object) == readonly, "setreadonly did not update the table")
end

function setrawmetatable(...)
    assert(select("#", ...) >= 2, "setrawmetatable expects a value and a metatable")
    local object, metatable = ...
    assert(metatable == nil or type(metatable) == "table", "metatable must be a table or nil")
                                                                             
                                                                         
    local readonly = type(object) == "table" and raw_isreadonly(object)
    if readonly then raw_setreadonly(object, false) end
    local ok, result = pcall(raw_setmetatable, object, metatable)
    if readonly then raw_setreadonly(object, true) end
    assert(ok, result)
    assert(raw_getmetatable(object) == metatable, "setrawmetatable did not update the metatable")
    return object
end

function hookmetamethod(object, method, replacement)
    assert(type(method) == "string", "hookmetamethod expects a method name")
    assert(type(replacement) == "function", "hookmetamethod expects a function")
    local metatable = getrawmetatable(object)
    assert(type(metatable) == "table", "object has no metatable")
    local previous = rawget(metatable, method)
    assert(type(previous) == "function", "metamethod is not a function")
    local environment = getgenv()
    local raw_hook_function = rawget(environment, "__synx_hookfunction_metamethod")
    if type(raw_hook_function) ~= "function" then
        raw_hook_function = rawget(environment, "hookfunction")
    end
    if type(raw_hook_function) == "function" then
        local ok, hooked_original, handle = pcall(raw_hook_function, previous, replacement, method)
        if ok and type(hooked_original) == "function" and type(handle) == "string" then
            local hide_function = rawget(environment, "setstackhidden")
            if type(hide_function) == "function" then
                pcall(hide_function, replacement, true)
            end
            return hooked_original, handle
        end
    end
    local readonly = isreadonly(metatable)
    if readonly then setreadonly(metatable, false) end
    local ok, err = pcall(rawset, metatable, method, replacement)
    if readonly then setreadonly(metatable, true) end
    assert(ok, err)
    return previous
end
hook_meta_method = hookmetamethod

-- @wrapper misc.WRAPPER
local clipboard_set = __synx_clipboard_set
local clipboard_get = __synx_clipboard_get
local message_box_start = __synx_message_box_start
local message_box_poll = __synx_message_box_poll
local mouse_input = __synx_mouse_input

local function checked(callback, ...)
    local result, reason = callback(...)
    assert(result ~= nil and result ~= false, reason or "Windows operation failed")
    return result
end
function setclipboard(text) checked(clipboard_set, text) end
function getclipboard() return checked(clipboard_get) end
setrbxclipboard = setclipboard
set_clipboard = setclipboard
toclipboard = setclipboard
to_clipboard = setclipboard
get_clipboard = getclipboard
function messagebox(text, title, flags)
    local id = checked(message_box_start, tostring(text), tostring(title or "Synapse X"), flags or 0)
    while true do
        local result, reason = message_box_poll(id)
        assert(reason == nil, reason)
        if result ~= nil then return result end
        task.wait()
    end
end
local virtual_input_manager_service
local user_input_service_instance
local keycode_by_name
local DIGIT_KEY_NAMES = {
    [0x30] = "Zero", [0x31] = "One", [0x32] = "Two", [0x33] = "Three", [0x34] = "Four",
    [0x35] = "Five", [0x36] = "Six", [0x37] = "Seven", [0x38] = "Eight", [0x39] = "Nine",
}
local NAMED_KEY_CODES = {
    [0x08] = "Backspace", [0x09] = "Tab", [0x0D] = "Return", [0x13] = "Pause",
    [0x14] = "CapsLock", [0x1B] = "Escape", [0x20] = "Space", [0x21] = "PageUp",
    [0x22] = "PageDown", [0x23] = "End", [0x24] = "Home", [0x25] = "Left",
    [0x26] = "Up", [0x27] = "Right", [0x28] = "Down", [0x2C] = "PrintScreen",
    [0x2D] = "Insert", [0x2E] = "Delete", [0x5B] = "LeftMeta", [0x5C] = "RightMeta",
    [0x90] = "NumLock", [0x91] = "ScrollLock", [0xA0] = "LeftShift", [0xA1] = "RightShift",
    [0xA2] = "LeftControl", [0xA3] = "RightControl", [0xA4] = "LeftAlt", [0xA5] = "RightAlt",
}
local function virtual_input_manager()
    if virtual_input_manager_service == nil then
        virtual_input_manager_service = game:GetService("VirtualInputManager")
    end
    return virtual_input_manager_service
end
local function user_input_service()
    if user_input_service_instance == nil then
        user_input_service_instance = game:GetService("UserInputService")
    end
    return user_input_service_instance
end
local function mouse_event_position(x, y)
    if type(x) == "number" and type(y) == "number" then return x, y end
    local position = user_input_service():GetMouseLocation()
    return position.X, position.Y
end
local function send_mouse_button(button, down, x, y)
    local px, py = mouse_event_position(x, y)
    virtual_input_manager():SendMouseButtonEvent(px, py, button, down, game, 1)
end
function mouse1click() send_mouse_button(0, true); send_mouse_button(0, false) end
function mouse1press(x, y) send_mouse_button(0, true, x, y) end
function mouse1release(x, y) send_mouse_button(0, false, x, y) end
function mouse2click() send_mouse_button(1, true); send_mouse_button(1, false) end
function mouse2press(x, y) send_mouse_button(1, true, x, y) end
function mouse2release(x, y) send_mouse_button(1, false, x, y) end
mouse_1_click, mouse_1_press, mouse_1_release = mouse1click, mouse1press, mouse1release
mouse_2_click, mouse_2_press, mouse_2_release = mouse2click, mouse2press, mouse2release
function mousemoveabs(x, y) virtual_input_manager():SendMouseMoveEvent(x, y, game) end
mouse_move_abs = mousemoveabs
function mousemoverel(x, y)
    local position = user_input_service():GetMouseLocation()
    virtual_input_manager():SendMouseMoveEvent(position.X + x, position.Y + y, game)
end
mouse_move_rel = mousemoverel
function mousescroll(delta, x, y)
    local forward, notches
    if type(delta) == "boolean" then
        forward, notches = delta, 1
    else
        assert(type(delta) == "number" and delta == delta and delta ~= 0,
            "mousescroll expects a non-zero delta")
        forward = delta > 0
        notches = math.max(1, math.floor(math.abs(delta) / 120))
    end
    local px, py = mouse_event_position(x, y)
    local manager = virtual_input_manager()
    for _ = 1, notches do
        manager:SendMouseWheelEvent(px, py, forward, game)
    end
end
mouse_scroll = mousescroll
local function windows_keycode(code)
    assert(type(code) == "number" and code >= 0 and code <= 0xFF and code % 1 == 0,
        "key code must be a Windows virtual-key code")
    if keycode_by_name == nil then
        keycode_by_name = {}
        for _, item in ipairs(Enum.KeyCode:GetEnumItems()) do
            keycode_by_name[item.Name] = item
        end
    end
    local name
    if code >= 0x41 and code <= 0x5A then
        name = string.char(code)
    elseif code >= 0x30 and code <= 0x39 then
        name = DIGIT_KEY_NAMES[code]
    elseif code >= 0x70 and code <= 0x87 then
        name = "F" .. tostring(code - 0x70 + 1)
    else
        name = NAMED_KEY_CODES[code]
    end
    local item = name and keycode_by_name[name]
    assert(item ~= nil, "unsupported Windows key code: " .. tostring(code))
    return item
end
function keypress(code)
    virtual_input_manager():SendKeyEvent(true, windows_keycode(code), false, game)
end
function keyrelease(code)
    virtual_input_manager():SendKeyEvent(false, windows_keycode(code), false, game)
end
function keyclick(code)
    local key = windows_keycode(code)
    local manager = virtual_input_manager()
    manager:SendKeyEvent(true, key, false, game)
    manager:SendKeyEvent(false, key, false, game)
end
key_press, key_release, key_click = keypress, keyrelease, keyclick
keytap, key_tap = keyclick, keyclick

-- @wrapper os.WRAPPER
-- Executor scripts get their own os table: the game's library stays untouched,
-- time functions read the host clock, and getenv is read-only over a fixed
-- allowlist. Process and filesystem entries never make the copy, so os.exit,
-- os.remove and os.rename stay exactly as sandboxed as Roblox leaves them.
local function game_os_library()
    local ok, renv = pcall(getrenv)
    if ok and type(renv) == "table" and type(renv.os) == "table" then return renv.os end
    return os
end
local stock_os = game_os_library()
local stock_time = stock_os.time
local stock_date = stock_os.date
local stock_clock = stock_os.clock

local function floor_div(numerator, denominator)
    return math.floor(numerator / denominator)
end

-- C casts time_t arguments by truncation toward zero; whole seconds keep the
-- calendar math identical to the VM's own os.date.
local function whole_seconds(value)
    if value >= 0 then return math.floor(value) end
    return math.ceil(value)
end

-- Howard Hinnant's civil-date algorithms: exact for negative years, where the
-- VM's Julian-day os.time table path gives up and returns nil.
local function days_from_civil(year, month, day)
    if month <= 2 then year -= 1 end
    local era = floor_div(year, 400)
    local year_of_era = year - era * 400
    local shifted_month = (month + 9) % 12
    local day_of_year = floor_div(153 * shifted_month + 2, 5) + day - 1
    local day_of_era = year_of_era * 365 + floor_div(year_of_era, 4)
        - floor_div(year_of_era, 100) + day_of_year
    return era * 146097 + day_of_era - 719468
end

local function civil_from_days(days)
    local shifted = days + 719468
    local era = floor_div(shifted, 146097)
    local day_of_era = shifted - era * 146097
    local year_of_era = floor_div(day_of_era - floor_div(day_of_era, 1460)
        + floor_div(day_of_era, 36524) - floor_div(day_of_era, 146096), 365)
    local year = year_of_era + era * 400
    local day_of_year = day_of_era - (365 * year_of_era + floor_div(year_of_era, 4)
        - floor_div(year_of_era, 100))
    local shifted_month = floor_div(5 * day_of_year + 2, 153)
    local day = day_of_year - floor_div(153 * shifted_month + 2, 5) + 1
    local month = shifted_month < 10 and shifted_month + 3 or shifted_month - 9
    if month <= 2 then year += 1 end
    return year, month, day
end

local function utc_parts(seconds)
    local whole = whole_seconds(seconds)
    local days = floor_div(whole, 86400)
    local remainder = whole - days * 86400
    local year, month, day = civil_from_days(days)
    return {
        year = year, month = month, day = day,
        hour = floor_div(remainder, 3600),
        min = floor_div(remainder % 3600, 60),
        sec = remainder % 60,
        wday = (days + 4) % 7 + 1,
        yday = days - days_from_civil(year, 1, 1) + 1,
        isdst = false,
    }
end

-- Normalizes out-of-range fields (month 13, day 32) the way mktime does.
local function epoch_from_parts(parts)
    local total_months = parts.year * 12 + parts.month - 1
    local year = floor_div(total_months, 12)
    local month = total_months - year * 12 + 1
    local days = days_from_civil(year, month, 1) + parts.day - 1
    return whole_seconds(days * 86400 + parts.hour * 3600 + parts.min * 60 + parts.sec)
end

-- Seconds east of UTC at an instant, taken from the host's localtime so the
-- platform timezone database, DST rules included, supplies the answer.
local function local_offset(seconds)
    if type(stock_date) ~= "function" then return nil end
    local ok, parts = pcall(stock_date, "*t", seconds)
    if not ok or type(parts) ~= "table" then return nil end
    local offset = epoch_from_parts(parts) - epoch_from_parts(utc_parts(seconds))
    if offset ~= offset then return nil end
    return offset
end

local function local_parts(seconds)
    if type(stock_date) == "function" then
        local ok, parts = pcall(stock_date, "*t", seconds)
        if ok and type(parts) == "table" then return parts end
    end
    -- Windows localtime refuses pre-epoch instants; borrow the offset from the
    -- nearest representable one so the broken-down fields still exist.
    local offset = local_offset(seconds) or local_offset(math.max(seconds, 0)) or 0
    local parts = utc_parts(seconds + offset)
    parts.isdst = false
    return parts
end

local function wall_seconds()
    if type(stock_time) == "function" then
        local ok, value = pcall(stock_time)
        if ok and type(value) == "number" and value == value then return value end
    end
    local ok, value = pcall(function() return DateTime.now().UnixTimestampMillis / 1000 end)
    if ok and type(value) == "number" and value == value then return value end
    return 0
end

local function date_field(value, name, default)
    local field = value[name]
    if field ~= nil then
        local number = tonumber(field)
        if number ~= nil then return number end
    end
    if default == nil then error("field '" .. name .. "' missing in date table", 3) end
    return default
end

local FORMAT_SPECIFIERS = "aAbBcdHIjmMpSUwWxXyYzZ%"
local function validate_time_format(format)
    local index = 1
    while index <= #format do
        if string.sub(format, index, index) == "%" then
            local specifier = string.sub(format, index + 1, index + 1)
            if specifier ~= "" and not string.find(FORMAT_SPECIFIERS, specifier, 1, true) then
                error("bad argument #1 to 'date' (invalid conversion specifier)", 2)
            end
            index += 2
        else
            index += 1
        end
    end
end

local WEEKDAY_SHORT = { "Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat" }
local WEEKDAY_LONG = { "Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday" }
local MONTH_SHORT = { "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec" }
local MONTH_LONG = { "January", "February", "March", "April", "May", "June", "July",
    "August", "September", "October", "November", "December" }

local function zero_pad(value, width)
    local text = tostring(math.abs(whole_seconds(value)))
    while #text < width do text = "0" .. text end
    return (value < 0 and "-" or "") .. text
end

local function space_pad(value, width)
    local text = tostring(whole_seconds(value))
    while #text < width do text = " " .. text end
    return text
end

-- C-locale strftime for the specifiers the VM accepts, used only when the host
-- cannot format an instant itself (pre-epoch local times on Windows).
local function format_time(format, parts, zone_name, zone_offset)
    local output = {}
    local function append(text) output[#output + 1] = text end
    local index = 1
    while index <= #format do
        local char = string.sub(format, index, index)
        if char ~= "%" then
            append(char)
            index += 1
        else
            local specifier = string.sub(format, index + 1, index + 1)
            index += 2
            if specifier == "a" then append(WEEKDAY_SHORT[parts.wday])
            elseif specifier == "A" then append(WEEKDAY_LONG[parts.wday])
            elseif specifier == "b" then append(MONTH_SHORT[parts.month])
            elseif specifier == "B" then append(MONTH_LONG[parts.month])
            elseif specifier == "c" then
                append(format_time("%a %b %e %H:%M:%S %Y", parts, zone_name, zone_offset))
            elseif specifier == "d" then append(zero_pad(parts.day, 2))
            elseif specifier == "e" then append(space_pad(parts.day, 2))
            elseif specifier == "H" then append(zero_pad(parts.hour, 2))
            elseif specifier == "I" then
                local hour = parts.hour % 12
                append(zero_pad(hour == 0 and 12 or hour, 2))
            elseif specifier == "j" then append(zero_pad(parts.yday, 3))
            elseif specifier == "m" then append(zero_pad(parts.month, 2))
            elseif specifier == "M" then append(zero_pad(parts.min, 2))
            elseif specifier == "p" then append(parts.hour < 12 and "AM" or "PM")
            elseif specifier == "S" then append(zero_pad(parts.sec, 2))
            elseif specifier == "U" then
                append(zero_pad(floor_div(parts.yday + 7 - parts.wday, 7), 2))
            elseif specifier == "w" then append(tostring(parts.wday - 1))
            elseif specifier == "W" then
                append(zero_pad(floor_div(parts.yday + 7 - (parts.wday + 5) % 7, 7), 2))
            elseif specifier == "x" then append(format_time("%m/%d/%y", parts, zone_name, zone_offset))
            elseif specifier == "X" then append(format_time("%H:%M:%S", parts, zone_name, zone_offset))
            elseif specifier == "y" then append(zero_pad(parts.year % 100, 2))
            elseif specifier == "Y" then append(zero_pad(parts.year, 4))
            elseif specifier == "z" then
                local sign = zone_offset < 0 and "-" or "+"
                local magnitude = math.abs(zone_offset)
                append(sign .. zero_pad(floor_div(magnitude, 3600), 2)
                    .. zero_pad(floor_div(magnitude % 3600, 60), 2))
            elseif specifier == "Z" then append(zone_name)
            elseif specifier == "%" then append("%")
            elseif specifier == "" then append("%")
            else append("%" .. specifier) end
        end
    end
    return table.concat(output)
end

local executor_os = {}
executor_os.time = function(value)
    if value == nil then return wall_seconds() end
    if type(value) ~= "table" then
        error("bad argument #1 to 'time' (table expected, got " .. type(value) .. ")", 2)
    end
    -- Luau reads the table as UTC, so isdst carries no meaning here.
    return epoch_from_parts({
        year = date_field(value, "year"),
        month = date_field(value, "month"),
        day = date_field(value, "day"),
        hour = date_field(value, "hour", 12),
        min = date_field(value, "min", 0),
        sec = date_field(value, "sec", 0),
    })
end
executor_os.date = function(format, value)
    if format == nil then format = "%c" end
    if type(format) ~= "string" then
        error("bad argument #1 to 'date' (string expected, got " .. type(format) .. ")", 2)
    end
    if value == nil then value = executor_os.time() end
    if type(value) ~= "number" then
        error("bad argument #2 to 'date' (number expected, got " .. type(value) .. ")", 2)
    end
    local utc = false
    if string.sub(format, 1, 1) == "!" then
        utc = true
        format = string.sub(format, 2)
    end
    if format == "*t" then
        return utc and utc_parts(value) or local_parts(value)
    end
    validate_time_format(format)
    if type(stock_date) == "function" then
        local ok, text = pcall(stock_date, utc and "!" .. format or format, value)
        if ok and type(text) == "string" then return text end
    end
    local parts = utc and utc_parts(value) or local_parts(value)
    local offset = utc and 0 or (local_offset(value) or 0)
    return format_time(format, parts, utc and "UTC" or "", offset)
end
local last_clock = 0
executor_os.clock = function()
    local seconds
    if type(stock_clock) == "function" then
        local ok, value = pcall(stock_clock)
        if ok and type(value) == "number" and value == value then seconds = value end
    end
    if seconds == nil then
        local ok, value = pcall(function() return DateTime.now().UnixTimestampMillis / 1000 end)
        if ok and type(value) == "number" and value == value then seconds = value end
    end
    if seconds == nil then seconds = last_clock end
    if seconds < last_clock then seconds = last_clock end
    last_clock = seconds
    return seconds
end
local function number_argument(value, position, name)
    if type(value) == "number" then return value end
    if type(value) == "string" then
        local number = tonumber(value)
        if number ~= nil then return number end
    end
    error("bad argument #" .. position .. " to '" .. name .. "' (number expected, got "
        .. type(value) .. ")", 3)
end
executor_os.difftime = function(t2, t1)
    local first = number_argument(t2, 1, "difftime")
    local second = t1 == nil and 0 or number_argument(t1, 2, "difftime")
    return first - second
end
local ENVIRONMENT_NAMES = {
    "USERNAME", "USERPROFILE", "HOMEDRIVE", "HOMEPATH", "TEMP", "TMP",
    "SystemRoot", "windir", "COMPUTERNAME", "NUMBER_OF_PROCESSORS",
    "PROCESSOR_ARCHITECTURE", "OS", "LANG", "TZ",
}
local function allowed_environment_name(name)
    local lowered = string.lower(name)
    for _, allowed in ipairs(ENVIRONMENT_NAMES) do
        if string.lower(allowed) == lowered then return allowed end
    end
    return nil
end
executor_os.getenv = function(name)
    if type(name) ~= "string" then
        error("bad argument #1 to 'getenv' (string expected, got " .. type(name) .. ")", 2)
    end
    local allowed = allowed_environment_name(name)
    if allowed == nil then return nil end
    local provider = rawget(getgenv(), "__synx_os_getenv_raw")
    if type(provider) ~= "function" then return nil end
    local ok, value = pcall(provider, allowed)
    if ok and type(value) == "string" then return value end
    return nil
end
rawset(getgenv(), "os", executor_os)

-- @wrapper origin.WRAPPER
local native_origin, raw_clone, wrap = isexecutorclosure, clonefunction, newcclosure
local clones = setmetatable({}, { __mode = "k" })
clonefunction = wrap(function(source)
    local result = raw_clone(source)
    if type(result) == "function" then clones[result] = true end
    return result
end)
isexecutorclosure = wrap(function(value)
    return type(value) == "function" and (clones[value] == true or native_origin(value))
end)
checkclosure, isourclosure = isexecutorclosure, isexecutorclosure

-- @wrapper replication.WRAPPER
local replicate = __synx_replicatesignal_raw
assert(type(replicate) == "function", "signal replication provider is unavailable")
function replicatesignal(signal, ...)
    assert(typeof(signal) == "RBXScriptSignal", "replicatesignal expects an RBXScriptSignal")
    local accepted, reason = replicate(signal, ...)
    if accepted ~= true then error(reason or "replicatesignal: native dispatch failed", 2) end
end

-- @wrapper script_bytecode.WRAPPER
local raw_getscriptbytecode = __synx_getscriptbytecode_raw
local raw_getscriptclosure = __synx_getscriptclosure_raw
function getscriptbytecode(script)
    local bytes, reason = raw_getscriptbytecode(script)
    assert(bytes ~= nil, reason or "script bytecode unavailable")
    return bytes
end
dumpstring = getscriptbytecode

function getscripthash(script)
    assert(typeof(script) == "Instance" and
        (script:IsA("LocalScript") or script:IsA("ModuleScript") or script:IsA("Script")),
        "getscripthash expects a Script Instance")
    local readable, source = pcall(function() return script.Source end)
    if readable and type(source) == "string" and #source > 0 then
        return crypt.hash(source, "sha384")
    end
    local bytecode = raw_getscriptbytecode(script)
    if bytecode ~= nil then
        return crypt.hash(bytecode, "sha384")
    end
    return nil
end

function getscriptclosure(script)
    local closure, reason = raw_getscriptclosure(script)
    assert(closure ~= nil, reason or "script closure unavailable")
    local class = typeof(script) == "Instance" and script.ClassName or nil
    local ok, environment
    if class == "ModuleScript" then
        ok, environment = pcall(getmenv, script)
    elseif class == "LocalScript" or class == "Script" then
        ok, environment = pcall(getsenv, script)
    end
    if not ok or type(environment) ~= "table" or environment.script ~= script then
        environment = { script = script }
        local renv_ok, renv = pcall(getrenv)
        if renv_ok and type(renv) == "table" then
            setmetatable(environment, { __index = renv })
        end
    end
    setfenv(closure, environment)
    return closure
end
getscriptfunction = getscriptclosure

-- @wrapper signal.WRAPPER
local raw_task_spawn = task.spawn
-- Engine-invoked signal callbacks run outside the task proxy. Wrap only the
-- callbacks executor code connects so their errors reach the error ring.
local guarded_signal_callbacks = setmetatable({}, { __mode = "k" })
local original_signal_callbacks = setmetatable({}, { __mode = "k" })
local function report_signal_callback(failure)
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
local function guard_signal_callback(callback)
    if type(callback) ~= "function" then return callback end
    local guarded = guarded_signal_callbacks[callback]
    if guarded ~= nil then return guarded end
    guarded = function(...)
        return xpcall(callback, report_signal_callback, ...)
    end
    guarded_signal_callbacks[callback] = guarded
    original_signal_callbacks[guarded] = callback
    return guarded
end
local function executor_caller()
    local caller = checkcaller
    if type(caller) ~= "function" then return false end
    local ok, value = pcall(caller)
    return ok and value == true
end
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
local raw_getconnections = __synx_signal_connections_raw
local raw_setconnectionenabled = __synx_signal_setenabled_raw
local raw_setnodeenabled = __synx_signal_setenabled_node_raw
local raw_detachwait = __synx_signal_detach_wait_raw
local raw_owner_actor = __synx_signal_owner_actor_raw
local connection_nodes = setmetatable({}, { __mode = "k" })
local ACTOR_SIGNAL_DISPATCH_SOURCE = [=[
local packed = table.pack(...)
local nodes = packed[1]
local registry = getreg()
for _, node in ipairs(nodes) do
    local tref, fref, waiter, enabled, same = __synx_signal_node_refs_raw(node)
    if same == true and enabled == true then
        if waiter == true then
            if type(tref) == "number" and __synx_signal_detach_node_raw(node) then
                local target = registry[tref]
                if type(target) == "thread" then
                    task.spawn(target, table.unpack(packed, 2, packed.n))
                end
            end
        elseif type(fref) == "number" then
            local callback = registry[fref]
            if type(callback) == "function" then
                task.spawn(callback, table.unpack(packed, 2, packed.n))
            end
        end
    end
end
]=]

function getconnections(signal)
    local raw = raw_getconnections(signal)
    if raw == nil then
        error("getconnections: this signal class is not verified in this build", 2)
    end
    local registry = getreg()
    local result = {}
    for _, row in ipairs(raw) do
        local foreign = row[3] == true
        local native = row[4]
        local waiter = row[6] == 1
        local node = row[7]
        local thread = (not foreign and row[1] ~= 0) and registry[row[1]] or nil
        local callback = (not foreign and row[2] ~= 0) and registry[row[2]] or nil
        local connection = {
            Enabled = row[5] == true,
            ForeignState = foreign,
            LuaConnection = row[1] ~= 0 and row[2] ~= 0,
            Function = typeof(callback) == "function"
                and (original_signal_callbacks[callback] or callback) or nil,
            Thread = typeof(thread) == "thread" and thread or nil,
        }
        local disconnected = false
        if waiter then
            function connection:Disable()
                if disconnected then return end
                assert(type(node) == "number" and raw_setnodeenabled(signal, node, false),
                    "connection could not be disabled")
                self.Enabled = false
            end
            function connection:Enable()
                assert(not disconnected, "disconnected connection cannot be enabled")
                assert(type(node) == "number" and raw_setnodeenabled(signal, node, true),
                    "connection could not be enabled")
                self.Enabled = true
            end
            function connection:Disconnect()
                if disconnected then return end
                if type(node) == "number" then raw_detachwait(signal, node) end
                disconnected = true
                self.Enabled = false
            end
            function connection:Fire(...)
                if disconnected or not self.Enabled or self.ForeignState then return end
                local target = self.Thread
                if type(target) ~= "thread" then return end
                assert(type(node) == "number" and raw_detachwait(signal, node),
                    "waiter could not be detached")
                disconnected = true
                self.Enabled = false
                raw_task_spawn(target, ...)
            end
            function connection:Defer(...)
                if disconnected or not self.Enabled or self.ForeignState then return end
                local target = self.Thread
                if type(target) ~= "thread" then return end
                local arguments = table.pack(...)
                assert(type(node) == "number" and raw_detachwait(signal, node),
                    "waiter could not be detached")
                disconnected = true
                self.Enabled = false
                task.defer(function()
                    raw_task_spawn(target, table.unpack(arguments, 1, arguments.n))
                end)
            end
        else
            function connection:Disable()
                if disconnected then return end
                assert(native ~= nil, "connection has no verified native handle")
                assert(raw_setconnectionenabled(signal, native, false),
                    "connection could not be disabled")
                self.Enabled = false
            end
            function connection:Enable()
                assert(not disconnected, "disconnected connection cannot be enabled")
                assert(native ~= nil, "connection has no verified native handle")
                assert(raw_setconnectionenabled(signal, native, true),
                    "connection could not be enabled")
                self.Enabled = true
            end
            function connection:Disconnect()
                if disconnected then return end
                assert(native ~= nil, "connection has no verified native handle")
                local current = raw_getconnections(signal)
                assert(current ~= nil, "connection membership could not be verified")
                local linked = false
                for _, item in ipairs(current) do
                    if item[4] == native then linked = true break end
                end
                if linked then
                    -- Another wrapper can disable this node. Cached Enabled and
                    -- native.Connected both fail to distinguish that from unlinking.
                    assert(raw_setconnectionenabled(signal, native, true),
                        "connection could not be disconnected")
                    native:Disconnect()
                end
                disconnected = true
                self.Enabled = false
            end
            if typeof(callback) == "function" then
                function connection:Fire(...)
                    return callback(...)
                end
                function connection:Defer(...)
                    return task.defer(callback, ...)
                end
            end
        end
        connection_nodes[connection] = node
        result[#result + 1] = connection
    end
    return result
end

local function dispatch_foreign_signal_connections(signal, connections, arguments)
    if type(raw_owner_actor) ~= "function" then return end
    local environment = getgenv()
    local runner = rawget(environment, "run_on_actor") or run_on_actor
    if type(runner) ~= "function" then return end
    local passes = {}
    for _, connection in ipairs(connections) do
        if connection.Enabled == true and connection.ForeignState == true then
            local node = connection_nodes[connection]
            if type(node) == "number" then
                local ok, actor = pcall(raw_owner_actor, signal, node)
                if ok and typeof(actor) == "Instance" then
                    local entry = passes[actor]
                    if entry == nil then
                        entry = {}
                        passes[actor] = entry
                    end
                    entry[#entry + 1] = node
                end
            end
        end
    end
    for actor, nodes in pairs(passes) do
        local pass = table.pack(nodes, table.unpack(arguments, 1, arguments.n))
        pcall(runner, actor, ACTOR_SIGNAL_DISPATCH_SOURCE,
            table.unpack(pass, 1, pass.n))
    end
end

function firesignal(signal, ...)
    assert(typeof(signal) == "RBXScriptSignal", "firesignal expects an RBXScriptSignal")
    local arguments = table.pack(...)
    local connections = getconnections(signal)
    for _, connection in ipairs(connections) do
        if connection.Enabled == true and connection.ForeignState == false then
            if type(connection.Function) == "function" then
                task.spawn(connection.Function, table.unpack(arguments, 1, arguments.n))
            elseif type(connection.Thread) == "thread" then
                pcall(function()
                    connection:Fire(table.unpack(arguments, 1, arguments.n))
                end)
            end
        end
    end
    dispatch_foreign_signal_connections(signal, connections, arguments)
end

-- @wrapper teleport.WRAPPER
local native_queue_on_teleport = __synx_queue_on_teleport_raw
local native_clear_queue_on_teleport = __synx_clear_queue_on_teleport_raw
function queue_on_teleport(source)
    local ok, reason = native_queue_on_teleport(source)
    assert(ok, reason or "queue_on_teleport is unavailable")
end
queueonteleport, queue_teleport, queueteleport = queue_on_teleport, queue_on_teleport, queue_on_teleport
function clearqueueonteleport()
    local ok, reason = native_clear_queue_on_teleport()
    assert(ok, reason or "clearqueueonteleport is unavailable")
end
clear_teleport_queue, clearteleportqueue = clearqueueonteleport, clearqueueonteleport

-- @wrapper websocket.WRAPPER
WebSocket = WebSocket or {}

local function signal()
    local listeners = {}
    local event = {}
    local function connect(callback, once)
        assert(type(callback) == "function", "Connect expects a function")
        local record = { callback = callback, once = once }
        local connection = { Connected = true }
        function connection:Disconnect()
            self.Connected = false
            listeners[record] = nil
        end
        record.connection = connection
        listeners[record] = true
        return connection
    end
    function event:Connect(callback) return connect(callback, false) end
    function event:Once(callback) return connect(callback, true) end
    function event:Wait()
        assert(coroutine.isyieldable(), "Wait requires a yieldable thread")
        local waiting = coroutine.running()
        self:Once(function(...) task.spawn(waiting, ...) end)
        return coroutine.yield()
    end
    return event, function(...)
        local pending = {}
        for record in pairs(listeners) do pending[#pending + 1] = record end
        for _, record in ipairs(pending) do
            if record.connection.Connected then
                                                                              
                                                                                
                if record.once then record.connection:Disconnect() end
                task.spawn(record.callback, ...)
            end
        end
    end
end

function WebSocket.connect(url)
    assert(type(url) == "string", "WebSocket.connect expects a URL")
    local id, err = __synx_ws_connect(url)
    assert(id, err)
    local on_message, fire_message = signal()
    local on_close, fire_close = signal()
    local socket = { OnMessage = on_message, OnClose = on_close }
    local closed = false
    local closing = false
    function socket:Send(message, is_binary)
        assert(not closed and not closing, "WebSocket is closed")
        assert(type(message) == "string", "Send expects a string")
        local ok, reason = __synx_ws_send(id, message, is_binary == true)
        assert(ok, reason)
    end
    function socket:Close()
        if closed or closing then return end
        closing = true
        __synx_ws_close(id)
    end
    task.spawn(function()
        while not closed do
            local kind, payload = __synx_ws_poll(id)
            if kind == 1 then
                fire_message(payload)
            elseif kind == 2 then
                closed = true
                fire_close()
                break
            else
                task.wait(0.03)
            end
        end
    end)
    return socket
end
websocket = WebSocket
rawset(getgenv(), "websocket", WebSocket)

-- @wrapper regex.WRAPPER
local raw_validate = __synapse_regex_validate_raw
local raw_match = __synapse_regex_match_raw
local raw_replace = __synapse_regex_replace_raw
local raw_escape = __synapse_regex_escape_raw

local Methods = {}
function Methods:Match(text)
    assert(type(text) == "string", "Regex:Match expects text")
    local results = table.pack(raw_match(self.Pattern, text))
    if results[1] == nil then error(results[2] or "Regex:Match failed", 2) end
    if results[1] == false then return nil end
    local captures = {}
    for index = 2, results.n do captures[index - 1] = results[index] end
    return {Captures = captures}
end
function Methods:Replace(text, replacement)
    assert(type(text) == "string" and type(replacement) == "string",
        "Regex:Replace expects text and replacement")
    local result, reason = raw_replace(self.Pattern, text, replacement)
    if result == nil then error(reason or "Regex:Replace failed", 2) end
    return result
end

Regex = {}
function Regex.new(pattern)
    assert(type(pattern) == "string", "Regex.new expects a pattern")
    local valid, reason = raw_validate(pattern)
    if not valid then error(reason or "invalid regex pattern", 2) end
    return setmetatable({Pattern = pattern}, {__index = Methods})
end
function Regex.Escape(text)
    assert(type(text) == "string", "Regex.Escape expects text")
    local result, reason = raw_escape(text)
    if result == nil then error(reason or "Regex.Escape failed", 2) end
    return result
end

-- @wrapper proto_hook.WRAPPER
local adopt_raw = __synapse_adopt_proto_guard_raw
local key_raw = __synapse_proto_identity_raw
local hook_raw = __synapse_hookproto_raw
local hooked_raw = __synapse_isprotohooked_raw
local restore_raw = __synapse_restoreproto_raw
local codehash_raw = __synx_debug_codehash_raw
local environment = getgenv()
local parents = setmetatable({}, { __mode = "k" })
local proxies = rawget(environment, "__synapse_proto_proxies")
if type(proxies) ~= "table" then
    proxies = setmetatable({}, { __mode = "k" })
    rawset(environment, "__synapse_proto_proxies", proxies)
end
local previous_getproto, previous_getprotos = debug.getproto, debug.getprotos
local function proxy_guard(proto)
    local entry = parents[proto]
    return entry and entry.guard or proto
end
local function protect(fn, raw)
    if type(fn) ~= "function" or type(raw) ~= "function" then return raw end
    -- Capture the parameter so the optimizer cannot fold this into one shared closure.
    local guard = function()
        if raw == nil then return end
        error("attempt to call an inactive prototype", 2)
    end
    assert(adopt_raw(guard, raw), "debug.getproto: could not protect inspection closure")
    local original_name = debug.info(raw, "n")
    if type(original_name) == "string" and original_name ~= "" and type(debug.setinfo) == "function" then
        pcall(debug.setinfo, guard, { name = original_name })
    end
    local code_hash = 0
    if type(codehash_raw) == "function" then
        local ok, value = pcall(codehash_raw, raw)
        if ok and type(value) == "number" then code_hash = value end
    end
    local proxy = newproxy(true)
    local meta = getmetatable(proxy)
    local entry = {
        parent = fn, source = raw, guard = guard, name = original_name,
        codehash = code_hash, proxy = proxy,
    }
    meta.__call = function() return end
    meta.__index = function(_, key)
        if key == "CodeHash" then return entry.codehash end
        return nil
    end
    meta.__tostring = function() return "ProtoProxy" end
    parents[proxy] = entry
    proxies[proxy] = entry
    return proxy
end
debug.getproto = function(fn, index, active)
    local value = previous_getproto(fn, index, active)
    if active then return value end
    return protect(fn, value)
end
debug.getprotos = function(fn)
    local values = previous_getprotos(fn)
    for index, value in ipairs(values) do values[index] = protect(fn, value) end
    return values
end
getproto, getprotos = debug.getproto, debug.getprotos
local roots = rawget(environment, "__synapse_proto_hook_roots_v1")
if type(roots) ~= "table" then roots = {}; rawset(environment, "__synapse_proto_hook_roots_v1", roots) end
function hookproto(proto, replacement)
    local owner = parents[proto]
    if owner == nil then error("hookproto expects a debug.getproto result", 2) end
    local key, reason = key_raw(owner.guard)
    if key == nil then error(reason or "hookproto expects a debug.getproto result", 2) end
    local previous = roots[key]
    roots[key] = { proto, replacement, owner.parent, owner.source }
    local hooked, failure = hook_raw(owner.guard, replacement)
    if not hooked then roots[key] = previous; error(failure or "hookproto failed", 2) end
    return true
end
function isprotohooked(proto)
    local owner = parents[proto]
    if owner == nil then return false end
    return hooked_raw(owner.guard)
end
function restoreproto(proto)
    local owner = parents[proto]
    if owner == nil then error("restoreproto expects a debug.getproto result", 2) end
    local key, reason = key_raw(owner.guard)
    if key == nil then error(reason or "restoreproto expects a debug.getproto result", 2) end
    local restored, failure = restore_raw(owner.guard)
    if not restored then error(failure or "restoreproto failed", 2) end
    roots[key] = nil
    return true
end

local protected_functions = rawget(getgenv(), "__synx_protected_functions_table")
if type(protected_functions) ~= "table" then
    protected_functions = setmetatable({}, { __mode = "k" })
end
local call_original_fn = rawget(getgenv(), "__synx_call_original_function")
if type(call_original_fn) ~= "function" then
    call_original_fn = function(fn) return fn end
end

local function clone_original_value(value)
    if type(value) ~= "function" then return value end
    local ok, cloned = pcall(clonefunction, value)
    if ok and type(cloned) == "function" then
        protected_functions[cloned] = true
        return cloned
    end
    return value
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
                    if type(value) == "function" then
                        copy[key] = clone_original_value(value)
                    elseif type(value) == "string" or type(value) == "number"
                        or type(value) == "boolean" then
                        copy[key] = value
                    end
                end
            end
        end
    end
    for key, value in pairs(source) do
        local kind = type(value)
        if kind == "function" then
            copy[key] = clone_original_value(value)
        elseif kind == "string" or kind == "number" or kind == "boolean" then
            copy[key] = value
        end
    end
    pcall(table.freeze, copy)
    return copy
end

local raw_typeof = typeof
local instance_proxies = setmetatable({}, { __mode = "k" })
local proxy_targets = setmetatable({}, { __mode = "k" })
local function typeof_impl(value)
    if type(value) == "table" and instance_proxies[value] then return "Instance" end
    if type(value) == "userdata" then
        local proxies = rawget(getgenv(), "__synapse_proto_proxies")
        if type(proxies) == "table" and rawget(proxies, value) ~= nil then return "ProtoProxy" end
    end
    return raw_typeof(value)
end
typeof = newcclosure(typeof_impl, "typeof")

local raw_getthreadidentity = getthreadidentity
local raw_setthreadidentity = setthreadidentity
local raw_checkcaller = checkcaller
local raw_getcallingscript = getcallingscript
local raw_getscriptfromthread = getscriptfromthread
local raw_gettenv = gettenv
local raw_get_thread_identity_thread = rawget(getgenv(), "__synapse_getthreadidentity_thread_raw")
local trampoline_shared = rawget(getgenv(), "__synx_trampoline_shared")
if type(trampoline_shared) ~= "table" then
    trampoline_shared = {}
    rawset(getgenv(), "__synx_trampoline_shared", trampoline_shared)
end
local bind_getfenv_trampoline = rawget(getgenv(), "__synx_bind_getfenv_trampoline_raw")
if type(bind_getfenv_trampoline) == "function" then
    bind_getfenv_trampoline(trampoline_shared)
end
local raw_coroutine_running = coroutine.running
if type(trampoline_shared.threads) ~= "table" then
    trampoline_shared.threads = setmetatable({}, { __mode = "k" })
end
if type(trampoline_shared.active_for_thread) ~= "function" then
    trampoline_shared.active_for_thread = function()
        local thread = raw_coroutine_running()
        if thread ~= nil then return rawget(trampoline_shared.threads, thread) end
        return rawget(trampoline_shared, "active")
    end
end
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

local native_runonthread = runonthread
if type(native_runonthread) == "function" then
    function runonthread(thread, source)
        local ok, reason = native_runonthread(thread, source)
        if ok ~= true then error(reason or "runonthread failed", 2) end
        return true
    end
    run_on_thread = runonthread
end

local snapshot_names = {
    string = true, table = true, debug = true, task = true, math = true,
    os = true, coroutine = true, bit32 = true, buffer = true, utf8 = true,
}
local original_environment = {}
local function build_original_environment()
    local seen = {}
    local filled = {}
    local function merge(source)
        if type(source) ~= "table" then return end
        for key, value in pairs(source) do
            if type(key) == "string" and string.sub(key, 1, 2) ~= "__" and not filled[key] then
                local kind = type(value)
                if kind == "function" then
                    original_environment[key] = clone_original_value(value)
                    filled[key] = true
                elseif kind == "table" then
                    if snapshot_names[key] then
                        original_environment[key] = snapshot_table(value, seen)
                    else
                        original_environment[key] = value
                    end
                    filled[key] = true
                elseif kind == "string" or kind == "number" or kind == "boolean" then
                    original_environment[key] = value
                    filled[key] = true
                else
                    original_environment[key] = value
                    filled[key] = true
                end
            end
        end
    end
    merge(getgenv())
    merge(getrenv())
    original_environment.typeof = clone_original_value(raw_typeof)
end

local function raw_original_index(target, key)
    local metatable = getrawmetatable(target)
    if type(metatable) == "table" then
        local indexer = rawget(metatable, "__index")
        if type(indexer) == "function" then
            local callable = call_original_fn(indexer)
            return callable(target, key)
        elseif type(indexer) == "table" then
            return indexer[key]
        end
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
                    local callable = call_original_fn(value)
                    return callable(actual, ...)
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
            local metatable = getrawmetatable(target)
            local indexer = type(metatable) == "table" and rawget(metatable, "__index") or nil
            if type(indexer) == "function" then
                local callable = call_original_fn(indexer)
                return callable(target, key)
            elseif type(indexer) == "table" then
                return indexer[key]
            end
            return target[key]
        end,
        __newindex = function() error("the original environment proxy is read-only", 2) end,
    })
    return proxy
end
local function GetOriginalEnv(...)
    if select("#", ...) == 0 then return original_environment end
    local object = ...
    if object == nil then return original_environment end
    local kind = typeof(object)
    if kind == "Instance" then return make_original_instance_proxy(object) end
    if type(object) == "table" then return make_original_table_proxy(object) end
    error("getoriginalenv expects an Instance or table", 2)
end
protected_functions[GetOriginalEnv] = true
original_environment.getoriginalenv = GetOriginalEnv
build_original_environment()
pcall(table.freeze, original_environment)

do
    local genv = getgenv()
    local mt = getmetatable(genv)
    if type(mt) ~= "table" then
        mt = {}
        setmetatable(genv, mt)
    end
    local previous_index = rawget(mt, "__index")
    local lookup_meta = nil
    if type(previous_index) == "function" or type(previous_index) == "table" then
        lookup_meta = { __index = previous_index }
    end
    local lookup = setmetatable({ getoriginalenv = GetOriginalEnv }, lookup_meta)
    rawset(mt, "__index", lookup)
    local previous_newindex = rawget(mt, "__newindex")
    if not rawget(mt, "__synx_getoriginalenv_guard") then
        rawset(mt, "__synx_getoriginalenv_guard", true)
        rawset(mt, "__newindex", function(table_, key, value)
            if key == "getoriginalenv" then
                error("getoriginalenv cannot be replaced", 2)
            end
            if type(previous_newindex) == "function" then
                return previous_newindex(table_, key, value)
            end
            rawset(table_, key, value)
        end)
    end
end

do
    local syn = rawget(getgenv(), "syn")
    assert(type(syn) == "table", "syn namespace is unavailable")
    local value_typeof = typeof
    local compare_instances = __synapse_compareinstances_raw
    local invoke_trampoline = trampolinecall
    local raw_getsenv = getsenv
    local raw_getmenv = getmenv
    local raw_getfenv = getfenv
    local secure_loadstring = loadstring
    local secure_setstackhidden = setstackhidden

    local SEAL_PREFIX = "SYNSEAL1:"
    local SEAL_MAX_SOURCE = 1024 * 1024
    local SEAL_MAX_TOKEN = 2 * 1024 * 1024
    local SEAL_KEY = "lfM2V79GafknpNcdmnFFEGbCwtIjbEi9G/gWiBn2jjM="
    local seal_encrypt, seal_decrypt = crypt.encrypt, crypt.decrypt
    local seal_hmac, seal_random = crypt.hmac, crypt.generatebytes

    local function seal_equal(left, right)
        if type(left) ~= "string" or type(right) ~= "string" or #left ~= #right then return false end
        local difference = 0
        for index = 1, #left do
            difference = bit32.bor(difference,
                bit32.bxor(string.byte(left, index), string.byte(right, index)))
        end
        return difference == 0
    end

    local function create_secure_function(source)
        assert(type(source) == "string",
            "bad argument #1 to 'create_secure_function' (string expected, got " .. type(source) .. ")")
        assert(#source <= SEAL_MAX_SOURCE, "create_secure_function source exceeds 1 MiB")
        local iv = seal_random(16)
        local ciphertext, used_iv = seal_encrypt(source, SEAL_KEY, iv, "CTR")
        assert(type(ciphertext) == "string" and type(used_iv) == "string",
            "create_secure_function encryption failed")
        local tag = seal_hmac(SEAL_KEY, used_iv .. "." .. ciphertext, "sha256")
        return SEAL_PREFIX .. used_iv .. "." .. tag .. "." .. ciphertext
    end

    local function open_secure_function(sealed, operation)
        assert(type(sealed) == "string",
            "bad argument #1 to '" .. operation .. "' (string expected, got " .. type(sealed) .. ")")
        assert(#sealed <= SEAL_MAX_TOKEN, operation .. " code is too large")
        assert(string.sub(sealed, 1, #SEAL_PREFIX) == SEAL_PREFIX,
            operation .. " expects code created by syn.create_secure_function")
        local iv, tag, ciphertext = string.match(string.sub(sealed, #SEAL_PREFIX + 1),
            "^([%w%+/=]+)%.([%w%+/=]+)%.([%w%+/=]+)$")
        if iv == nil then error(operation .. " code is malformed", 2) end
        local expected = seal_hmac(SEAL_KEY, iv .. "." .. ciphertext, "sha256")
        if not seal_equal(expected, tag) then
            error(operation .. " code failed integrity verification", 2)
        end
        local ok, source = pcall(seal_decrypt, ciphertext, SEAL_KEY, iv, "CTR")
        if not ok or type(source) ~= "string" then
            error(operation .. " code could not be opened", 2)
        end
        if #source > SEAL_MAX_SOURCE then error(operation .. " source exceeds 1 MiB", 2) end
        return source
    end

    local function compile_secure_source(source)
        local compiled, reason = secure_loadstring(source, "=syn.secure")
        assert(type(compiled) == "function", reason or "secure function could not be compiled")
        if type(secure_setstackhidden) == "function" then
            pcall(secure_setstackhidden, compiled, true)
        end
        return compiled
    end

    local function run_secure_function(sealed)
        local compiled = compile_secure_source(open_secure_function(sealed, "run_secure_function"))
        compiled()
        return nil
    end

    local function secrun(value)
        if type(value) == "string" and string.sub(value, 1, #SEAL_PREFIX) == SEAL_PREFIX then
            return run_secure_function(value)
        end
        assert(type(value) == "string",
            "bad argument #1 to 'secrun' (string expected, got " .. type(value) .. ")")
        assert(#value <= SEAL_MAX_SOURCE, "secrun source exceeds 1 MiB")
        local compiled = compile_secure_source(value)
        compiled()
        return nil
    end

    local protect_state = nil

    local function same_instance(left, right)
        if rawequal(left, right) then return true end
        if value_typeof(left) ~= "Instance" or value_typeof(right) ~= "Instance" then return false end
        if type(compare_instances) == "function" then
            local ok, equal = pcall(compare_instances, left, right)
            return ok and equal == true
        end
        return left == right
    end

    local function ensure_protect_hook()
        if protect_state ~= nil then return protect_state end
        local state = { protected = {}, roots = {}, depth = 0 }
        local previous_namecall = nil
        local native_getnamecallmethod = getnamecallmethod
        local native_is_executor = checkcaller
        local hook_metamethod = hookmetamethod

        local function is_protected(instance)
            if state.protected[instance] == true then return true end
            for _, root in ipairs(state.roots) do
                if same_instance(root, instance) then return true end
            end
            return false
        end
        state.is_protected = is_protected

        local function is_hidden_root(instance)
            local current = instance
            local steps = 0
            while current ~= nil and steps < 4096 do
                if is_protected(current) then return true end
                local ok, parent = pcall(function() return current.Parent end)
                if not ok then break end
                current = parent
                steps += 1
            end
            return false
        end

        local function raw_children(instance)
            local ok, result = pcall(function() return instance:GetChildren() end)
            if ok and type(result) == "table" then return result end
            return {}
        end

        local function filter_children(list, root)
            if type(list) ~= "table" then return list end
            if is_hidden_root(root) then return {} end
            local output = table.create(#list)
            for index = 1, #list do
                local child = list[index]
                if not is_protected(child) then output[#output + 1] = child end
            end
            return output
        end

        local function filter_descendants(list, root)
            if type(list) ~= "table" then return list end
            if is_hidden_root(root) then return {} end
            local output = {}
            for index = 1, #list do
                local item = list[index]
                if not is_protected(item) then
                    local hidden = false
                    local ok, parent = pcall(function() return item.Parent end)
                    if ok then
                        local steps = 0
                        while parent ~= nil and steps < 4096 do
                            if same_instance(parent, root) then break end
                            if is_protected(parent) then hidden = true; break end
                            local next_ok, next_parent = pcall(function() return parent.Parent end)
                            if not next_ok then break end
                            parent = next_parent
                            steps += 1
                        end
                    end
                    if not hidden then output[#output + 1] = item end
                end
            end
            return output
        end

        local function find_descendant(root, matcher, recursive)
            if is_hidden_root(root) then return nil end
            local queue = raw_children(root)
            local index = 1
            while index <= #queue do
                local child = queue[index]
                index += 1
                if not is_protected(child) then
                    if matcher(child) then return child end
                    if recursive then
                        local children = raw_children(child)
                        for child_index = 1, #children do
                            queue[#queue + 1] = children[child_index]
                        end
                    end
                end
            end
            return nil
        end

        local function protected_namecall(self, ...)
            if state.depth > 0 or #state.roots == 0 then return previous_namecall(self, ...) end
            local method = native_getnamecallmethod()
            if method ~= "GetChildren" and method ~= "GetDescendants"
                and method ~= "FindFirstChild" and method ~= "FindFirstChildOfClass"
                and method ~= "FindFirstChildWhichIsA" then
                return previous_namecall(self, ...)
            end
            if native_is_executor() then return previous_namecall(self, ...) end
            if method == "GetChildren" or method == "GetDescendants" then
                local result = previous_namecall(self, ...)
                if method == "GetChildren" then return filter_children(result, self) end
                return filter_descendants(result, self)
            end
            local recursive
            local matcher
            if method == "FindFirstChild" then
                local name = ...
                if type(name) ~= "string" then return previous_namecall(self, ...) end
                if select("#", ...) >= 2 then
                    local flag = select(2, ...)
                    if flag ~= nil and type(flag) ~= "boolean" then return previous_namecall(self, ...) end
                    recursive = flag == true
                else
                    recursive = false
                end
                matcher = function(child) return child.Name == name end
            elseif method == "FindFirstChildOfClass" then
                local class_name = ...
                if type(class_name) ~= "string" then return previous_namecall(self, ...) end
                if select("#", ...) >= 2 then
                    local flag = select(2, ...)
                    if flag ~= nil and type(flag) ~= "boolean" then return previous_namecall(self, ...) end
                    recursive = flag == true
                else
                    recursive = false
                end
                matcher = function(child) return child.ClassName == class_name end
            elseif method == "FindFirstChildWhichIsA" then
                local class_name = ...
                if type(class_name) ~= "string" then return previous_namecall(self, ...) end
                if select("#", ...) >= 2 then
                    local flag = select(2, ...)
                    if flag ~= nil and type(flag) ~= "boolean" then return previous_namecall(self, ...) end
                    recursive = flag == true
                else
                    recursive = false
                end
                matcher = function(child) return child:IsA(class_name) == true end
            else
                return previous_namecall(self, ...)
            end
            state.depth += 1
            local results = table.pack(pcall(find_descendant, self, matcher, recursive))
            state.depth -= 1
            if not results[1] then error(results[2], 0) end
            return results[2]
        end

        local ok, hook_result = pcall(hook_metamethod, game, "__namecall", protected_namecall)
        if not ok then error(hook_result, 0) end
        previous_namecall = hook_result
        protect_state = state
        return state
    end

    local function protect_gui(gui)
        assert(value_typeof(gui) == "Instance",
            "bad argument #1 to 'protect_gui' (Instance expected, got " .. value_typeof(gui) .. ")")
        local state = protect_state or ensure_protect_hook()
        if state.is_protected(gui) then return nil end
        state.protected[gui] = true
        state.roots[#state.roots + 1] = gui
        return nil
    end

    local function unprotect_gui(gui)
        assert(value_typeof(gui) == "Instance",
            "bad argument #1 to 'unprotect_gui' (Instance expected, got " .. value_typeof(gui) .. ")")
        local state = protect_state
        if state == nil or not state.is_protected(gui) then
            error("bad argument #1 to 'unprotect_gui' (GUI is not protected)", 2)
        end
        local matching_keys = {}
        for key in pairs(state.protected) do
            if same_instance(key, gui) then matching_keys[#matching_keys + 1] = key end
        end
        for _, key in ipairs(matching_keys) do state.protected[key] = nil end
        state.protected[gui] = nil
        for index = #state.roots, 1, -1 do
            if same_instance(state.roots[index], gui) then table.remove(state.roots, index) end
        end
        return nil
    end

    local function script_environment_for(script)
        local class = script.ClassName
        local ok, environment
        if class == "ModuleScript" then
            ok, environment = pcall(raw_getmenv, script)
        else
            ok, environment = pcall(raw_getsenv, script)
        end
        if ok and type(environment) == "table" then return environment end
        return nil
    end

    local function script_line_limit(script)
        local ok, source = pcall(function() return script.Source end)
        if ok and type(source) == "string" then
            local count = 1
            for _ in string.gmatch(source, "\n") do count += 1 end
            return count
        end
        return 1000
    end

    local function secure_call(func, script_or_options, ...)
        assert(type(func) == "function",
            "bad argument #1 to 'secure_call' (function expected, got " .. type(func) .. ")")
        local script, environment, line_number
        if value_typeof(script_or_options) == "Instance" then
            script = script_or_options
        elseif type(script_or_options) == "table" then
            script = rawget(script_or_options, "Script")
            environment = rawget(script_or_options, "Environment")
            line_number = rawget(script_or_options, "LineNumber")
        else
            error("bad argument #2 to 'secure_call' (LocalScript, ModuleScript, or table expected, got "
                .. value_typeof(script_or_options) .. ")", 2)
        end
        assert(value_typeof(script) == "Instance",
            "bad argument #2 to 'secure_call' (Script must be an Instance)")
        local class = script.ClassName
        assert(class == "LocalScript" or class == "ModuleScript" or class == "Script",
            "bad argument #2 to 'secure_call' (LocalScript or ModuleScript expected, got "
            .. tostring(class) .. ")")
        if environment ~= nil then
            assert(type(environment) == "table", "secure_call Environment must be a table")
        else
            environment = script_environment_for(script)
            if environment == nil then
                local ok, fallback = pcall(raw_getfenv, func)
                if ok and type(fallback) == "table" then environment = fallback end
            end
        end
        if environment == nil then error("secure_call could not resolve the script environment", 2) end
        if line_number ~= nil then
            assert(type(line_number) == "number" and line_number == line_number
                and line_number == math.floor(line_number) and line_number >= 1
                and line_number <= 2147483647,
                "secure_call LineNumber must be a positive integer")
        else
            line_number = math.random(1, script_line_limit(script))
        end
        local results = table.pack(invoke_trampoline(func, {}, {
            script = script,
            env = environment,
            identity = 2,
            __line = line_number,
            __spoof_caller = true,
        }, ...))
        if not results[1] then error(results[2], 0) end
        return table.unpack(results, 2, results.n)
    end

    syn.secure_call = secure_call
    syn.protect_gui = protect_gui
    syn.unprotect_gui = unprotect_gui
    syn.create_secure_function = create_secure_function
    syn.run_secure_function = run_secure_function
    syn.secrun = secrun
    syn.run_secure_lua = run_secure_function
    syn.trampoline_call = invoke_trampoline
    syn.trampolinecall = invoke_trampoline
    syn.run_on_actor = function(...) return runonactor(...) end
    syn.create_comm_channel = function(...) return createcommchannel(...) end
    syn.get_comm_channel = function(...) return getcommchannel(...) end
    rawset(getgenv(), "syn", syn)
end

-- @wrapper actor.WRAPPER
local native_runonactor = runonactor
local native_getactorfromthread = getactorfromthread
local create_channel = createcommchannel
local active = {}
local retained_actors = setmetatable({}, { __mode = "k" })

local function close_job(job)
    if job.closed then return end
    job.closed = true
    active[job.thread] = nil
    if job.done_connection then pcall(function() job.done_connection:Disconnect() end) end
    if job.destroy_connection then pcall(function() job.destroy_connection:Disconnect() end) end
    if coroutine.status(job.thread) == "suspended" then coroutine.resume(job.thread) end
    pcall(function() job.channel:Destroy() end)
end

local function encode_runonactor_arguments(...)
    local args = table.pack(...)
    local instances = {}
    local instance_ids = {}
    local seen = {}
    local next_id = 1
    local encode_value
    local function instance_index(value)
        local id = instance_ids[value]
        if id == nil then
            id = #instances + 1
            instances[id] = value
            instance_ids[value] = id
        end
        return id
    end
    encode_value = function(value)
        local kind = type(value)
        if value == nil then return "z;" end
        if kind == "boolean" then return value and "b1;" or "b0;" end
        if kind == "number" then return "n" .. tostring(value) .. ";" end
        if kind == "string" then return "s" .. tostring(#value) .. ":" .. value end
        if kind == "table" then
            local id = seen[value]
            if id ~= nil then return "r" .. tostring(id) .. ";" end
            id = next_id
            next_id += 1
            seen[value] = id
            local entries = {}
            for key, item in pairs(value) do
                entries[#entries + 1] = key
                entries[#entries + 1] = item
            end
            local count = math.floor(#entries / 2)
            local parts = { "t", tostring(id), ",", tostring(count), "," }
            for index = 1, count do
                parts[#parts + 1] = encode_value(entries[index * 2 - 1])
                parts[#parts + 1] = encode_value(entries[index * 2])
            end
            return table.concat(parts)
        end
        if typeof(value) == "Instance" then
            return "i" .. tostring(instance_index(value)) .. ";"
        end
        error("runonactor cannot marshal argument of type " .. typeof(value))
    end
    local parts = { tostring(args.n), ";" }
    for index = 1, args.n do
        parts[#parts + 1] = encode_value(args[index])
    end
    return table.concat(parts), instances
end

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

local function run_bridge(actor, source, ...)
    if typeof(actor) ~= "Instance" or type(source) ~= "string" then
        return native_runonactor(actor, source, ...)
    end
    local actor_ok, actor_is = pcall(function() return actor:IsA("Actor") end)
    if not actor_ok or not actor_is then
        return native_runonactor(actor, source, ...)
    end
    if #source > 256 * 1024 then
        return nil, "runonactor source must be a string up to 256 KiB"
    end
    retained_actors[actor] = true

    -- Encode before allocating the channel/job so unsupported arguments
    -- cannot leak a BindableEvent, two connections, and an active job entry.
    local encoded_arguments, instances = encode_runonactor_arguments(...)
    if #instances > 62 then
        error("runonactor supports at most 62 distinct Instance arguments", 2)
    end

    local created, id, channel = pcall(create_channel)
    local channel_ok, channel_is = pcall(function()
        return typeof(channel) == "Instance" and channel:IsA("BindableEvent")
    end)
    if not created or type(id) ~= "number" or id % 1 ~= 0 or id < 1 or
        not channel_ok or not channel_is then
        error("runonactor could not create a communication channel: " .. tostring(id), 2)
    end

    local job = {actor = actor, channel = channel, closed = false}
    job.thread = coroutine.create(function()
        while not job.closed do coroutine.yield() end
    end)
    local started = coroutine.resume(job.thread)
    if not started then
        pcall(function() channel:Destroy() end)
        error("runonactor could not start its completion watcher", 2)
    end
    local connected, done_connection = pcall(function()
        return channel.Event:Connect(function() close_job(job) end)
    end)
    if not connected then
        close_job(job)
        error("runonactor could not connect its completion channel: " .. tostring(done_connection), 2)
    end
    job.done_connection = done_connection
    local watching, destroy_connection = pcall(function()
        return actor.Destroying:Connect(function() close_job(job) end)
    end)
    if not watching then
        close_job(job)
        error("runonactor could not watch the actor lifetime: " .. tostring(destroy_connection), 2)
    end
    job.destroy_connection = destroy_connection
    if not job.closed then active[job.thread] = job end
    local wrapped = ARGUMENT_DECODER ..
        "local __synx_bridge_decoded_arguments, __synx_bridge_decoded_count = " ..
        "__synx_bridge_decode_arguments(__synx_bridge_packed_arguments[1], __synx_bridge_packed_arguments)\n" ..
        "local __synx_bridge_channel = __synx_bridge_packed_arguments[__synx_bridge_packed_arguments.n]\n" ..
        "local __synx_bridge_actor_env = getgenv and getgenv() or getfenv(1)\n" ..
        "if type(__synx_bridge_actor_env) == 'table' then\n" ..
        "  local function __synx_actor_find_comm(id)\n" ..
        "    if type(id) ~= 'number' or id ~= id or id % 1 ~= 0 or id < 1 then return nil end\n" ..
        "    local storage = game:GetService('ReplicatedStorage')\n" ..
        "    local folder = storage:FindFirstChild('__SynapseXCommChannels_2_0')\n" ..
        "    if folder == nil then return nil end\n" ..
        "    local channel = folder:FindFirstChild(tostring(id))\n" ..
        "    if channel ~= nil and channel:IsA('BindableEvent') then return channel end\n" ..
        "    return nil\n" ..
        "  end\n" ..
        "  local function __synx_actor_create_comm()\n" ..
        "    local storage = game:GetService('ReplicatedStorage')\n" ..
        "    local folder = storage:FindFirstChild('__SynapseXCommChannels_2_0')\n" ..
        "    if folder == nil then\n" ..
        "      folder = Instance.new('Folder')\n" ..
        "      folder.Name = '__SynapseXCommChannels_2_0'\n" ..
        "      folder.Parent = storage\n" ..
        "    end\n" ..
        "    local id\n" ..
        "    repeat id = math.random(1, 2147483647) until folder:FindFirstChild(tostring(id)) == nil\n" ..
        "    local channel = Instance.new('BindableEvent')\n" ..
        "    channel.Name = tostring(id)\n" ..
        "    channel.Parent = folder\n" ..
        "    return id, channel\n" ..
        "  end\n" ..
        "  rawset(__synx_bridge_actor_env, 'get_comm_channel', __synx_actor_find_comm)\n" ..
        "  rawset(__synx_bridge_actor_env, 'getcommchannel', __synx_actor_find_comm)\n" ..
        "  rawset(__synx_bridge_actor_env, 'create_comm_channel', __synx_actor_create_comm)\n" ..
        "  rawset(__synx_bridge_actor_env, 'createcommchannel', __synx_actor_create_comm)\n" ..
        "end\n" ..
        "local __synx_bridge_warn = warn\n" ..
        "local __synx_bridge_synchronize = task.synchronize\n" ..
        "local __synx_bridge_ok, __synx_bridge_error = pcall(function(...)\n" ..
        source ..
        "\nend, table.unpack(__synx_bridge_decoded_arguments, 1, __synx_bridge_decoded_count))\n" ..
        "if __synx_bridge_synchronize then pcall(__synx_bridge_synchronize) end\n" ..
        "if __synx_bridge_channel then pcall(function() __synx_bridge_channel:Fire() end) end\n" ..
        "if not __synx_bridge_ok then pcall(__synx_bridge_warn, __synx_bridge_error) end\n"
    local native_arguments = { encoded_arguments }
    for index = 1, #instances do native_arguments[index + 1] = instances[index] end
    native_arguments[#native_arguments + 1] = channel
    local result = table.pack(pcall(native_runonactor, actor, wrapped,
        table.unpack(native_arguments, 1, #native_arguments)))
    if not result[1] then
        close_job(job)
        error(result[2], 0)
    end
    if result[2] ~= true then
        close_job(job)
        local reason = result[3]
        error(type(reason) == "string" and reason or "runonactor failed", 0)
    end
    return true
end

runonactor = run_bridge
run_on_actor = run_bridge

function getactorthreads()
    local threads = {}
    for thread in pairs(active) do
        threads[#threads + 1] = thread
    end
    return threads
end

function getactorfromthread(...)
    if select("#", ...) == 1 then
        local thread = ...
        local job = active[thread]
        if job then return job.actor end
    end
    return native_getactorfromthread(...)
end

-- @wrapper actor.SOURCE_PREFIX
local function __synx_comm_folder(create)
    local storage = game:GetService("ReplicatedStorage")
    local folder = storage:FindFirstChild("__SynapseXCommChannels_2_0")
    if folder ~= nil then
        assert(folder:IsA("Folder"), "communication channel folder is invalid")
        return folder
    end
    if not create then return nil end
    folder = Instance.new("Folder")
    folder.Name = "__SynapseXCommChannels_2_0"
    folder.Parent = storage
    return folder
end
if type(createcommchannel) ~= "function" then
    createcommchannel = function()
        local folder = __synx_comm_folder(true)
        local id
        repeat
            id = math.random(1, 2147483647)
        until folder:FindFirstChild(tostring(id)) == nil
        local channel = Instance.new("BindableEvent")
        channel.Name = tostring(id)
        channel.Parent = folder
        return id, channel
    end
end
if type(getcommchannel) ~= "function" then
    getcommchannel = function(id)
        if type(id) ~= "number" or id % 1 ~= 0 or id < 1 then return nil end
        local folder = __synx_comm_folder(false)
        if folder == nil then return nil end
        local channel = folder:FindFirstChild(tostring(id))
        return channel and channel:IsA("BindableEvent") and channel or nil
    end
end
if type(create_comm_channel) ~= "function" then create_comm_channel = createcommchannel end
if type(get_comm_channel) ~= "function" then get_comm_channel = getcommchannel end
do
    local actor_env = getgenv()
    if type(actor_env) == "table" then
        local real_task = actor_env.__synx_actor_real_task
        if type(real_task) ~= "table" then
            real_task = task
            actor_env.__synx_actor_real_task = real_task
        end
        if not actor_env.__synx_actor_vm_keepalive then
            actor_env.__synx_actor_vm_keepalive = true
            local spawn = type(real_task) == "table" and real_task.spawn or nil
            if type(spawn) == "function" then
                pcall(spawn, function()
                    while true do
                        if type(real_task.wait) == "function" then
                            real_task.wait(60)
                        else
                            task.wait(60)
                        end
                    end
                end)
            end
        end
    end
end
task.defer(function(...)
local function __synx_actor_error_handler(reason)
    local message = "unknown error"
    local message_ok, text = pcall(tostring, reason)
    if message_ok and type(text) == "string" and #text > 0 then message = text end
    local trace = message
    if type(debug) == "table" and type(debug.traceback) == "function" then
        local trace_ok, traced = pcall(debug.traceback, message, 2)
        if trace_ok and type(traced) == "string" and #traced > 0 then
            local kept = {}
            local first = true
            for line in string.gmatch(traced, "[^\r\n]+") do
                if first then
                    kept[#kept + 1] = line
                    first = false
                elseif string.sub(line, 1, 5) ~= "synx_"
                    and string.sub(line, 1, 9) ~= "__synx_"
                    and string.sub(line, 1, 7) ~= "elixir_"
                    and not string.find(line, "function __synx_", 1, true)
                    and not string.find(line, "function synx_", 1, true) then
                    kept[#kept + 1] = line
                end
            end
            trace = table.concat(kept, "\n")
        end
    end
    local report = rawget(getgenv(), "__synx_report_error_raw")
    if type(report) == "function" then
        pcall(report, "runtime", "Synapse X User Script", message, trace)
    else
        local native = rawget(getgenv(), "__synx_report_script_error_raw")
        local reported = false
        if type(native) == "function" then
            reported = pcall(native, "runtime", "Synapse X User Script", message, trace)
        end
        local console_on = true
        local enabled = rawget(getgenv(), "__synx_console_enabled_raw")
        if type(enabled) == "function" then
            local ok_on, on = pcall(enabled)
            if ok_on and on == false then console_on = false end
        end
        if not reported or not console_on then
            pcall(warn, "[Synapse X] Runtime Error\n" .. trace)
        end
    end
    return trace
end
xpcall(function(...)

-- @wrapper actor.SOURCE_SUFFIX
end, __synx_actor_error_handler, ...)
end, ...)
return "queued"

-- @wrapper extensions.WRAPPER
local extension_env = getgenv()
local extension_raw_getenv = extension_env
local function extension_require(name)
    local value = rawget(extension_raw_getenv, name)
    assert(type(value) == "function", "native extension is unavailable: " .. tostring(name))
    return value
end

------------------------------------------------------------------------
-- simple aliases and small pure-Lua APIs
------------------------------------------------------------------------
clonereference = cloneref
compareclosures = comparefunctions
comparefunction = comparefunctions
clear_draw_cache = cleardrawcache
create_comm_channel = createcommchannel
get_comm_channel = getcommchannel
GetObjects = function(instance, asset)
    assert(typeof(instance) == "Instance", "GetObjects expects an Instance")
    assert(type(asset) == "string", "GetObjects expects an asset string")
    local service = game:GetService("InsertService")
    local container = service:LoadLocalAsset(asset)
    if type(container) == "string" then error(container, 2) end
    assert(typeof(container) == "Instance", "GetObjects could not load the asset")
    return { container }
end
do
    local previous_getobjects = getobjects
    function getobjects(asset)
        if type(asset) == "number" and asset == asset and asset ~= math.huge
            and asset ~= -math.huge and asset == math.floor(asset) then
            asset = "rbxassetid://" .. string.format("%.0f", asset)
        end
        assert(type(asset) == "string", "getobjects expects an asset string")
        return previous_getobjects(asset)
    end
end
getexecutorversion = function()
    local _, version = identifyexecutor()
    return version
end
gethiddenprop = gethiddenproperty
get_hidden_prop = gethiddenproperty
get_hidden_property = gethiddenproperty
sethiddenprop = sethiddenproperty
set_hidden_prop = sethiddenproperty
set_hidden_property = sethiddenproperty
get_render_property = getrenderproperty
set_render_property = setrenderproperty
isrenderobject = isrenderobj
is_render_obj = isrenderobj
getreferencedby = getobjectreferences
getreferences = getobjectreferences
runfile = dofile
set_stack_hidden = setstackhidden
is_stack_hidden = isstackhidden
iscustomcclosure = isnewcclosure
isexecutorfunction = isexecutorclosure
get_process_identifier = function()
    return extension_require("__synx_getpid_raw")()
end
getfriends = getconnections
get_signal_cons = getconnections

function getthreads()
    local current = coroutine.running()
    local result, seen = {}, {}
    local ok, threads = pcall(getallthreads)
    if ok and type(threads) == "table" then
        for _, thread in ipairs(threads) do
            if type(thread) == "thread" and thread ~= current and not seen[thread] then
                seen[thread] = true
                result[#result + 1] = thread
            end
        end
    end
    return result
end

function getinstancesbyclass(className)
    assert(type(className) == "string", "getinstancesbyclass expects a class name")
    local result = {}
    local ok, descendants = pcall(function() return game:GetDescendants() end)
    if not ok or type(descendants) ~= "table" then return result end
    for _, instance in ipairs(descendants) do
        if typeof(instance) == "Instance" then
            local name_ok, name = pcall(function() return instance.ClassName end)
            if name_ok and name == className then result[#result + 1] = instance end
        end
    end
    return result
end

function getinstancecache()
    local result = {}
    local registry = getreg()
    local registry_key = __synapse_instance_cache_registry_key
    if type(registry) == "table" and type(registry_key) == "function" then
        local key = registry_key()
        local cache = key ~= nil and rawget(registry, key) or nil
        if type(cache) == "table" then
            for cache_key, value in pairs(cache) do
                if typeof(value) == "Instance" then result[cache_key] = value end
            end
            return result
        end
    end
    return result
end

function getscriptglobals(value)
    if value == nil then return getgenv() end
    if type(value) == "thread" then return gettenv(value) end
    if type(value) == "function" then
        local ok, environment = pcall(getfenv, value)
        if ok then return environment end
        error("getscriptglobals could not read the function environment", 2)
    end
    if typeof(value) == "Instance" then return getsenv(value) end
    error("getscriptglobals expects script, thread, function, or nil", 2)
end

------------------------------------------------------------------------
-- metatable helpers
------------------------------------------------------------------------
function getmetafield(object, field)
    assert(type(field) == "string", "getmetafield expects a string field")
    local ok, metatable_ = pcall(getrawmetatable, object)
    if not ok or type(metatable_) ~= "table" then return nil end
    return rawget(metatable_, field)
end
function hasmetafield(object, field)
    assert(type(field) == "string", "hasmetafield expects a string field")
    return getmetafield(object, field) ~= nil
end
function hasmetatable(object)
    local ok, metatable_ = pcall(getrawmetatable, object)
    return ok and type(metatable_) == "table"
end
function restoremetamethod(object, method)
    assert(type(method) == "string", "restoremetamethod expects a string method")
    local ok, metatable_ = pcall(getrawmetatable, object)
    if not ok or type(metatable_) ~= "table" then error("object has no metatable", 2) end
    local target = rawget(metatable_, method)
    if type(target) ~= "function" then error("metamethod is not a function", 2) end
    restorefunction(target)
end
function iswritable(object)
    assert(type(object) == "table", "iswritable expects a table")
    return not isreadonly(object)
end
iswriteable = iswritable
function makewritable(object)
    assert(type(object) == "table", "makewritable expects a table")
    setreadonly(object, false)
    return object
end
function isprotected(object)
    assert(type(object) == "table", "isprotected expects a table")
    if isreadonly(object) then return true end
    local ok, metatable_ = pcall(getrawmetatable, object)
    if ok and type(metatable_) == "table" then
        if isreadonly(metatable_) then return true end
        if rawget(metatable_, "__metatable") ~= nil then return true end
    end
    return false
end
is_protected = isprotected

------------------------------------------------------------------------
-- thread identity and executor closure helpers
------------------------------------------------------------------------
do
    local previous_isexecutorthread = isexecutorthread
    function isexecutorthread(thread)
        if thread == nil then thread = coroutine.running() end
        assert(type(thread) == "thread", "isexecutorthread expects a thread")
        local ok, environment = pcall(gettenv, thread)
        if not ok or type(environment) ~= "table" then return false end
        return rawequal(environment, getfenv(0)) or rawequal(environment, getgenv())
    end
    isourthread = isexecutorthread
    is_our_thread = isexecutorthread
    local _ = previous_isexecutorthread
end

local extension_previous_newcclosure = newcclosure
local extension_wrapped_originals = setmetatable({}, { __mode = "k" })
function newcclosure(callback, name)
    assert(type(callback) == "function", "newcclosure expects a function")
    local result = extension_previous_newcclosure(callback, name)
    if type(result) == "function" and result ~= callback then
        extension_wrapped_originals[result] = callback
        if type(name) == "string" and type(debug) == "table"
            and type(debug.setinfo) == "function" then
            pcall(debug.setinfo, result, { name = name })
        end
    end
    return result
end
function getwrappedoriginal(value)
    if type(value) ~= "function" then return nil end
    return extension_wrapped_originals[value]
end
function setname(callback, name)
    assert(type(callback) == "function", "setname expects a function")
    assert(type(name) == "string", "setname expects a string name")
    if type(debug) == "table" and type(debug.setinfo) == "function" then
        pcall(debug.setinfo, callback, { name = name })
    end
    return nil
end

do
    local identify_impl = identifyexecutor
    local getexecutorname_impl = getexecutorname
    local loadstring_impl = loadstring
    local wrapped_identify = newcclosure(identify_impl, "identifyexecutor")
    local wrapped_getexecutorname = newcclosure(getexecutorname_impl, "getexecutorname")
    local wrapped_loadstring = newcclosure(loadstring_impl, "loadstring")
    identifyexecutor = wrapped_identify
    getexecutorname = wrapped_getexecutorname
    loadstring = wrapped_loadstring
    rawset(extension_raw_getenv, "identifyexecutor", wrapped_identify)
    rawset(extension_raw_getenv, "getexecutorname", wrapped_getexecutorname)
    rawset(extension_raw_getenv, "loadstring", wrapped_loadstring)
end

------------------------------------------------------------------------
-- connection helpers
------------------------------------------------------------------------
function getconnection(signal, index)
    assert(typeof(signal) == "RBXScriptSignal", "getconnection expects an RBXScriptSignal")
    assert(type(index) == "number", "getconnection expects a connection index")
    index = math.floor(index)
    if index < 1 then return nil end
    local connections = getconnections(signal)
    return connections and connections[index] or nil
end
get_connection = getconnection
function isconnectionenabled(connection)
    assert(type(connection) == "table", "isconnectionenabled expects a connection table")
    return connection.Enabled == true
end
is_connection_enabled = isconnectionenabled
function setconnectionenabled(connection, enabled)
    assert(type(connection) == "table", "setconnectionenabled expects a connection table")
    assert(type(enabled) == "boolean", "setconnectionenabled expects a boolean")
    if enabled then connection:Enable() else connection:Disable() end
end
set_connection_enabled = setconnectionenabled
function isluaconnection(connection)
    assert(type(connection) == "table", "isluaconnection expects a connection table")
    return connection.LuaConnection == true
end
is_lua_connection = isluaconnection
function isgamescriptconnection(connection)
    assert(type(connection) == "table", "isgamescriptconnection expects a connection table")
    return connection.ForeignState == true
end
is_game_script_connection = isgamescriptconnection
function getconnectionthread(connection)
    assert(type(connection) == "table", "getconnectionthread expects a connection table")
    return connection.Thread
end
get_connection_thread = getconnectionthread
function getconnectionfunction(connection, raw)
    assert(type(connection) == "table", "getconnectionfunction expects a connection table")
    if raw then return rawget(connection, "Function") or connection.Function end
    return connection.Function
end
get_connection_function = getconnectionfunction
function iswaitingconnection(connection)
    assert(type(connection) == "table", "iswaitingconnection expects a connection table")
    local thread = connection.Thread
    return type(thread) == "thread" and coroutine.status(thread) == "suspended"
end
is_waiting_connection = iswaitingconnection

function cfiresignal(signal, ...)
    assert(typeof(signal) == "RBXScriptSignal", "cfiresignal expects an RBXScriptSignal")
    if cansignalreplicate(signal) then return replicatesignal(signal, ...) end
    local arguments = table.pack(...)
    local connections = getconnections(signal)
    for _, connection in ipairs(connections) do
        if type(connection) == "table" and type(connection.Function) == "function" then
            task.spawn(connection.Function, table.unpack(arguments, 1, arguments.n))
        end
    end
end
c_fire_signal = cfiresignal

function defersignal(signal, ...)
    assert(typeof(signal) == "RBXScriptSignal", "defersignal expects an RBXScriptSignal")
    local arguments = table.pack(...)
    local connections = getconnections(signal)
    for _, connection in ipairs(connections) do
        if type(connection) == "table" and type(connection.Function) == "function" then
            task.defer(connection.Function, table.unpack(arguments, 1, arguments.n))
        end
    end
end

function getproximitypromptduration(prompt)
    if typeof(prompt) ~= "Instance" then return 0 end
    if prompt.ClassName ~= "ProximityPrompt" then return 0 end
    local duration = prompt.HoldDuration
    if type(duration) ~= "number" then return 0 end
    return duration
end
function setproximitypromptduration(prompt, duration)
    if typeof(prompt) ~= "Instance" or type(duration) ~= "number" then return end
    if prompt.ClassName ~= "ProximityPrompt" then return end
    prompt.HoldDuration = duration
end

------------------------------------------------------------------------
-- callbacks and event members
------------------------------------------------------------------------
local extension_previous_getcallbackvalue = getcallbackvalue
local extension_callback_tracked = setmetatable({}, { __mode = "k" })
local extension_callback_ref = rawget(extension_raw_getenv, "__synx_getcallback_ref")
function setcallbackvalue(instance, property, callback)
    assert(typeof(instance) == "Instance", "setcallbackvalue expects an Instance")
    assert(type(property) == "string", "setcallbackvalue expects a property string")
    assert(type(callback) == "function", "setcallbackvalue expects a function")
    local entries = extension_callback_tracked[instance]
    if entries == nil then
        entries = {}
        extension_callback_tracked[instance] = entries
    end
    entries[property] = { value = callback, thread = coroutine.running() }
end
setcallbackmember = setcallbackvalue
set_callback_value = setcallbackvalue
set_callback_member = setcallbackvalue
function getcallbackvalue(instance, property, return_raw)
    assert(typeof(instance) == "Instance", "getcallbackvalue expects an Instance")
    assert(type(property) == "string", "getcallbackvalue expects a property string")
    local entries = extension_callback_tracked[instance]
    if entries and entries[property] then
        local entry = entries[property]
        if return_raw or type(entry.value) == "function" then return entry.value end
        return nil
    end
    local ok, value = pcall(extension_previous_getcallbackvalue, instance, property)
    if ok then
        if return_raw or type(value) == "function" then return value end
        return nil
    end
    if type(extension_callback_ref) == "function" then
        local ref_ok, reference = pcall(extension_callback_ref, instance, property)
        if ref_ok and reference ~= nil then
            local registry = getreg()
            local callback = type(registry) == "table" and registry[reference] or nil
            if return_raw then return callback end
            if type(callback) == "function" then return callback end
            return nil
        end
    end
    error(value, 2)
end
getcallbackmember = getcallbackvalue
get_callback_value = getcallbackvalue
get_callback_member = getcallbackvalue
function getcallbackthread(instance, property)
    assert(typeof(instance) == "Instance", "getcallbackthread expects an Instance")
    assert(type(property) == "string", "getcallbackthread expects a property string")
    local entries = extension_callback_tracked[instance]
    if entries and entries[property] then return entries[property].thread end
    return nil
end
get_callback_thread = getcallbackthread
function geteventmember(instance, eventName)
    assert(typeof(instance) == "Instance", "geteventmember expects an Instance")
    assert(type(eventName) == "string", "geteventmember expects a property string")
    local value = instance[eventName]
    if typeof(value) ~= "RBXScriptSignal" then error("member is not an event", 2) end
    return value
end
get_event_member = geteventmember

------------------------------------------------------------------------
-- reflection conveniences
------------------------------------------------------------------------
function getpcd(instance)
    assert(typeof(instance) == "Instance", "getpcd expects an Instance")
    return gethiddenproperty(instance, "PhysicalConfigData")
end
getpcdprop = getpcd
function getbspval(instance, property)
    assert(typeof(instance) == "Instance", "getbspval expects an Instance")
    if property ~= nil then assert(type(property) == "string", "getbspval expects a property string") end
    local value, hidden = gethiddenproperty(instance, property or "PhysicalConfigData")
    if type(value) == "string" then value = base64encode(value) end
    return value, hidden
end
function getspecialinfo(instance)
    if typeof(instance) ~= "Instance" then return nil end
    local info = {}
    local ok, name = pcall(function() return instance.Name end)
    if ok then info.Name = name end
    local class_ok, className = pcall(function() return instance.ClassName end)
    if class_ok then info.ClassName = className end
    local full_ok, fullName = pcall(function() return instance:GetFullName() end)
    if full_ok then info.FullName = fullName end
    local identity = rawget(extension_raw_getenv, "__synx_instance_identity_raw")
    local handle, unique
    if type(identity) == "function" then
        local id_ok, first, second = pcall(identity, instance)
        if id_ok then handle, unique = first, second end
    end
    if type(handle) == "string" and #handle > 0 then info.Handle = handle end
    if type(unique) == "string" and #unique > 0 then info.UniqueId = unique end
    local parent_ok, parent = pcall(function() return instance.Parent end)
    info.IsNil = not parent_ok or parent == nil
    if parent_ok and parent ~= nil and typeof(parent) == "Instance" then
        local parent_class_ok, parent_class = pcall(function() return parent.ClassName end)
        info.IsService = parent_class_ok and parent_class == "DataModel"
    else
        info.IsService = false
    end
    local archive_ok, archivable = pcall(function() return instance.Archivable end)
    if archive_ok then info.Archivable = archivable end
    local child_ok, children = pcall(function() return instance:GetChildren() end)
    if child_ok and type(children) == "table" then info.ChildCount = #children end
    local tag_ok, tags = pcall(function() return instance:GetTags() end)
    if tag_ok then info.Tags = tags end
    return info
end

function getsimulationradius()
    local player
    local ok, players = pcall(function() return game:GetService("Players") end)
    if ok and players ~= nil then
        local player_ok, value = pcall(function() return players.LocalPlayer end)
        if player_ok then player = value end
    end
    if typeof(player) ~= "Instance" then return 0, 0 end
    local radius, maximum = 1000, 1000
    local radius_ok, value = pcall(gethiddenproperty, player, "SimulationRadius")
    if radius_ok and type(value) == "number" then radius = value end
    local max_ok, value2 = pcall(gethiddenproperty, player, "MaximumSimulationRadius")
    if max_ok and type(value2) == "number" then maximum = value2 end
    return radius, maximum
end
function setsimulationradius(radius, maxRadius)
    assert(type(radius) == "number", "setsimulationradius expects a number")
    if maxRadius == nil then maxRadius = radius else
        assert(type(maxRadius) == "number", "setsimulationradius expects a number")
    end
    local ok, players = pcall(function() return game:GetService("Players") end)
    if not ok or players == nil then return end
    local player_ok, player = pcall(function() return players.LocalPlayer end)
    if not player_ok or typeof(player) ~= "Instance" then return end
    pcall(sethiddenproperty, player, "SimulationRadius", radius)
    pcall(sethiddenproperty, player, "MaximumSimulationRadius", maxRadius)
end

------------------------------------------------------------------------
-- actors and LuaStateProxy
------------------------------------------------------------------------
function getcurrentactor()
    local ok, actor = pcall(getactorfromthread, coroutine.running())
    if ok then return actor end
    return nil
end
get_current_actor = getcurrentactor
function getdeletedactors()
    return {}
end
get_deleted_actors = getdeletedactors

LuaStateProxy = {}
do
    local proxy_sequence = 0
    local proxy_markers = setmetatable({}, { __mode = "k" })
    local proxy_meta = { __type = "LuaStateProxy" }
    local function make_proxy(is_actor, actor)
        proxy_sequence = proxy_sequence + 1
        local event = Signal.new()
        local proxy = {
            Id = proxy_sequence,
            IsActorState = is_actor == true,
            Event = event,
        }
        proxy_markers[proxy] = true
        function proxy:GetActors()
            return {}
        end
        function proxy:Execute(source, ...)
            assert(type(source) == "string", "Execute expects source code")
            if self.IsActorState and actor ~= nil then
                local ok, reason = pcall(runonactor, actor, source)
                if not ok then error(reason, 2) end
                return nil
            end
            local compiled, reason = loadstring(source, "=LuaStateProxy")
            if not compiled then error("Execute: load error: " .. tostring(reason), 2) end
            compiled(...)
            return nil
        end
        return setmetatable(proxy, proxy_meta)
    end
    function LuaStateProxy.new()
        return make_proxy(false, nil)
    end
    function getluastate(target)
        if target == nil then return make_proxy(false, nil) end
        if typeof(target) == "Instance" then
            local ok, is_actor = pcall(function() return target:IsA("Actor") end)
            if ok and is_actor then return make_proxy(true, target) end
        end
        return nil
    end
    function getgamestate()
        return make_proxy(false, nil)
    end
    function getactorstates()
        local result = {}
        local actors_ok, actors = pcall(getactors)
        if actors_ok and type(actors) == "table" then
            for _, actor in ipairs(actors) do
                if typeof(actor) == "Instance" then
                    result[#result + 1] = make_proxy(true, actor)
                end
            end
        end
        return result
    end
end

------------------------------------------------------------------------
-- compression
------------------------------------------------------------------------
do
    local zstd_compress_raw = extension_require("__synx_zstd_compress_raw")
    local zstd_decompress_raw = extension_require("__synx_zstd_decompress_raw")
    function zstdcompress(data, level)
        assert(type(data) == "string", "zstdcompress expects a string")
        if level ~= nil then assert(type(level) == "number", "zstdcompress level must be a number") end
        local result, reason = zstd_compress_raw(data, level)
        assert(result ~= nil, reason or "zstdcompress failed")
        return result
    end
    function zstddecompress(data)
        assert(type(data) == "string", "zstddecompress expects a string")
        local result, reason = zstd_decompress_raw(data)
        assert(result ~= nil, reason or "zstddecompress failed")
        return result
    end
end
crypt = crypt or {}
crypt.lz4compress = lz4compress
crypt.lz4decompress = lz4decompress
crypt.zstdcompress = zstdcompress
crypt.zstddecompress = zstddecompress
crypt.base64 = crypt.base64 or {}
local crypt_ordered = crypt.base64
crypt_ordered.encode = base64encode
crypt_ordered.decode = base64decode
crypt_ordered.lz4compress = lz4compress
crypt_ordered.lz4decompress = lz4decompress
crypt_ordered.zstdcompress = zstdcompress
crypt_ordered.zstddecompress = zstddecompress
crypt.base64 = crypt_ordered
base64 = base64 or {}
base64.encode = base64encode
base64.decode = base64decode

------------------------------------------------------------------------
-- filesystem extras and file dialogs
------------------------------------------------------------------------
local copyfile_raw = extension_require("__synx_copyfile_raw")
function copyfile(source, destination)
    local ok, reason = copyfile_raw(source, destination)
    if ok ~= true then error(reason or "copyfile failed", 2) end
end

do
    local file_dialog_raw = extension_require("__synx_file_dialog_raw")
    local abs_read_raw = extension_require("__synx_abs_read_raw")
    local abs_write_raw = extension_require("__synx_abs_write_raw")
    local abs_delete_raw = extension_require("__synx_abs_delete_raw")
    local abs_isfile_raw = extension_require("__synx_abs_isfile_raw")
    local abs_isfolder_raw = extension_require("__synx_abs_isfolder_raw")
    local abs_list_raw = extension_require("__synx_abs_list_raw")
    local abs_makefolder_raw = extension_require("__synx_abs_makefolder_raw")
    local NUL = string.char(0)
    local DEFAULT_FILTER = "All Files" .. NUL .. "*.*" .. NUL
    local item_paths = setmetatable({}, { __mode = "k" })
    local item_methods = {}
    local item_metatable = {
        __index = function(_, key) return item_methods[key] end,
        __tostring = function(self) return item_paths[self] or "" end,
        __type = "MadiumFileDialogItem",
    }
    local function wrap_item(path)
        local item = setmetatable({}, item_metatable)
        item_paths[item] = path
        return item
    end
    local function build_extension_filter(entries)
        assert(type(entries) == "table", "extensionFilter must be a table")
        local patterns = {}
        for index = 1, #entries do
            local entry = entries[index]
            assert(type(entry) == "string", "extensionFilter entries must be strings")
            if string.find(entry, "*", 1, true) then patterns[#patterns + 1] = entry
            else patterns[#patterns + 1] = "*." .. entry end
        end
        local joined = table.concat(patterns, ";")
        local label = joined == "*.*" and "All Files" or "Custom Files"
        return label .. NUL .. joined .. NUL .. "All Files" .. NUL .. "*.*" .. NUL
    end
    local function parse_dialog_options(options)
        assert(type(options) == "table", "dialog options must be a table")
        local function option_string(name)
            local value = options[name]
            if value == nil then return "" end
            assert(type(value) == "string", name .. " must be a string")
            return value
        end
        local parsed = {
            madium = true,
            title = option_string("title"),
            initialDir = option_string("defaultPath"),
            suggestedName = option_string("suggestedName"),
            defExt = option_string("defaultExtension"),
            filter = "",
        }
        if options.extensionFilter ~= nil then
            parsed.filter = build_extension_filter(options.extensionFilter)
        end
        return parsed
    end
    local function run_dialog(kind, title, filter, options)
        local selected, reason = file_dialog_raw(
            kind, title or "", filter or DEFAULT_FILTER,
            options and options.initialDir or "",
            options and options.suggestedName or "",
            options and options.defExt or "")
        if selected == nil then
            if type(reason) == "string" and #reason > 0 then error(reason, 2) end
            return nil
        end
        return selected
    end
    local function split_selected(text)
        local result = {}
        if type(text) ~= "string" or #text == 0 then return result end
        for line in string.gmatch(text .. "\n", "(.-)\n") do
            if #line > 0 then result[#result + 1] = line end
        end
        return result
    end
    local function item_read(self)
        local path = item_paths[self]
        if path == nil then return nil end
        local data, reason = abs_read_raw(path)
        if data == nil then error(reason or "MadiumFileDialogItem.Read: cannot read file", 2) end
        return data
    end
    local function item_write(self, data, append)
        local path = item_paths[self]
        if path == nil then return nil end
        assert(type(data) == "string", "MadiumFileDialogItem.Write expects a string")
        local ok, reason = abs_write_raw(path, data, append == true)
        if ok ~= true then error(reason or "MadiumFileDialogItem.Write: write failed", 2) end
    end
    item_methods.Read = item_read
    item_methods.Write = function(self, data) return item_write(self, data, false) end
    item_methods.Append = function(self, data) return item_write(self, data, true) end
    item_methods.Delete = function(self)
        local path = item_paths[self]
        if path == nil then return nil end
        local ok, reason = abs_delete_raw(path)
        if ok ~= true then error(reason or "MadiumFileDialogItem.Delete: delete failed", 2) end
    end
    item_methods.GetName = function(self)
        local path = item_paths[self]
        if path == nil then return nil end
        local name = string.match(path, "([^\\/]+)[\\/]*$")
        return name or path
    end
    item_methods.IsFile = function(self)
        local path = item_paths[self]
        if path == nil then return false end
        return abs_isfile_raw(path) == true
    end
    item_methods.IsFolder = function(self)
        local path = item_paths[self]
        if path == nil then return false end
        return abs_isfolder_raw(path) == true
    end
    item_methods.List = function(self, recursive)
        local path = item_paths[self]
        if path == nil then return nil end
        local text, reason = abs_list_raw(path, recursive == true)
        if text == nil then error(reason or "MadiumFileDialogItem.List: cannot list folder", 2) end
        local result = {}
        for _, entry in ipairs(split_selected(text)) do result[#result + 1] = wrap_item(entry) end
        return result
    end
    item_methods.MakeFolder = function(self, name)
        local path = item_paths[self]
        if path == nil then return nil end
        assert(type(name) == "string", "MadiumFileDialogItem.MakeFolder expects a name")
        local result, reason = abs_makefolder_raw(path, name)
        if result == nil then error(reason or "MadiumFileDialogItem.MakeFolder: cannot create folder", 2) end
        return wrap_item(result)
    end
    function openfiledialog(first, second)
        local title, filter = "Open File", DEFAULT_FILTER
        local options
        if type(first) == "table" then
            options = parse_dialog_options(first)
            if #options.title > 0 then title = options.title end
            if #options.filter > 0 then filter = options.filter end
        else
            if type(first) == "string" then filter = first end
            if type(second) == "string" then title = second end
        end
        local selected = run_dialog(0, title, filter, options)
        if selected == nil then return nil end
        if options ~= nil then return wrap_item(selected) end
        return selected
    end
    function openfilesdialog(first, second)
        local title, filter = "Open Files", DEFAULT_FILTER
        local options
        if type(first) == "table" then
            options = parse_dialog_options(first)
            if #options.title > 0 then title = options.title end
            if #options.filter > 0 then filter = options.filter end
        else
            if type(first) == "string" then filter = first end
            if type(second) == "string" then title = second end
        end
        local selected = run_dialog(1, title, filter, options)
        if selected == nil then
            if options ~= nil then return nil end
            return {}
        end
        local paths = split_selected(selected)
        local result = {}
        for index, path in ipairs(paths) do
            result[index] = options ~= nil and wrap_item(path) or path
        end
        return result
    end
    function openfolderdialog(first)
        local title = "Select Folder"
        local options
        if type(first) == "table" then
            options = parse_dialog_options(first)
            if #options.title > 0 then title = options.title end
        elseif type(first) == "string" then
            title = first
        end
        local selected = run_dialog(3, title, DEFAULT_FILTER, options)
        if selected == nil then return nil end
        if options ~= nil then return wrap_item(selected) end
        return selected
    end
    function savefiledialog(first, second)
        local title, filter = "Save File", DEFAULT_FILTER
        local options, content, has_content = nil, nil, false
        if type(second) == "table" then
            options = parse_dialog_options(second)
            if type(first) == "string" then content = first; has_content = true end
            if #options.title > 0 then title = options.title end
            if #options.filter > 0 then filter = options.filter end
        elseif type(first) == "table" then
            options = parse_dialog_options(first)
            if #options.title > 0 then title = options.title end
            if #options.filter > 0 then filter = options.filter end
        else
            if type(first) == "string" then filter = first end
            if type(second) == "string" then title = second end
        end
        local selected = run_dialog(2, title, filter, options)
        if selected == nil then return nil end
        if options ~= nil then
            if has_content then
                local ok = abs_write_raw(selected, content, false)
                if ok ~= true then return nil end
            end
            return wrap_item(selected)
        end
        return selected
    end
    open_file_dialog = openfiledialog
    save_file_dialog = savefiledialog
    open_files_dialog = openfilesdialog
    open_folder_dialog = openfolderdialog
end

------------------------------------------------------------------------
-- console show/hide/top
------------------------------------------------------------------------
do
    local function console_operation(name, ...)
        local callback = extension_require(name)
        local ok, reason = callback(...)
        assert(ok == true, reason or "console operation failed")
    end
    function rconsoleshow() console_operation("__synx_console_show") end
    function rconsolehide() console_operation("__synx_console_hide") end
    function rconsoletoggle() console_operation("__synx_console_toggle") end
    function rconsoletop(...)
        local topmost = true
        if select("#", ...) > 0 then topmost = not not (select(1, ...)) end
        console_operation("__synx_console_top", topmost)
    end
    rconsolehidden = rconsolehide
end

------------------------------------------------------------------------
-- HTTP aliases and legacy wrappers
------------------------------------------------------------------------
do
    local content_types = {
        [0] = "application/json",
        [1] = "application/xml",
        [2] = "application/x-www-form-urlencoded",
        [3] = "text/plain",
        [4] = "text/xml",
    }
    function HttpGet(first, second, third)
        local url, no_cache = first, second
        if type(first) ~= "string" then url, no_cache = second, third end
        assert(type(url) == "string", "HttpGet expects a URL string")
        assert(no_cache == nil or type(no_cache) == "boolean", "HttpGet NoCache flag must be a boolean")
        local ok, result = pcall(function() return game:HttpGet(url, no_cache) end)
        if ok then return result end
        local response = request({ Url = url, Method = "GET" })
        assert(response.Success, "HttpGet failed: HTTP " .. tostring(response.StatusCode))
        return response.Body
    end
    function HttpPost(first, second, third, fourth)
        local url, body, content_type
        if type(first) == "string" then url, body, content_type = first, second, third
        else url, body, content_type = second, third, fourth end
        assert(type(url) == "string", "HttpPost expects a URL string")
        assert(string.sub(url, 1, 7) == "http://" or string.sub(url, 1, 8) == "https://",
            "invalid protocol (expected 'http' or 'https')")
        if type(content_type) == "number" then
            content_type = content_types[math.floor(content_type)] or "application/json"
        end
        if type(content_type) ~= "string" then content_type = "application/json" end
        local payload = type(body) == "string" and body or ""
        local response = request({ Url = url, Method = "POST", Body = payload,
            Headers = { ["Content-Type"] = content_type } })
        assert(response.Success, "HttpPost failed: HTTP " .. tostring(response.StatusCode))
        return response.Body
    end
    httpget, HttpGetAsync, httpgetasync = HttpGet, HttpGet, HttpGet
    syn_httpget, gethttp, httpGet = HttpGet, HttpGet, HttpGet
    httppost, HttpPostAsync, httppostasync = HttpPost, HttpPost, HttpPost
    syn_httppost, posthttp, httpPost = HttpPost, HttpPost, HttpPost
    http = http or {}
    http.request = request
    http.Request = request
    http.http_request = request
    http_request = request
    httprequest, syn_request, krnl_request, webrequest = request, request, request, request
end

------------------------------------------------------------------------
-- bit library
------------------------------------------------------------------------
do
    local MOD = 4294967296
    local function tobit(value)
        local number = tonumber(value)
        assert(type(number) == "number", "number expected")
        if number ~= number or number == math.huge or number == -math.huge then return 0 end
        local integer = number >= 0 and math.floor(number) or math.ceil(number)
        return integer % MOD
    end
    local function divide(a, b)
        if b == 0 then return 0 end
        local quotient, remainder = 0, 0
        for bit = 31, 0, -1 do
            local weight = 2 ^ bit
            local digit = math.floor(a / weight) % 2
            remainder = remainder * 2 + digit
            if remainder >= b then
                remainder = remainder - b
                quotient = quotient + weight
            end
        end
        return quotient
    end
    local function multiply(a, b)
        local a_low = a % 65536
        local a_high = (a - a_low) / 65536
        local b_low = b % 65536
        local b_high = (b - b_low) / 65536
        local low = a_low * b_low
        local middle = a_low * b_high + a_high * b_low
        return (low + (middle % 65536) * 65536) % MOD
    end
    local function variadic(operation)
        return function(...)
            local count = select("#", ...)
            if count == 0 then return 0 end
            local result = nil
            for index = 1, count do
                local value = select(index, ...)
                local number = tonumber(value)
                if type(number) == "number" then
                    local current = tobit(number)
                    if result == nil then result = current else result = operation(result, current) end
                end
            end
            if result == nil then return 0 end
            return result % MOD
        end
    end
    local function shift_count(value)
        local number = tonumber(value)
        assert(type(number) == "number", "number expected")
        if number ~= number or number == math.huge or number == -math.huge then return 0 end
        local integer = number >= 0 and math.floor(number) or math.ceil(number)
        return integer % 32
    end
    local function bnot(value) return (MOD - 1) - tobit(value) end
    local function bswap(value)
        local current = tobit(value)
        local b0 = current % 256
        local b1 = math.floor(current / 256) % 256
        local b2 = math.floor(current / 65536) % 256
        local b3 = math.floor(current / 16777216) % 256
        return b0 * 16777216 + b1 * 65536 + b2 * 256 + b3
    end
    local function ror(value, count_value)
        local current = tobit(value)
        local count = shift_count(count_value)
        if count == 0 then return current end
        local half = 2 ^ count
        return math.floor(current / half) + (current % half) * (MOD / half)
    end
    local function rol(value, count_value)
        local current = tobit(value)
        local count = shift_count(count_value)
        if count == 0 then return current end
        local half = MOD / (2 ^ count)
        return (current % half) * (2 ^ count) + math.floor(current / half)
    end
    local function lshift(value, count_value)
        local current = tobit(value)
        local count = shift_count(count_value)
        if count == 0 then return current end
        return (current % (MOD / (2 ^ count))) * (2 ^ count)
    end
    local function rshift(value, count_value)
        local current = tobit(value)
        local count = shift_count(count_value)
        if count == 0 then return current end
        return math.floor(current / (2 ^ count))
    end
    local function arshift(value, count_value)
        local current = tobit(value)
        local count = shift_count(count_value)
        local signed = current >= 2147483648 and (current - MOD) or current
        if count == 0 then return current end
        return math.floor(signed / (2 ^ count)) % MOD
    end
    local function tohex(value)
        local current = tobit(value)
        local digits = "0123456789abcdef"
        local out = {}
        for index = 1, 8 do
            local place = 16 ^ (8 - index)
            local nibble = math.floor(current / place) % 16
            out[index] = string.sub(digits, nibble + 1, nibble + 1)
        end
        return table.concat(out)
    end
    local function tobit_value(value) return tobit(value) end
    bit = {
        badd = variadic(function(a, b) return (a + b) % MOD end),
        bsub = variadic(function(a, b) return (a - b) % MOD end),
        bmul = variadic(multiply),
        bdiv = variadic(divide),
        band = variadic(function(a, b) return bit32.band(a, b) end),
        bor = variadic(function(a, b) return bit32.bor(a, b) end),
        bxor = variadic(function(a, b) return bit32.bxor(a, b) end),
        bnot = bnot,
        bswap = bswap,
        ror = ror,
        rol = rol,
        lshift = lshift,
        rshift = rshift,
        arshift = arshift,
        tohex = tohex,
        tobit = tobit_value,
    }
end

------------------------------------------------------------------------
-- bytecode disassembler
------------------------------------------------------------------------
do
    local disassemble_raw = extension_require("__synx_disassemble_raw")
    function disassemble(callback, mode)
        assert(type(callback) == "function", "disassemble expects a function")
        local raw_mode = mode == "raw"
        local payload, reason = disassemble_raw(callback, raw_mode)
        if payload == nil then error(reason or "disassemble failed", 2) end
        local result = {}
        if raw_mode then
            for line in string.gmatch(payload, "(.-)\n") do
                local op, a, b, c, aux = string.match(line,
                    "^([^\t]*)\t([^\t]*)\t([^\t]*)\t([^\t]*)\t([^\t]*)$")
                if op ~= nil then
                    local entry = {
                        op = op,
                        a = tonumber(a),
                        b = tonumber(b),
                        c = tonumber(c),
                    }
                    if aux ~= "-" then entry.aux = tonumber(aux) end
                    result[#result + 1] = entry
                end
            end
        else
            for line in string.gmatch(payload, "(.-)\n") do
                result[#result + 1] = line
            end
        end
        return result
    end
end

------------------------------------------------------------------------
-- saveplace
------------------------------------------------------------------------
function saveplace(options, more_options)
    saveinstance(options, more_options)
    return nil
end

------------------------------------------------------------------------
-- DrawingImmediate
------------------------------------------------------------------------
DrawingImmediate = {}
do
    local NUL = nil
    local paint_in_progress = false
    local paint_callbacks = {}
    local paint_loop_running = false
    local paint_connection_id = 0
    local handle_data = setmetatable({}, { __mode = "k" })
    local function read_vector(value, message)
        if value == nil then error(message, 2) end
        local ok_x, x = pcall(function() return value.X end)
        local ok_y, y = pcall(function() return value.Y end)
        if not ok_x or not ok_y or type(x) ~= "number" or type(y) ~= "number" then
            error(message, 2)
        end
        return x, y
    end
    local function read_color(value)
        if value == nil then return 1, 1, 1 end
        local ok_r, r = pcall(function() return value.R end)
        local ok_g, g = pcall(function() return value.G end)
        local ok_b, b = pcall(function() return value.B end)
        if not ok_r or not ok_g or not ok_b or type(r) ~= "number"
            or type(g) ~= "number" or type(b) ~= "number" then
            return 1, 1, 1
        end
        return r, g, b
    end
    local function check_number(value, message)
        local number = tonumber(value)
        if type(number) ~= "number" then error(message, 2) end
        return number
    end
    local function optional_number(value, default)
        if value == nil then return default end
        return check_number(value, "number expected")
    end
    local function check_text(value)
        if type(value) == "string" then return value end
        if type(value) == "number" then return tostring(value) end
        error("string expected", 2)
    end
    local function require_paint()
        if not paint_in_progress then
            error("drawing function called outside of paint callback", 2)
        end
    end
    local function remove_connection(id)
        for index = #paint_callbacks, 1, -1 do
            if paint_callbacks[index].id == id then
                paint_callbacks[index].active = false
                table.remove(paint_callbacks, index)
                break
            end
        end
    end
    local function run_paint_frame()
        local ordered = {}
        for _, record in ipairs(paint_callbacks) do
            if record.active then ordered[#ordered + 1] = record end
        end
        table.sort(ordered, function(a, b)
            if a.zIndex == b.zIndex then return a.id < b.id end
            return a.zIndex < b.zIndex
        end)
        local previous = paint_in_progress
        paint_in_progress = true
        for _, record in ipairs(ordered) do
            xpcall(record.callback, function(failure)
                local text_ok, text = pcall(tostring, failure)
                local message = text_ok and text or "unknown error"
                local trace = message
                if type(debug) == "table" and type(debug.traceback) == "function" then
                    local trace_ok, traced = pcall(debug.traceback, message, 2)
                    if trace_ok and type(traced) == "string" and #traced > 0 then trace = traced end
                end
                local report = rawget(getgenv(), "__synx_report_error_raw")
                if type(report) == "function" then
                    pcall(report, "runtime", "Drawing callback", message, trace)
                else
                    pcall(warn, "[Synapse X] Runtime Error\n" .. trace)
                end
                return message
            end)
        end
        paint_in_progress = previous
    end
    local function ensure_paint_loop()
        if #paint_callbacks == 0 or paint_loop_running then return end
        paint_loop_running = true
        task.spawn(function()
            local ok, run_service = pcall(function() return game:GetService("RunService") end)
            if ok and run_service ~= nil then
                local connection = run_service.RenderStepped:Connect(function()
                    if #paint_callbacks > 0 then run_paint_frame() end
                end)
                while #paint_callbacks > 0 and paint_loop_running do
                    task.wait(0.1)
                end
                pcall(function() connection:Disconnect() end)
            else
                while #paint_callbacks > 0 and paint_loop_running do
                    run_paint_frame()
                    task.wait()
                end
            end
            paint_loop_running = false
        end)
    end
    local paint_methods = {}
    local paint_metatable = {
        __index = paint_methods,
        __type = "PaintHandle",
        __metatable = "The metatable is locked",
    }
    function paint_methods:Connect(callback)
        local data = handle_data[self]
        if data == nil then error("Connect: invalid PaintHandle", 2) end
        assert(type(callback) == "function", "Connect expects a function")
        paint_connection_id = paint_connection_id + 1
        local id = paint_connection_id
        local record = {
            id = id,
            callback = callback,
            zIndex = data.zIndex,
            handle = self,
            active = true,
        }
        data.connections[#data.connections + 1] = record
        paint_callbacks[#paint_callbacks + 1] = record
        ensure_paint_loop()
        return {
            Disconnect = function()
                if record.active then
                    record.active = false
                    remove_connection(id)
                    local entry = handle_data[self]
                    if entry ~= nil then
                        for index = #entry.connections, 1, -1 do
                            if entry.connections[index].id == id then
                                table.remove(entry.connections, index)
                                break
                            end
                        end
                    end
                end
            end,
        }
    end
    function paint_methods:Disconnect(id)
        local data = handle_data[self]
        if data == nil then error("Disconnect: invalid PaintHandle", 2) end
        assert(type(id) == "number", "Disconnect expects an id")
        for index = #data.connections, 1, -1 do
            if data.connections[index].id == id then
                data.connections[index].active = false
                remove_connection(id)
                table.remove(data.connections, index)
                break
            end
        end
    end
    function paint_methods:Clear()
        local data = handle_data[self]
        if data == nil then error("Clear: invalid PaintHandle", 2) end
        for index = #data.connections, 1, -1 do
            local record = data.connections[index]
            record.active = false
            remove_connection(record.id)
        end
        data.connections = {}
    end
    function DrawingImmediate.GetPaint(zIndex)
        if zIndex ~= nil then
            assert(type(zIndex) == "number", "GetPaint expects a number")
            zIndex = math.floor(zIndex)
        else
            zIndex = 0
        end
        local handle = setmetatable({}, paint_metatable)
        handle_data[handle] = { zIndex = zIndex, connections = {} }
        return handle
    end
    function DrawingImmediate.Line(from, to, color, thickness)
        require_paint()
        read_vector(from, "Line: invalid Vector2 arguments")
        read_vector(to, "Line: invalid Vector2 arguments")
        read_color(color)
        optional_number(thickness, 1)
    end
    function DrawingImmediate.Circle(position, radius, color, thickness, segments)
        require_paint()
        read_vector(position, "Circle: invalid Vector2 position")
        check_number(radius, "Circle: radius must be a number")
        read_color(color)
        optional_number(thickness, 1)
        optional_number(segments, 24)
    end
    function DrawingImmediate.FilledCircle(position, radius, color, segments)
        require_paint()
        read_vector(position, "FilledCircle: invalid Vector2 position")
        check_number(radius, "FilledCircle: radius must be a number")
        read_color(color)
        optional_number(segments, 24)
    end
    function DrawingImmediate.Triangle(a, b, c, color, filled, thickness)
        require_paint()
        read_vector(a, "Triangle: invalid Vector2 arguments")
        read_vector(b, "Triangle: invalid Vector2 arguments")
        read_vector(c, "Triangle: invalid Vector2 arguments")
        read_color(color)
        optional_number(thickness, 1)
        local _ = filled
    end
    function DrawingImmediate.FilledTriangle(a, b, c, color)
        require_paint()
        read_vector(a, "FilledTriangle: invalid Vector2 arguments")
        read_vector(b, "FilledTriangle: invalid Vector2 arguments")
        read_vector(c, "FilledTriangle: invalid Vector2 arguments")
        read_color(color)
    end
    function DrawingImmediate.Rectangle(position, size, color, filled, thickness, rounding)
        require_paint()
        read_vector(position, "Rectangle: invalid Vector2 arguments")
        read_vector(size, "Rectangle: invalid Vector2 arguments")
        read_color(color)
        optional_number(thickness, 1)
        optional_number(rounding, 0)
        local _ = filled
    end
    function DrawingImmediate.FilledRectangle(position, size, color, rounding)
        require_paint()
        read_vector(position, "FilledRectangle: invalid Vector2 arguments")
        read_vector(size, "FilledRectangle: invalid Vector2 arguments")
        read_color(color)
        optional_number(rounding, 0)
    end
    function DrawingImmediate.Quad(a, b, c, d, color, filled, thickness)
        require_paint()
        read_vector(a, "Quad: invalid Vector2 arguments")
        read_vector(b, "Quad: invalid Vector2 arguments")
        read_vector(c, "Quad: invalid Vector2 arguments")
        read_vector(d, "Quad: invalid Vector2 arguments")
        read_color(color)
        optional_number(thickness, 1)
        local _ = filled
    end
    function DrawingImmediate.FilledQuad(a, b, c, d, color)
        require_paint()
        read_vector(a, "FilledQuad: invalid Vector2 arguments")
        read_vector(b, "FilledQuad: invalid Vector2 arguments")
        read_vector(c, "FilledQuad: invalid Vector2 arguments")
        read_vector(d, "FilledQuad: invalid Vector2 arguments")
        read_color(color)
    end
    function DrawingImmediate.Text(position, text, color, size)
        require_paint()
        read_vector(position, "DrawingText: invalid Vector2 position")
        check_text(text)
        read_color(color)
        optional_number(size, 14)
    end
    function DrawingImmediate.OutlinedText(position, text, color, outlineColor, size)
        require_paint()
        read_vector(position, "DrawingText: invalid Vector2 position")
        check_text(text)
        read_color(color)
        read_color(outlineColor)
        optional_number(size, 14)
    end
    DrawingImmediate.Fonts = {
        Default = 0,
        SansSerif = 1,
        Monospace = 2,
        UI = 3,
        Code = 4,
    }
    local _ = NUL
end

