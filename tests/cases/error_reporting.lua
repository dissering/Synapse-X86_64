-- Self-contained stub: report_script_error lives in native::console now, so this
-- case keeps the old Lua helper inline to stay exercisable offline.
local passed, failed = 0, 0
local function check(name, condition, detail)
    if condition then passed += 1 else failed += 1; print("FAIL " .. name .. " " .. tostring(detail or "")) end
end

local env = {}
function getgenv() return env end

local ring = {}
function env.__synx_report_script_error_raw(kind, source, message, trace)
    ring[#ring + 1] = { kind = kind, source = source, message = message, trace = trace }
    return true
end
local output = {}
function env.__synx_console_output_raw(level, text)
    output[#output + 1] = { level = level, text = text }
end
local forwarded = {}
env.__synx_console_originals = { warn = function(text) forwarded[#forwarded + 1] = text end }
local console_on = true
function env.__synx_console_enabled_raw() return console_on end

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

check("ring only while console is on",
    report_script_error("runtime", "src", "boom", "trace\nline") == true)
check("ring record", #ring == 1 and ring[1].kind == "runtime" and
    ring[1].source == "src" and ring[1].message == "boom" and ring[1].trace == "trace\nline")
check("no forward while console is on", #forwarded == 0)
check("no output fallback while the ring works", #output == 0)

console_on = false
report_script_error("runtime", "src", "off boom", "off trace")
check("ring records with console off", #ring == 2 and ring[2].message == "off boom")
check("exactly one forward with console off", #forwarded == 1 and
    string.find(forwarded[1], "off trace", 1, true) ~= nil)

console_on = true
local saved = env.__synx_report_script_error_raw
env.__synx_report_script_error_raw = function() return false end
report_script_error("internal", "src", "lost", "lost trace")
check("output fallback on ring failure", #output == 1 and
    string.find(output[1].text, "lost trace", 1, true) ~= nil)
check("no forward when the fallback succeeded", #forwarded == 1)

console_on = false
report_script_error("internal", "src", "lost off", "lost off trace")
check("ring failure with console off still forwards once", #forwarded == 2)
env.__synx_report_script_error_raw = saved

print(string.format("RESULT passed=%d failed=%d", passed, failed))
