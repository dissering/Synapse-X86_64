-- Lua stand-ins for the debug helper natives. The offline harness prepends
-- this to the extracted debug.WRAPPER so the remaining VM-state functions are
-- still exercised without a guest.
local proto_proxies, original_aliases, marked_new_cclosures
local function_names, function_sources, function_lines, hidden_functions, builtin_error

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

function __synx_debug_index_raw(index, maximum, operation)
    assert(type(index) == "number" and index >= 1 and index <= 2147483647 and index % 1 == 0,
        operation .. ": index must be a positive integer")
    assert(maximum == nil or index <= maximum, operation .. ": index is out of range")
    return index
end
