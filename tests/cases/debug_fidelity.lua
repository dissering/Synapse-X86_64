local out = {}
local function emit(key, ...)
    local values = table.pack(...)
    local parts = { key }
    for index = 1, values.n do
        local value = values[index]
        if type(value) == "function" then
            parts[#parts + 1] = "fn:" .. tostring(debug.info(value, "n"))
        else
            parts[#parts + 1] = tostring(value)
        end
    end
    out[#out + 1] = table.concat(parts, "\t")
end

local function meta(fn)
    local s, l, n, a, v, id = debug.info(fn, "slnaf")
    return s, l, n, a, v, rawequal(id, fn)
end

emit("meta.info", meta(debug.info))
emit("meta.traceback", meta(debug.traceback))
emit("meta.error", meta(error))
emit("meta.getfenv", meta(getfenv))
emit("meta.print", meta(print))
emit("meta.assert", meta(assert))

local function inner()
    local a = debug.info(1, "f")
    local b = debug.info(2, "f")
    local c = debug.info(0, "f")
    return a == inner, b == outer, c == debug.info, debug.info(0, "slnaf")
end
function outer() return inner() end
emit("levels", outer())

local function lvl(level)
    return debug.info(level, "f")
end
local function call_lvl(level)
    return lvl(level)
end
emit("lvl1", call_lvl(1) == lvl)
emit("lvl2", call_lvl(2) == call_lvl)
emit("lvlstr", call_lvl("1") == lvl)
emit("lvlfloat", call_lvl(1.9) == lvl)
emit("lvlnine", call_lvl(0.9) == debug.info)

local function bad_level(level, opts)
    return debug.info(level, opts)
end
local ok, err = pcall(bad_level, -1, "s")
emit("info.neg", ok, err)
ok, err = pcall(bad_level, -0.5, "sl")
emit("info.negfraction", ok, err)
ok, err = pcall(bad_level, "x", "s")
emit("info.badstr", ok, err)
ok, err = pcall(bad_level, true, "s")
emit("info.badbool", ok, err)
ok, err = pcall(bad_level, nil, "s")
emit("info.badnil", ok, err)
ok, err = pcall(bad_level, 1, nil)
emit("info.optsnil", ok, err)
ok, err = pcall(bad_level, 1, "x")
emit("info.optbad", ok, err)
ok, err = pcall(bad_level, 1, "ss")
emit("info.optdup", ok, err)
ok, err = pcall(bad_level, 1, "5")
emit("info.optnum", ok, err)
ok, err = pcall(debug.info, 1, "s", true)
emit("info.extraarg", ok, type(err))

local function t_plain()
    local a = debug.info(1, "s")
    return a == debug.info(t_plain, "s")
end
emit("info.source_same", t_plain())

local function err_one() error("boom") end
local function err_two() error("boom", 2) end
local function err_wrap() err_two() end
local ok1, e1 = pcall(err_one)
emit("err.default", ok1, e1)
local ok2, e2 = pcall(err_wrap)
emit("err.level2", ok2, e2)
local ok3, e3 = pcall(function() error("boom", 0) end)
emit("err.level0", ok3, e3)
local ok4, e4 = pcall(function() error(42) end)
emit("err.number", ok4, e4, type(e4))
local ok5, e5 = pcall(function() error({ tag = true }) end)
emit("err.table", ok5, type(e5), type(e5) == "table" and e5.tag)
local ok6, e6 = pcall(function() error("boom", "x") end)
emit("err.badlevel", ok6, e6)
local ok7, e7 = pcall(function() error("boom", true) end)
emit("err.boollevel", ok7, e7)
local ok8, e8 = pcall(function() error("boom", 0.5) end)
emit("err.halflevel", ok8, e8)
local ok9, e9 = pcall(function() error("boom", 1.5) end)
emit("err.onehalflevel", ok9, e9)
local ok10, e10 = pcall(function() error("boom", math.huge) end)
emit("err.inflevel", ok10, e10)
local ok11, e11 = pcall(function() error("boom", "1") end)
emit("err.strlevel", ok11, e11)

local function tb_default() return debug.traceback("msg") end
local function tb_level(level) return debug.traceback("msg", level) end
local function tb_wrap(level) return tb_level(level) end
emit("tb.default", tb_default())
emit("tb.lvl0", tb_wrap(0))
emit("tb.lvl1", tb_wrap(1))
emit("tb.lvl2", tb_wrap(2))
emit("tb.lvl9", tb_wrap(9))
emit("tb.float", tb_wrap(1.9))
emit("tb.nomsg", debug.traceback())
emit("tb.empty", debug.traceback(""))
local okb, eb = pcall(function() return debug.traceback("msg", "x") end)
emit("tb.bad", okb, eb)
local okn, en = pcall(function() return debug.traceback("msg", -1) end)
emit("tb.neg", okn, en)
local okm, em = pcall(function() return debug.traceback({}) end)
emit("tb.badmsg", okm, em)
emit("tb.nummsg", debug.traceback(123))

local env0 = getfenv(0)
local function same_env(value)
    if rawequal(value, env0) then return "SAME0" end
    return type(value)
end
local function gf(...)
    local okg, value = pcall(getfenv, ...)
    if not okg then return "ERR:" .. tostring(value) end
    return same_env(value)
end
emit("gf.noarg", gf())
emit("gf.nil", gf(nil))
emit("gf.zero", gf(0))
emit("gf.one", gf(1))
emit("gf.two", gf(2))
emit("gf.neg", gf(-1))
emit("gf.negfraction", gf(-0.5))
emit("gf.str1", gf("1"))
emit("gf.strfloat", gf("1.9"))
emit("gf.strspace", gf(" 1 "))
emit("gf.strx", gf("x"))
emit("gf.bool", gf(true))
emit("gf.table", gf({}))
emit("gf.float", gf(1.9))
emit("gf.half", gf(0.5))
emit("gf.huge", gf(1e10))
emit("gf.inf", gf(math.huge))
emit("gf.nan", gf(0 / 0))
local function direct_bad(x) return getfenv(x) end
local okg, eg = pcall(direct_bad, "x")
emit("gf.direct.strx", okg, eg)
okg, eg = pcall(direct_bad, -1)
emit("gf.direct.neg", okg, eg)
okg, eg = pcall(direct_bad, 1000)
emit("gf.direct.range", okg, eg)
emit("gf.print", same_env(getfenv(print)))
emit("gf.self", same_env(getfenv(getfenv)))
local custom_fn = function() end
local custom_env = { marker = 7 }
setfenv(custom_fn, custom_env)
emit("gf.custom", rawequal(getfenv(custom_fn), custom_env), getfenv(custom_fn).marker)
local captured_getfenv = getfenv
local function read_call_env() return captured_getfenv(1) end
setfenv(read_call_env, custom_env)
emit("gf.call_custom", rawequal(read_call_env(), custom_env))

print(table.concat(out, "\n"))
