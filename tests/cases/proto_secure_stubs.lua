-- Lua stand-ins for the proto_hook Section D natives the harness injects.
-- Each one mirrors the body that moved into native/proto_hook_env.rs.
proto_hook_deps = proto_hook_deps or {}
function __synx_seal_equal_raw(left, right)
    if type(left) ~= "string" or type(right) ~= "string" or #left ~= #right then return false end
    local difference = 0
    for index = 1, #left do
        difference = bit32.bor(difference,
            bit32.bxor(string.byte(left, index), string.byte(right, index)))
    end
    return difference == 0
end
function __synx_same_instance_raw(left, right)
    if rawequal(left, right) then return true end
    if typeof(left) ~= "Instance" or typeof(right) ~= "Instance" then return false end
    if type(__synapse_compareinstances_raw) == "function" then
        local ok, equal = pcall(__synapse_compareinstances_raw, left, right)
        return ok and equal == true
    end
    return left == right
end
function __synx_script_environment_for_raw(script)
    local class = script.ClassName
    local ok, environment
    if class == "ModuleScript" then ok, environment = pcall(getmenv, script)
    else ok, environment = pcall(getsenv, script) end
    if ok and type(environment) == "table" then return environment end
    return nil
end
function __synx_script_line_limit_raw(script)
    local ok, source = pcall(function() return script.Source end)
    if ok and type(source) == "string" then
        local count = 1
        for _ in string.gmatch(source, "\n") do count += 1 end
        return count
    end
    return 1000
end

local SEAL_PREFIX = "SYNSEAL1:"
local SEAL_KEY = "offline-seal-key"
local SEAL_MAX_SOURCE = 1024 * 1024
local SEAL_MAX_TOKEN = 2 * 1024 * 1024

function __synx_create_secure_function_raw(source)
    assert(type(source) == "string",
        "bad argument #1 to 'create_secure_function' (string expected, got " .. type(source) .. ")")
    assert(#source <= SEAL_MAX_SOURCE, "create_secure_function source exceeds 1 MiB")
    local iv = crypt.generatebytes(16)
    local ciphertext, used_iv = crypt.encrypt(source, SEAL_KEY, iv, "CTR")
    assert(type(ciphertext) == "string" and type(used_iv) == "string",
        "create_secure_function encryption failed")
    local tag = crypt.hmac(SEAL_KEY, used_iv .. "." .. ciphertext, "sha256")
    return SEAL_PREFIX .. used_iv .. "." .. tag .. "." .. ciphertext
end

function __synx_open_secure_function_raw(sealed, operation)
    assert(type(sealed) == "string",
        "bad argument #1 to '" .. operation .. "' (string expected, got " .. type(sealed) .. ")")
    assert(#sealed <= SEAL_MAX_TOKEN, operation .. " code is too large")
    assert(string.sub(sealed, 1, #SEAL_PREFIX) == SEAL_PREFIX,
        operation .. " expects code created by syn.create_secure_function")
    local iv, tag, ciphertext = string.match(string.sub(sealed, #SEAL_PREFIX + 1),
        "^([%w%+/=]+)%.([%w%+/=]+)%.([%w%+/=]+)$")
    if iv == nil then error(operation .. " code is malformed", 2) end
    local expected = crypt.hmac(SEAL_KEY, iv .. "." .. ciphertext, "sha256")
    if not __synx_seal_equal_raw(expected, tag) then
        error(operation .. " code failed integrity verification", 2)
    end
    local ok, source = pcall(crypt.decrypt, ciphertext, SEAL_KEY, iv, "CTR")
    if not ok or type(source) ~= "string" then
        error(operation .. " code could not be opened", 2)
    end
    if #source > SEAL_MAX_SOURCE then error(operation .. " source exceeds 1 MiB", 2) end
    return source
end

function __synx_compile_secure_source_raw(source)
    local compiled, reason = loadstring(source, "=syn.secure")
    assert(type(compiled) == "function", reason or "secure function could not be compiled")
    if type(setstackhidden) == "function" then
        pcall(setstackhidden, compiled, true)
    end
    return compiled
end

function __synx_run_secure_function_raw(sealed)
    local compiled = __synx_compile_secure_source_raw(
        __synx_open_secure_function_raw(sealed, "run_secure_function"))
    compiled()
    return nil
end

function __synx_secrun_raw(value)
    if type(value) == "string" and string.sub(value, 1, #SEAL_PREFIX) == SEAL_PREFIX then
        return __synx_run_secure_function_raw(value)
    end
    assert(type(value) == "string",
        "bad argument #1 to 'secrun' (string expected, got " .. type(value) .. ")")
    assert(#value <= SEAL_MAX_SOURCE, "secrun source exceeds 1 MiB")
    local compiled = __synx_compile_secure_source_raw(value)
    compiled()
    return nil
end

-- The protect family is native at runtime; this copy keeps the old Lua
-- contract exercised offline. value_typeof/compare_instances were
-- upvalues of the original syn block.
value_typeof = typeof
compare_instances = __synapse_compareinstances_raw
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

__synx_protect_gui_raw = protect_gui
__synx_unprotect_gui_raw = unprotect_gui

function __synx_secure_call_raw(func, script_or_options, ...)
    assert(type(func) == "function",
        "bad argument #1 to 'secure_call' (function expected, got " .. type(func) .. ")")
    local script, environment, line_number
    if typeof(script_or_options) == "Instance" then
        script = script_or_options
    elseif type(script_or_options) == "table" then
        script = rawget(script_or_options, "Script")
        environment = rawget(script_or_options, "Environment")
        line_number = rawget(script_or_options, "LineNumber")
    else
        error("bad argument #2 to 'secure_call' (LocalScript, ModuleScript, or table expected, got "
            .. typeof(script_or_options) .. ")", 2)
    end
    assert(typeof(script) == "Instance",
        "bad argument #2 to 'secure_call' (Script must be an Instance)")
    local class = script.ClassName
    assert(class == "LocalScript" or class == "ModuleScript" or class == "Script",
        "bad argument #2 to 'secure_call' (LocalScript or ModuleScript expected, got "
        .. tostring(class) .. ")")
    if environment ~= nil then
        assert(type(environment) == "table", "secure_call Environment must be a table")
    else
        environment = __synx_script_environment_for_raw(script)
        if environment == nil then
            local ok, fallback = pcall(getfenv, func)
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
        line_number = math.random(1, __synx_script_line_limit_raw(script))
    end
    local results = table.pack(trampolinecall(func, {}, {
        script = script,
        env = environment,
        identity = 2,
        __line = line_number,
        __spoof_caller = true,
    }, ...))
    if not results[1] then error(results[2], 0) end
    return table.unpack(results, 2, results.n)
end
