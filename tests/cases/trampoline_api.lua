
local passed, failed = 0, 0
local function check(name, condition, detail)
    if condition then passed += 1 else failed += 1; print("FAIL " .. name .. " " .. tostring(detail or "")) end
end
local function pack(...) return table.pack(...) end
local global_env = getfenv()
local raw_executor_caller = true
local raw_calling_script = "raw-script"
local native_identity = 8
function checkcaller() return raw_executor_caller end
function getthreadidentity() return native_identity end
function setthreadidentity(value)
    if type(value) ~= "number" or value ~= math.floor(value) or value < 2 or value > 8 then return false end
    native_identity = value
    return true
end
function getcallingscript() return raw_calling_script end
local test_thread_contexts = setmetatable({}, { __mode = "k" })
function __set_test_thread_context(thread, script, env, identity)
    test_thread_contexts[thread] = { script = script, env = env, identity = identity }
end
function getscriptfromthread(thread)
    if thread == nil then return nil end
    local record = test_thread_contexts[thread]
    if record ~= nil then return record.script end
    return thread.__script
end
function __synapse_getthreadidentity_thread_raw(thread)
    if type(thread) ~= "thread" then return nil, "expected thread" end
    local record = test_thread_contexts[thread]
    local identity = record and record.identity or thread.__identity
    if type(identity) ~= "number" then return nil, "thread identity is unreadable" end
    return identity
end
function gettenv(thread)
    if thread == nil then return global_env end
    local record = test_thread_contexts[thread]
    if record ~= nil then return record.env end
    return thread.__env or {}
end
function getrenv() return global_env end
function getreg() return {} end
function typeof(value)
    if type(value) == "table" and value.__instance then return "Instance" end
    return type(value)
end
function __synapse_compareinstances_raw(left, right)
    return rawequal(left, right) or (type(left)=="table" and type(right)=="table" and left.__id ~= nil and left.__id == right.__id)
end
local game = { __instance = true, __id = "game" }
function islclosure() return true end
function clonefunction(fn) return fn end
function getsenv(script) return script.__env end
function getmenv(module) return module.__env end
function setstackhidden(fn, hidden) end
crypt = {}
local function mock_encode(data) return (string.gsub(data, ".", function(c) return string.format("%02x", string.byte(c)) end)) end
local function mock_decode(data) return (string.gsub(data, "%x%x", function(h) return string.char(tonumber(h, 16)) end)) end
function crypt.generatebytes(n) return "QUJDREVGR0hJSktMTU5PQQ==" end
function crypt.encrypt(data, key, iv, mode) return mock_encode(data), iv end
function crypt.decrypt(data, key, iv, mode) return mock_decode(data) end
function crypt.hmac(key, text, alg)
    local sum = 0
    for i = 1, #text do sum = (sum + string.byte(text, i) * (i % 7 + 1)) % 251 end
    return string.format("%024d", sum)
end
function loadstring(source, chunk) return _G.loadstring(source, chunk or "=test") end
rawset(getgenv(), "syn", {})



-- @@INSERT_PROTO_TRAMPOLINE@@
-- @@INSERT_PROTO_HELPERS@@
-- @@INSERT_PROTO_SYN@@




local syn = rawget(getgenv(), "syn")
local wrapped_getfenv = getfenv
local function make_script(name, source)
    local s = { __instance = true, __id = name, Name = name, ClassName = "LocalScript", Source = source or "a\nb\nc\nd\ne" }
    s.__env = setmetatable({ script_marker = name }, { __index = global_env })
    return s
end
local script = make_script("TestScript", "one\ntwo\nthree")
local target_env = setmetatable({ env_marker = "target" }, { __index = global_env })
local original_env = getfenv()
local function target(a, b)
    return a + b,
        getthreadidentity(),
        checkcaller(),
        getcallingscript(),
        getfenv(1).env_marker or getfenv(1).script_marker,
        debug.info(1, "l"),
        debug.info(2, "l"),
        debug.getinfo(1).currentline,
        debug.getinfo(2)
end
local p = table.pack(syn.secure_call(target, { Script = script, Environment = target_env, LineNumber = 42 }, 3, 4))
check("secure_call result count", p.n == 9, p.n)
check("secure_call sum", p[1] == 7, p[1])
check("secure_call identity", p[2] == 2, p[2])
check("secure_call checkcaller", p[3] == false, p[3])
check("secure_call script", p[4] == script, p[4])
check("secure_call env", p[5] == "target", p[5])
check("secure_call debug.info line1", p[6] == 42, p[6])
check("secure_call debug.info line2 hidden", p[7] == nil, p[7])
check("secure_call getinfo currentline", p[8] == 42, p[8])
check("secure_call getinfo level2 hidden", p[9] == nil, p[9])
check("native identity restored", native_identity == 8, native_identity)
check("checkcaller restored", checkcaller() == true)
check("calling script restored", getcallingscript() == "raw-script")
check("debug.info line restored", debug.info(target, "l") ~= 42)
setfenv(target, original_env)
-- module + script_only options
local module = make_script("Module", "x")
module.ClassName = "ModuleScript"
local seen_script, seen_env
syn.secure_call(function()
    seen_script = getcallingscript()
    seen_env = getfenv(1).script_marker
end, { Script = module, LineNumber = 1 })
check("module script spoof", seen_script == module, seen_script)
check("module env spoof", seen_env == "Module", seen_env)
-- errors propagate and restore
local ok, err = pcall(syn.secure_call, function() error("secure boom") end, { Script = script, LineNumber = 2 })
check("secure_call error", not ok and string.find(tostring(err), "secure boom", 1, true) ~= nil, err)
check("secure_call error restored", native_identity == 8 and checkcaller() == true)
-- fake callstack frame via trampolinecall directly
local function fake_caller() end
local function show(level, opt) return debug.info(level, opt) end
local function probe()
    local s, n, l, a, v = debug.info(2, "snla")
    local s3, l3 = debug.info(3, "sl")
    return s, n, l, a, v, s3, l3
end
local r = table.pack(trampolinecall(probe, {
    { func = fake_caller, currentline = 77 },
}, { script = script, identity = 3, env = target_env }))
check("trampoline ok", r[1] == true, r[2])
local s2, n2, l2, a2, v2, s3, l3 = r[2], r[3], r[4], r[5], r[6], r[7], r[8]
check("trampoline frame source", s2 == debug.info(fake_caller, "s"), s2)
check("trampoline frame name", type(n2) == "string", n2)
check("trampoline frame line", l2 == 77, l2)
check("trampoline frame arity", type(a2) == "number" and type(v2) == "boolean", tostring(a2) .. "," .. tostring(v2))
check("trampoline deeper frame hidden", s3 == nil and l3 == nil, tostring(s3) .. "," .. tostring(l3))
print("TRAMPOLINE PROBE", r[1], r[2], r[3], r[4], r[5], r[6], r[7], r[8])
-- variable constants / return values with nils
local multi = table.pack(syn.secure_call(function() return nil, 9, nil, "z" end, { Script = script, LineNumber = 1 }))
check("nil returns preserved", multi.n == 4 and multi[1] == nil and multi[2] == 9 and multi[3] == nil and multi[4] == "z", multi.n)
-- yield inside secure_call via coroutine if supported
local co = coroutine.create(function()
    return syn.secure_call(function(a) coroutine.yield(a + 1); return a + 2 end, { Script = script, LineNumber = 2 }, 10)
end)
local rok, y = coroutine.resume(co)
check("secure_call yielded", rok == true and y == 11, tostring(y))
local rok2, res = coroutine.resume(co)
check("secure_call resumed", rok2 == true and res == 12, tostring(res))
check("identity restored after yield", native_identity == 8 and checkcaller() == true)

-- V3 callstack field precedence and environment
local v3_probe = function()
    local s, n, l, a, v = debug.info(2, "snla")
    return s, n, l, a, v, getfenv(2)
end
local v3_entry_env = setmetatable({ entry_marker = "entry" }, { __index = global_env })
local v3_result = table.pack(trampolinecall(v3_probe, {
    { func = fake_caller, currentline = 88, source = "wrong-source", name = "wrong-name",
      numparams = 99, is_vararg = true, env = v3_entry_env },
}, {}))
check("v3 func overrides fields", v3_result[1] == true and v3_result[2] == debug.info(fake_caller, "s")
    and v3_result[3] == debug.info(fake_caller, "n") and v3_result[4] == 88, tostring(v3_result[4]))
local expected_nparams, expected_vararg = debug.info(fake_caller, "a")
check("v3 func overrides arity", v3_result[5] == expected_nparams and v3_result[6] == (expected_vararg == true),
    tostring(v3_result[5]) .. "," .. tostring(v3_result[6]))
check("v3 entry env getfenv", v3_result[7] == v3_entry_env)
local v3_plain = table.pack(trampolinecall(function()
    local s, n, l, a, v = debug.info(2, "snla")
    return s, n, l, a, v, getfenv(2)
end, {
    { source = "plain-source", name = "plain-name", numparams = 4, is_vararg = true,
      currentline = 12, env = v3_entry_env },
}, {}))
check("v3 explicit fields without func", v3_plain[1] == true and v3_plain[2] == "plain-source"
    and v3_plain[3] == "plain-name" and v3_plain[4] == 12 and v3_plain[5] == 4
    and v3_plain[6] == true and v3_plain[7] == v3_entry_env,
    tostring(v3_plain[2]) .. "," .. tostring(v3_plain[3]) .. "," .. tostring(v3_plain[4]))
-- thread parent context presets script/env/identity and coroutine.running
local function temporary_env(env)
    setfenv(1, env)
end
local thread_script = { __instance = true, __id = "thread-script", Name = "ThreadScript", ClassName = "LocalScript" }
local thread_env = setmetatable({ thread_marker = true }, { __index = global_env })
local fake_thread = coroutine.create(function() end)
__set_test_thread_context(fake_thread, thread_script, thread_env, 5)
local running_before = coroutine.running()
local thread_target = function()
    return coroutine.running(), getcallingscript(), getthreadidentity(), checkcaller(),
        getfenv(1), gettenv(), gettenv(fake_thread)
end
local previous_thread_env = getfenv(thread_target)
local tr = table.pack(trampolinecall(thread_target, {}, { thread = fake_thread }))
setfenv(thread_target, previous_thread_env)
check("thread option ok", tr[1] == true, tr[2])
check("thread option running", tr[2] == fake_thread, tostring(tr[2]))
check("thread option script", tr[3] == thread_script, tostring(tr[3]))
check("thread option identity", tr[4] == 5, tostring(tr[4]))
check("thread option checkcaller", tr[5] == false, tostring(tr[5]))
check("thread option getfenv", tr[6] == thread_env, tostring(tr[6]))
check("thread option gettenv", tr[7] == thread_env and tr[8] == thread_env, tostring(tr[7]) .. "," .. tostring(tr[8]))
check("thread option restored", native_identity == 8 and checkcaller() == true
    and coroutine.running() == running_before and getcallingscript() == "raw-script"
    and gettenv() == global_env)
-- explicit overrides win over thread preset
local override_script = { __instance = true, __id = "override-script", Name = "Override", ClassName = "LocalScript" }
local override_env = setmetatable({ override = true }, { __index = global_env })
local override_target = function()
    return coroutine.running() == fake_thread, getcallingscript(), getthreadidentity(), getfenv(1)
end
local previous_override_env = getfenv(override_target)
local ov = table.pack(trampolinecall(override_target, {}, {
    thread = fake_thread, script = override_script, identity = 4, env = override_env,
}))
setfenv(override_target, previous_override_env)
check("thread option overrides", ov[1] == true and ov[2] == true and ov[3] == override_script
    and ov[4] == 4 and ov[5] == override_env)

print(string.format("RESULT passed=%d failed=%d", passed, failed))
if failed > 0 then error("real tests failed") end
