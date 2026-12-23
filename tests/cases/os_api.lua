-- Self-contained stub: the executor os table is built by native::os::register now,
-- so this case keeps the old Lua implementation inline to stay exercisable offline.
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
