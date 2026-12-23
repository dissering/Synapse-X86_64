-- Lua stand-ins for the debug helper natives. The offline harness prepends
-- this to the extracted debug.WRAPPER so the remaining VM-state functions are
-- still exercised without a guest.
local proto_proxies, original_aliases, marked_new_cclosures
local function_names, function_sources, function_lines, hidden_functions, builtin_error

function __synx_bind_trampoline_raw(shared)
    local bind = rawget(getgenv(), "__synx_bind_getfenv_trampoline_raw")
    if type(bind) == "function" then bind(shared) end
    if type(shared.threads) ~= "table" then
        shared.threads = setmetatable({}, { __mode = "k" })
    end
    if type(shared.active_for_thread) ~= "function" then
        local raw_coroutine_running = coroutine.running
        shared.active_for_thread = function()
            local thread = raw_coroutine_running()
            if thread ~= nil then return rawget(shared.threads, thread) end
            return rawget(shared, "active")
        end
    end
end

function __synx_newcclosure_raw(callback, name)
    local result = newcclosure(callback, name)
    if marked_new_cclosures ~= nil and type(result) == "function" then
        marked_new_cclosures[result] = true
    end
    return result
end

function __synx_debug_helpers_init_raw(a, b, c, d, e, f, g, h)
    proto_proxies, original_aliases, marked_new_cclosures = a, b, c
    function_names, function_sources, function_lines = d, e, f
    hidden_functions, builtin_error = g, h
end

function __synx_debug_proto_entry_raw(value)
    if type(value) ~= "userdata" then return nil end
    local entry = rawget(proto_proxies, value)
    return type(entry) == "table" and entry or nil
end

function __synx_debug_resolve_function_raw(fn)
    if type(fn) == "function" then
        local mapped = original_aliases[fn]
        if mapped ~= nil then return mapped end
    end
    return fn
end

function __synx_debug_is_hidden_function_raw(fn)
    return fn ~= nil and (hidden_functions[fn]
        or hidden_functions[__synx_debug_resolve_function_raw(fn)])
end

function __synx_debug_numeric_argument_raw(value)
    if type(value) == "number" then return value end
    if type(value) == "string" then return tonumber(value) end
    return nil
end

function __synx_debug_integer_argument_raw(value)
    if value ~= value then return -2147483648 end
    if value >= 2147483648 or value < -2147483648 then return -2147483648 end
    if value >= 0 then return math.floor(value) end
    return math.ceil(value)
end

function __synx_debug_raise_argument_error_raw(message)
    builtin_error(message, 4)
end

function __synx_debug_validate_info_options_raw(options, arg_index, supplied)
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

function __synx_debug_remap_info_results_raw(packed, options, name_override,
    source_override, line_override, func_override)
    if packed.n == 0 then return end
    local position = 1
    for index = 1, #options do
        local code = string.byte(options, index)
        if code == 102 and position <= packed.n then
            packed[position] = func_override or __synx_debug_resolve_function_raw(packed[position])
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

function __synx_debug_isnewcclosure_raw(value)
    return type(value) == "function" and marked_new_cclosures[value] == true
end

function __synx_debug_setinfo_raw(fn, info)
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

function __synx_debug_setstackhidden_raw(target, hidden)
    assert(type(target) == "function", "setstackhidden expects a function")
    assert(type(hidden) == "boolean", "setstackhidden expects a boolean")
    if hidden then hidden_functions[target] = true else hidden_functions[target] = nil end
end

function __synx_debug_isstackhidden_raw(target)
    assert(type(target) == "function", "isstackhidden expects a function")
    return hidden_functions[target] == true
end

function __synx_debug_prepare_raw()
    local proxy_environment = getgenv()
    local proto_proxies = rawget(proxy_environment, "__synapse_proto_proxies")
    if type(proto_proxies) ~= "table" then
        proto_proxies = setmetatable({}, { __mode = "k" })
        rawset(proxy_environment, "__synapse_proto_proxies", proto_proxies)
    end
    local original_aliases = rawget(getgenv(), "__synx_original_aliases")
    if type(original_aliases) ~= "table" then
        original_aliases = setmetatable({}, { __mode = "k" })
    end
    local trampoline_shared = rawget(getgenv(), "__synx_trampoline_shared")
    if type(trampoline_shared) ~= "table" then
        trampoline_shared = {}
        rawset(getgenv(), "__synx_trampoline_shared", trampoline_shared)
    end
    local function_names = setmetatable({}, { __mode = "k" })
    local function_sources = setmetatable({}, { __mode = "k" })
    local function_lines = setmetatable({}, { __mode = "k" })
    local hidden_functions = setmetatable({}, { __mode = "k" })
    local marked_new_cclosures = setmetatable({}, { __mode = "k" })
    __synx_debug_helpers_init_raw(proto_proxies, original_aliases, marked_new_cclosures,
        function_names, function_sources, function_lines, hidden_functions, error)
    __synx_debug_vm_init_raw(__synx_getfenv_raw or getfenv, iscclosure, debug.info, debug.traceback,
        trampoline_shared, getgc)
end

function __synx_debug_install_raw(builtin)
    local extended = {}
    for key, value in pairs(builtin) do extended[key] = value end
    extended.setinfo = __synx_debug_setinfo_raw
    extended.set_info = extended.setinfo
    setinfo = extended.setinfo
    set_info = extended.set_info
    extended.info = __synx_newcclosure_raw(__synx_debug_info_impl_raw, "info")
    extended.traceback = __synx_newcclosure_raw(__synx_debug_traceback_impl_raw, "traceback")
    extended.getinfo = __synx_newcclosure_raw(__synx_debug_getinfo_impl_raw, "getinfo")
    local exported_error = __synx_newcclosure_raw(__synx_debug_error_impl_raw, "error")
    local exported_getfenv = __synx_newcclosure_raw(__synx_debug_getfenv_impl_raw, "getfenv")
    extended.isvalidlevel = __synx_debug_isvalidlevel_raw
    extended.validlevel = extended.isvalidlevel
    isvalidlevel = extended.isvalidlevel
    validlevel = extended.isvalidlevel
    extended.getcallstack = __synx_debug_getcallstack_raw
    getcallstack = extended.getcallstack
    setstackhidden = __synx_debug_setstackhidden_raw
    sethiddenstack = setstackhidden
    isstackhidden = __synx_debug_isstackhidden_raw
    ishiddenstack = isstackhidden
    extended.getupvalue = __synx_debug_getupvalue_impl_raw
    extended.getupvalues = __synx_debug_getupvalues_impl_raw
    extended.getconstant = __synx_debug_getconstant_impl_raw
    extended.getconstants = __synx_debug_getconstants_impl_raw
    extended.setconstant = __synx_debug_setconstant_impl_raw
    extended.setupvalue = __synx_debug_setupvalue_impl_raw
    extended.getstack = __synx_debug_getstack_impl_raw
    extended.setstack = __synx_debug_setstack_impl_raw
    extended.getproto = __synx_debug_getproto_impl_raw
    extended.getprotos = __synx_debug_getprotos_impl_raw
    isnewcclosure = __synx_debug_isnewcclosure_raw
    is_new_cclosure = isnewcclosure
    local environment = getgenv()
    environment.debug = extended
    environment.error = exported_error
    environment.getinfo = extended.getinfo
    local provider = rawget(environment, "__synx_getfenv_raw")
    local bind = rawget(environment, "__synx_bind_getfenv_trampoline_raw")
    if type(provider) == "function" and type(bind) == "function" then
        environment.getfenv = provider
    else
        environment.getfenv = exported_getfenv
    end
    for _, pair in ipairs({ { "getupvalue", "getupvalue" }, { "getupvalues", "getupvalues" },
        { "getconstant", "getconstant" }, { "getconstants", "getconstants" },
        { "setconstant", "setconstant" }, { "setupvalue", "setupvalue" },
        { "getstack", "getstack" }, { "setstack", "setstack" },
        { "getproto", "getproto" }, { "getprotos", "getprotos" } }) do
        environment[pair[1]] = extended[pair[2]]
    end
    if type(getreg) == "function" then
        extended.getregistry = getreg
        environment.getregistry = getreg
    end
end

function __synx_debug_seed_renv_raw()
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

local hidden_ui_holder
function __synx_gethui_holder_raw()
    local core = game:GetService("CoreGui")
    if hidden_ui_holder and hidden_ui_holder.Parent == core then return hidden_ui_holder end
    hidden_ui_holder = Instance.new("ScreenGui")
    hidden_ui_holder.Name = "Synapse X Hidden UI"
    hidden_ui_holder.ResetOnSpawn = false
    hidden_ui_holder.Parent = core
    return hidden_ui_holder
end

function __synx_debug_isvalidlevel_raw(level)
    assert(type(level) == "number" and level >= 0 and level <= 2147483646 and level % 1 == 0,
        "stack level must be a nonnegative integer")
    return debug.info(level + 1, "f") ~= nil
end

function __synx_debug_getcallstack_raw(offset)
    offset = offset or 0
    assert(type(offset) == "number" and offset >= 0 and offset <= 2147483645 and offset % 1 == 0,
        "stack offset must be a nonnegative integer")
    local stack, level = {}, offset + 2
    for _ = 1, 1000 do
        local fn = debug.info(level, "f")
        if fn == nil then break end
        local source, line, name = debug.info(fn, "sln")
        stack[#stack + 1] = { source = source, line = line, currentline = line,
            what = iscclosure(fn) and "C" or "Lua", name = name, func = fn }
        level += 1
    end
    return stack
end

function __synx_debug_index_raw(index, maximum, operation)
    assert(type(index) == "number" and index >= 1 and index <= 2147483647 and index % 1 == 0,
        operation .. ": index must be a positive integer")
    assert(maximum == nil or index <= maximum, operation .. ": index is out of range")
    return index
end

-- Reference Lua bodies for the ported debug.WRAPPER VM core. The product uses
-- the native implementations in native/debug.rs; the harness only has stock
-- Luau, so these keep the wrapper glue and debug_fidelity comparison runnable.
local builtin = debug
local builtin_info = builtin.info
local builtin_traceback = builtin.traceback
local native_iscclosure = iscclosure
local native_getfenv = __synx_getfenv_raw or getfenv
local MAX_DEBUG_LEVEL = 1000000
local function current_trampoline_active()
    local shared = rawget(getgenv(), "__synx_trampoline_shared")
    if type(shared) ~= "table" then return nil end
    if type(shared.active_for_thread) == "function" then return shared.active_for_thread() end
    return shared.active
end
local proto_entry = __synx_debug_proto_entry_raw
local resolve_function = __synx_debug_resolve_function_raw
local is_hidden_function = __synx_debug_is_hidden_function_raw
local numeric_argument = __synx_debug_numeric_argument_raw
local integer_argument = __synx_debug_integer_argument_raw
local raise_argument_error = __synx_debug_raise_argument_error_raw
local validate_info_options = __synx_debug_validate_info_options_raw
local remap_info_results = __synx_debug_remap_info_results_raw

function __synx_debug_vm_init_raw(native_getfenv, native_iscclosure, builtin_info,
    builtin_traceback, trampoline_shared, getgc)
    __synx_bind_trampoline_raw(trampoline_shared)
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

__synx_debug_info_impl_raw = info_impl
__synx_debug_getinfo_impl_raw = getinfo_impl
__synx_debug_traceback_impl_raw = traceback_impl
__synx_debug_error_impl_raw = error_impl
__synx_debug_getfenv_impl_raw = getfenv_impl
