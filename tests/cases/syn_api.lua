
local passed, failed = 0, 0
local function check(name, condition, detail)
    if condition then passed += 1 else failed += 1; print("FAIL " .. name .. " " .. tostring(detail or "")) end
end
local function pack(...) return table.pack(...) end
local env = { syn = {} }
function getgenv() return env end
function typeof(value)
    if type(value) == "table" and value.__instance then return "Instance" end
    return type(value)
end
function __synapse_compareinstances_raw(left, right)
    return rawequal(left, right) or (type(left)=="table" and type(right)=="table" and left.__id ~= nil and left.__id == right.__id)
end
local game = { __instance = true, __id = "game" }
function getfenv(value) return { fallback = true, argtype = type(value) } end
function getsenv(script) return script.__env end
function getmenv(module) return module.__env end
local native_loadstring = loadstring or load
function loadstring(source, chunk)
    return native_loadstring(source, chunk or "=test")
end
function setstackhidden(fn, hidden) end
crypt = {}
function crypt.generatebytes(n) return "QUJDREVGR0hJSktMTU5PQQ==" end
local function mock_encode(data)
    return (string.gsub(data, ".", function(c) return string.format("%02x", string.byte(c)) end))
end
local function mock_decode(data)
    return (string.gsub(data, "%x%x", function(h) return string.char(tonumber(h, 16)) end))
end
function crypt.encrypt(data, key, iv, mode) return mock_encode(data), iv end
function crypt.decrypt(data, key, iv, mode) return mock_decode(data) end
function crypt.hmac(key, text, alg)
    local sum = 0
    for i = 1, #text do sum = (sum + string.byte(text, i) * (i % 7 + 1)) % 251 end
    return string.format("%024d", sum)
end
local trampoline_calls = {}
function trampolinecall(target, callstack, options, ...)
    trampoline_calls[#trampoline_calls + 1] = { target = target, callstack = callstack, options = options, args = table.pack(...) }
    local results = table.pack(pcall(target, ...))
    if results[1] then return true, table.unpack(results, 2, results.n) end
    return false, results[2]
end
-- protect_gui hook mocks
local current_method = nil
local executor_caller = false
local hooked_replacement = nil
function getnamecallmethod() return current_method end
function checkcaller() return executor_caller end
local function previous_dispatch(self, ...)
    local name = "raw_" .. tostring(current_method)
    local method = self[name]
    assert(type(method) == "function", "missing mock method " .. name)
    return method(self, ...)
end
function hookmetamethod(object, method, replacement)
    assert(object == game and method == "__namecall" and type(replacement) == "function")
    hooked_replacement = replacement
    return previous_dispatch
end
local function namecall(self, method, ...)
    local old = current_method
    current_method = method
    local results = table.pack(hooked_replacement(self, ...))
    current_method = old
    return table.unpack(results, 1, results.n)
end
local next_id = 0
local function inst(name, class)
    next_id += 1
    local object = { __instance = true, __id = next_id, Name = name, ClassName = class, Parent = nil, children = {} }
    function object:GetChildren()
        local copy = {}
        for i = 1, #self.children do copy[i] = self.children[i] end
        return copy
    end
    function object:IsA(class_name)
        return class_name == "Instance" or class_name == self.ClassName
    end
    function object:AddChild(child)
        child.Parent = self
        self.children[#self.children + 1] = child
        return child
    end
    function object:raw_FindFirstChild(name, recursive)
        local queue = self:GetChildren()
        local index = 1
        while index <= #queue do
            local child = queue[index]; index += 1
            if child.Name == name then return child end
            if recursive then for _, c in ipairs(child:GetChildren()) do queue[#queue + 1] = c end end
        end
        return nil
    end
    function object:raw_FindFirstChildOfClass(class_name, recursive)
        local queue = self:GetChildren()
        local index = 1
        while index <= #queue do
            local child = queue[index]; index += 1
            if child.ClassName == class_name then return child end
            if recursive then for _, c in ipairs(child:GetChildren()) do queue[#queue + 1] = c end end
        end
        return nil
    end
    function object:raw_FindFirstChildWhichIsA(class_name, recursive)
        local queue = self:GetChildren()
        local index = 1
        while index <= #queue do
            local child = queue[index]; index += 1
            if child:IsA(class_name) then return child end
            if recursive then for _, c in ipairs(child:GetChildren()) do queue[#queue + 1] = c end end
        end
        return nil
    end
    function object:raw_GetChildren()
        return self:GetChildren()
    end
    function object:raw_GetDescendants()
        local result = {}
        local queue = self:GetChildren()
        local index = 1
        while index <= #queue do
            local child = queue[index]; index += 1
            result[#result + 1] = child
            for _, c in ipairs(child:GetChildren()) do queue[#queue + 1] = c end
        end
        return result
    end
    return object
end



local genv = env
local function mark_forwarder(callback) return callback end
local syn_calls = {}
cache = {
    replace = function(instance, replacement) syn_calls[#syn_calls + 1] = {"cache_replace", instance, replacement}; return "replaced" end,
    invalidate = function(instance) syn_calls[#syn_calls + 1] = {"cache_invalidate", instance}; return "invalidated" end,
    iscached = function(instance) syn_calls[#syn_calls + 1] = {"is_cached", instance}; return true end,
}
local mock_thread_identity = 8
function setthreadidentity(identity) mock_thread_identity = identity; syn_calls[#syn_calls + 1] = {"set_identity", identity}; return true end
function getthreadidentity() return mock_thread_identity end
function setclipboard(content) syn_calls[#syn_calls + 1] = {"clipboard", content}; return nil end
function queue_on_teleport(source) syn_calls[#syn_calls + 1] = {"queue_teleport", source}; return nil end
function clearqueueonteleport() syn_calls[#syn_calls + 1] = {"clear_teleport"}; return nil end
function request(options) syn_calls[#syn_calls + 1] = {"request", options}; return { ok = true } end

local syn_crypt_legacy = crypt
-- @@INSERT_PROTO_HELPERS@@
-- @@INSERT_PRELUDE_SYN@@
local syn_before_proto = rawget(env, "syn")
-- @@INSERT_PROTO_SYN@@


local syn = rawget(env, "syn")
check("syn kept identity", syn == syn_before_proto)
check("cache_replace route", syn.cache_replace("a", "b") == "replaced" and syn_calls[1][1] == "cache_replace")
check("cache_invalidate route", syn.cache_invalidate("a") == "invalidated" and syn_calls[2][1] == "cache_invalidate")
check("is_cached route", syn.is_cached("a") == true and syn_calls[3][1] == "is_cached")
syn.set_thread_identity(3)
check("identity route", syn.get_thread_identity() == 3 and syn_calls[4][1] == "set_identity")
syn.set_thread_identity(8)
check("clipboard route", syn.write_clipboard("hello") == nil and syn_calls[#syn_calls][1] == "clipboard")
check("queue teleport route", syn.queue_on_teleport("print(1)") == nil and syn_calls[#syn_calls][1] == "queue_teleport")
check("clear teleport route", syn.clear_teleport_queue() == nil and syn_calls[#syn_calls][1] == "clear_teleport")
local request_options = { Url = "https://example.invalid" }
local request_result = syn.request(request_options)
check("request route", request_result.ok == true and syn_calls[#syn_calls][1] == "request" and syn_calls[#syn_calls][2] == request_options)
check("is_beta", syn.is_beta() == false)
check("crypto aliases", syn.crypt == syn_crypt_legacy and syn.crypto == syn_crypt_legacy)
check("clear teleport in syn", type(syn.clear_teleport_queue) == "function")
check("syn table", type(syn) == "table")
for _, name in ipairs({"secure_call","protect_gui","unprotect_gui","create_secure_function","run_secure_function","secrun"}) do
    check("present " .. name, type(syn[name]) == "function", type(syn[name]))
end
-- secure function tokens
local state = 0
function __capture(value) state = value end
local token = syn.create_secure_function("__capture(17)")
check("token string", type(token) == "string" and string.sub(token, 1, #"SYNSEAL1:") == "SYNSEAL1:", token)
syn.run_secure_function(token)
check("run token", state == 17, state)
local token2 = syn.create_secure_function("__capture(23)")
check("nondeterministic token", token ~= token2)
local tampered = token2:sub(1, -2) .. (token2:sub(-1) == "A" and "B" or "A")
local ok, reason = pcall(syn.run_secure_function, tampered)
check("tamper rejected", not ok, reason)
ok, reason = pcall(syn.run_secure_function, "__capture(99)")
check("raw source rejected", not ok and state == 17, reason)
syn.secrun("__capture(31)")
check("secrun raw", state == 31, state)
syn.secrun(token)
check("secrun token", state == 17, state)
local token_err = syn.create_secure_function("error('secure boom')")
ok, reason = pcall(syn.run_secure_function, token_err)
check("secure error propagates", not ok and string.find(tostring(reason), "secure boom", 1, true) ~= nil, reason)
ok, reason = pcall(syn.create_secure_function, 12)
check("create type validation", not ok, reason)

-- secure_call forwarding
local calls_before = #trampoline_calls
local function cb(a, b, c) return a + b, c end
local script = inst("Script", "LocalScript")
script.Source = "line1\nline2\nline3\nline4"
local ret1, ret2 = syn.secure_call(cb, { Script = script, Environment = { marker = 1 }, LineNumber = 3 }, 4, 5, "x")
check("secure_call returns", ret1 == 9 and ret2 == "x", tostring(ret1) .. "," .. tostring(ret2))
local call = trampoline_calls[#trampoline_calls]
check("secure_call options", call and call.options.script == script and call.options.env.marker == 1
    and call.options.identity == 2 and call.options.__line == 3 and call.options.__spoof_caller == true)
check("secure_call args", call and call.args.n == 3 and call.args[1] == 4 and call.args[2] == 5 and call.args[3] == "x")
local rets = table.pack(syn.secure_call(function() return nil, 2 end, script))
check("secure_call nil returns", rets.n == 2 and rets[1] == nil and rets[2] == 2, tostring(rets.n))
ok, reason = pcall(syn.secure_call, function() error("boom-secure") end, script)
check("secure_call error propagates", not ok and string.find(tostring(reason), "boom-secure", 1, true) ~= nil, reason)
-- default env/line from script
script.__env = { default = true }
syn.secure_call(function() end, script)
call = trampoline_calls[#trampoline_calls]
check("secure_call default env", call.options.env == script.__env)
check("secure_call default line", call.options.__line >= 1 and call.options.__line <= 4, call.options.__line)
-- module default env
local module = inst("Module", "ModuleScript")
module.__env = { mod = true }
syn.secure_call(function() end, module)
call = trampoline_calls[#trampoline_calls]
check("secure_call module env", call.options.env == module.__env)
-- invalid args
ok = pcall(syn.secure_call, 1, script); check("secure_call bad func", not ok)
ok = pcall(syn.secure_call, function() end, "x"); check("secure_call bad script", not ok)
ok = pcall(syn.secure_call, function() end, { Script = script, LineNumber = -1 }); check("secure_call bad line", not ok)
ok = pcall(syn.secure_call, function() end, { Script = script, Environment = 5 }); check("secure_call bad env", not ok)

-- protect_gui hook
local top = inst("Top", "Folder")
local safe = inst("Safe", "Folder")
local safe_child = inst("Wanted", "Folder")
safe:AddChild(safe_child)
local protected = inst("Protected", "Folder")
local protected_child = inst("Wanted", "Frame")
protected:AddChild(protected_child)
local dup_protected = inst("Dup", "Folder")
local dup_safe = inst("Dup", "Folder")
top:AddChild(safe); top:AddChild(protected); top:AddChild(dup_protected); top:AddChild(dup_safe)
syn.protect_gui(protected)
syn.protect_gui(dup_protected)
syn.protect_gui(protected) -- idempotent
check("hook installed", hooked_replacement ~= nil)
-- non-executor view
executor_caller = false
check("recursive find skips protected subtree", namecall(top, "FindFirstChild", "Wanted", true) == safe_child)
check("recursive find skips protected root", namecall(top, "FindFirstChild", "Protected", true) == nil)
check("recursive class find skips protected", namecall(top, "FindFirstChildOfClass", "Frame", true) == nil or namecall(top, "FindFirstChildOfClass", "Frame", true) ~= protected_child)
check("recursive isa find", namecall(top, "FindFirstChildWhichIsA", "Frame", true) == nil)
check("direct duplicate find skips protected", namecall(top, "FindFirstChild", "Dup", false) == dup_safe)
local children_view = namecall(top, "GetChildren")
check("children filter", #children_view == 2 and children_view[1] == safe and children_view[2] == dup_safe, #children_view)
local descendants = namecall(top, "GetDescendants")
local saw_protected, saw_wanted = false, false
for _, item in ipairs(descendants) do
    if item == protected or item == protected_child or item == dup_protected then saw_protected = true end
    if item == protected_child then saw_wanted = true end
end
check("descendants filter", not saw_protected and not saw_wanted, #descendants)
check("protected root hides recursive", namecall(protected, "FindFirstChild", "Wanted", true) == nil)
check("protected root children empty", #namecall(protected, "GetChildren") == 0)
-- executor view sees everything
executor_caller = true
check("executor sees protected", namecall(top, "FindFirstChild", "Protected", true) == protected)
check("executor children raw", #namecall(top, "GetChildren") == 4)
executor_caller = false
-- unprotect
ok, reason = pcall(syn.unprotect_gui, safe)
check("unprotect nonprotected errors", not ok, reason)
syn.unprotect_gui(protected)
check("unprotect exposes subtree", namecall(top, "FindFirstChildOfClass", "Frame", true) == protected_child)
syn.unprotect_gui(dup_protected)
check("unprotect exposes dup", namecall(top, "FindFirstChild", "Dup", false) == dup_protected)
check("remaining protection unaffected", namecall(top, "FindFirstChild", "Dup", false) == dup_protected)
-- bad args
ok = pcall(syn.protect_gui, 5); check("protect bad arg", not ok)
ok = pcall(syn.unprotect_gui, 5); check("unprotect bad arg", not ok)

print(string.format("RESULT passed=%d failed=%d", passed, failed))
if failed > 0 then error("mock tests failed") end
