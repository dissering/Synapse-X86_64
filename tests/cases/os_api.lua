-- os library contract for the executor environment view.
local passed, failed = 0, 0
local function check(name, condition, detail)
    if condition then passed += 1 else failed += 1; print("FAIL " .. name .. " " .. tostring(detail or "")) end
end

local stock_os = os
local stock_time = os.time
local stock_date = os.date
local stock_clock = os.clock
local stock_getenv = os.getenv
local getenv_calls = {}
__synx_os_getenv_raw = function(name)
    getenv_calls[#getenv_calls + 1] = name
    return "value:" .. name
end

-- @@INSERT_OS_WRAPPER@@

-- Shape and sandbox surface
check("os replaced", os ~= stock_os)
check("stock time untouched", stock_os.time == stock_time)
check("stock date untouched", stock_os.date == stock_date)
check("stock getenv untouched", stock_os.getenv == stock_getenv)
check("time is a function", type(os.time) == "function")
check("date is a function", type(os.date) == "function")
check("clock is a function", type(os.clock) == "function")
check("difftime is a function", type(os.difftime) == "function")
check("getenv is a function", type(os.getenv) == "function")
check("exit stays sandboxed", os.exit == nil)
check("remove stays sandboxed", os.remove == nil)
check("rename stays sandboxed", os.rename == nil)
check("execute stays sandboxed", os.execute == nil)
check("tmpname stays sandboxed", os.tmpname == nil)
check("setlocale stays sandboxed", os.setlocale == nil)

-- os.time
local before = stock_time()
local now = os.time()
local after = stock_time()
check("time returns epoch", type(now) == "number" and now >= before and now <= after,
    tostring(before) .. " <= " .. tostring(now) .. " <= " .. tostring(after))
check("time known utc table", os.time({ year = 2000, month = 1, day = 1, hour = 12 }) == 946728000,
    os.time({ year = 2000, month = 1, day = 1, hour = 12 }))
check("time field defaults", os.time({ year = 1970, month = 1, day = 1 }) == 12 * 3600)
check("time normalizes fields",
    os.time({ year = 1999, month = 13, day = 1 }) == os.time({ year = 2000, month = 1, day = 1 }))
check("time accepts numeric strings", os.time({ year = "2000", month = "1", day = "1", hour = "12" }) == 946728000)
check("time pre-epoch", os.time({ year = 1969, month = 12, day = 31, hour = 23, min = 59, sec = 59 }) == -1,
    tostring(os.time({ year = 1969, month = 12, day = 31, hour = 23, min = 59, sec = 59 })))
check("time missing day errors", not pcall(os.time, { year = 2000, month = 1 }))
check("time empty table errors", not pcall(os.time, {}))
check("time bad argument errors", not pcall(os.time, "2000"))
for _, sample in ipairs({ 0, 1, -1, 86400, -86400, 951782400, 1700000000, 4102444800 }) do
    local roundtrip = os.time(os.date("!*t", sample))
    check("time roundtrip " .. sample, roundtrip == sample, roundtrip)
end

-- os.date, UTC
check("date epoch", os.date("!%Y-%m-%d", 0) == "1970-01-01")
check("date leap day", os.date("!%Y-%m-%d", 951782400) == "2000-02-29")
check("date negative utc", os.date("!%Y-%m-%d", -86400) == "1969-12-31")
check("date far future", os.date("!%Y-%m-%d", 4102444800) == "2100-01-01")
check("date names", os.date("!%a %A %b %B", 0) == "Thu Thursday Jan January")
check("date numeric", os.date("!%j %p %y", 0) == "001 AM 70")
check("date percent", os.date("!%%", 0) == "%")
check("date time", os.date("!%H:%M:%S", 3661) == "01:01:01")
check("date twelve hour", os.date("!%I %p", 13 * 3600) == "01 PM")
check("date week numbers", os.date("!%U %W %w", 0) == "00 00 4", os.date("!%U %W %w", 0))
local parts = os.date("!*t", 0)
check("date table epoch", parts.year == 1970 and parts.month == 1 and parts.day == 1
    and parts.hour == 0 and parts.min == 0 and parts.sec == 0
    and parts.wday == 5 and parts.yday == 1 and parts.isdst == false)
parts = os.date("!*t", -1)
check("date table negative", parts.year == 1969 and parts.month == 12 and parts.day == 31
    and parts.hour == 23 and parts.min == 59 and parts.sec == 59
    and parts.wday == 4 and parts.yday == 365 and parts.isdst == false)
parts = os.date("!*t", 951782400)
check("date table leap", parts.year == 2000 and parts.month == 2 and parts.day == 29
    and parts.yday == 60 and parts.wday == 3 and parts.isdst == false)

-- os.date, local time (the stock library owns the timezone database)
local sample = 1700000000
check("date local matches stock",
    os.date("%Y-%m-%d %H:%M:%S", sample) == stock_date("%Y-%m-%d %H:%M:%S", sample))
check("date default format", os.date(nil, sample) == stock_date("%c", sample))
local local_now = os.date("*t", sample)
local stock_now = stock_date("*t", sample)
check("date local table", local_now.year == stock_now.year and local_now.month == stock_now.month
    and local_now.day == stock_now.day and local_now.hour == stock_now.hour
    and local_now.min == stock_now.min and local_now.sec == stock_now.sec
    and local_now.wday == stock_now.wday and local_now.yday == stock_now.yday
    and local_now.isdst == stock_now.isdst)
local mismatches = 0
for month = 1, 12 do
    local instant = os.time({ year = 2023, month = month, day = 15, hour = 12 })
    local mine = os.date("*t", instant)
    local theirs = stock_date("*t", instant)
    if mine.year ~= theirs.year or mine.month ~= theirs.month or mine.day ~= theirs.day
        or mine.hour ~= theirs.hour or mine.min ~= theirs.min or mine.sec ~= theirs.sec
        or mine.wday ~= theirs.wday or mine.yday ~= theirs.yday or mine.isdst ~= theirs.isdst then
        mismatches += 1
    end
end
check("date local across the year (dst)", mismatches == 0, mismatches)
local utc_mismatches = {}
for _, instant in ipairs({ 0, -1, 86400, 951782400, 1700000000 }) do
    local mine = os.date("!*t", instant)
    local theirs = stock_date("!*t", instant)
    for _, key in ipairs({ "year", "month", "day", "hour", "min", "sec", "wday", "yday", "isdst" }) do
        -- MSVC's gmtime truncates negative time_t to whole days, so its wday
        -- for pre-epoch instants is off by one; the calendar math is exact.
        if not (key == "wday" and instant < 0) and mine[key] ~= theirs[key] then
            utc_mismatches[#utc_mismatches + 1] = instant .. ":" .. key
                .. "=" .. tostring(mine[key]) .. "/" .. tostring(theirs[key])
        end
    end
end
check("date utc table matches stock", #utc_mismatches == 0, table.concat(utc_mismatches, " "))
check("date table pre-epoch weekday", os.date("!*t", -1).wday == 4 and os.date("!*t", -86400).wday == 4,
    os.date("!*t", -1).wday .. " " .. os.date("!*t", -86400).wday)
local negative_local = os.date("%Y-%m-%d %H:%M:%S", -86400)
check("date negative local", type(negative_local) == "string"
    and string.match(negative_local, "^%-?%d+%-%d%d%-%d%d %d%d:%d%d:%d%d$") ~= nil, negative_local)
local negative_parts = os.date("*t", -86400)
check("date negative local table", type(negative_parts) == "table" and negative_parts.year == 1969
    and type(negative_parts.isdst) == "boolean", negative_parts and negative_parts.year)
check("date invalid specifier errors", not pcall(os.date, "!%Q"))
check("date bad format errors", not pcall(os.date, 5))
check("date bad time errors", not pcall(os.date, "!%Y", "now"))

-- os.clock
local first_clock = os.clock()
check("clock returns seconds", type(first_clock) == "number" and first_clock >= 0)
local spin = 0
for index = 1, 200000 do spin += index end
local second_clock = os.clock()
check("clock is monotonic", second_clock >= first_clock,
    tostring(first_clock) .. " -> " .. tostring(second_clock))

-- os.difftime
check("difftime forward", os.difftime(10, 4) == 6)
check("difftime backward", os.difftime(4, 10) == -6)
check("difftime default start", os.difftime(5) == 5)
check("difftime fractional", os.difftime(-1.5, 2) == -3.5)
check("difftime numeric string", os.difftime("10", "4") == 6)
check("difftime bad argument", not pcall(os.difftime, "ten"))

-- os.getenv, allowlisted and read-only
check("getenv allowed", os.getenv("USERNAME") == "value:USERNAME")
check("getenv case-insensitive", os.getenv("username") == "value:USERNAME")
check("getenv temp", os.getenv("TEMP") == "value:TEMP")
local calls = #getenv_calls
check("getenv denied without reaching native",
    os.getenv("SYNAPSE_TOKEN") == nil and #getenv_calls == calls)
check("getenv secret denied", os.getenv("OPENAI_API_KEY") == nil and #getenv_calls == calls)
local saved_provider = __synx_os_getenv_raw
__synx_os_getenv_raw = nil
check("getenv without provider", os.getenv("USERNAME") == nil)
__synx_os_getenv_raw = saved_provider
check("getenv bad argument", not pcall(os.getenv, nil))

print(string.format("RESULT passed=%d failed=%d", passed, failed))
if failed > 0 then error("os tests failed") end
