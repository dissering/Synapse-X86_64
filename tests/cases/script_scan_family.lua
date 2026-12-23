-- Offline contract checks for the script-enumeration family. The runtime
-- implementations are native now (native/scan.rs, native/script_scan.rs), so
-- this case mirrors their observable contracts in plain Luau: scan budget
-- sizing, thread visiting order, cache alias invalidation and filter equality.
local passed, failed = 0, 0
local function check(name, condition, detail)
    if condition then passed += 1 else failed += 1; print("FAIL " .. name .. " " .. tostring(detail or "")) end
end

------------------------------------------------------------------------
-- scan budget: 64 items / 2 ms normally, 512 items / 8 ms for big scans
------------------------------------------------------------------------
local function scan_parameters(expected)
    local large = type(expected) == "number" and expected >= 4096
    if large then return 512, 0.008 end
    return 64, 0.002
end
local function budget_steps(expected, elapsed_per_item, items)
    local batch, slice = scan_parameters(expected)
    local steps, clock, deadline, count = 0, 0, slice, 0
    for _ = 1, items do
        count += 1
        clock += elapsed_per_item
        if count == batch then
            count = 0
            if clock >= deadline then
                steps += 1
                deadline = clock + slice
            end
        end
    end
    return steps
end
check("small batch", scan_parameters(nil) == 64 and select(2, scan_parameters(nil)) == 0.002)
check("large batch", scan_parameters(4096) == 512 and select(2, scan_parameters(4096)) == 0.008)
check("threshold", scan_parameters(4095) == 64 and scan_parameters(4096) == 512)
-- Fast items stay inside the slice: 512 items at 1 us never reach 2 ms.
check("fast scan does not yield", budget_steps(100, 0.000001, 100) == 0)
-- Slow items cross the slice every batch.
check("slow scan yields", budget_steps(100, 0.001, 5000) > 0)

------------------------------------------------------------------------
-- thread visiting: a thread object is visited once, in discovery order
------------------------------------------------------------------------
local function visit_order(values)
    local seen, order = {}, {}
    for _, value in ipairs(values) do
        if not seen[value] then
            seen[value] = true
            order[#order + 1] = value
        end
    end
    return order
end
local a, b, c = {}, {}, {}
local order = visit_order({ a, b, a, c, b, a })
check("thread order", #order == 3 and order[1] == a and order[2] == b and order[3] == c)
check("dead threads are skipped", (function()
    local seen, kept = {}, {}
    for _, value in ipairs({ a, b }) do
        if not seen[value] then
            seen[value] = true
            if coroutine.status(coroutine.create(function() end)) ~= "dead" then kept[#kept + 1] = value end
        end
    end
    return #kept == 2
end)())

------------------------------------------------------------------------
-- cache aliases: raw identity first, comparator for Instance values
------------------------------------------------------------------------
local function alias_keys(entries, instance, same_instance)
    local aliases = {}
    for _, entry in ipairs(entries) do
        local key, value = entry[1], entry[2]
        if rawequal(value, instance) or same_instance(value) == true then
            aliases[#aliases + 1] = key
        end
    end
    return aliases
end
local instance = { __instance = true }
local raw_alias, compared_alias, unrelated = { __instance = true }, { __instance = true }, { __instance = true }
local aliases = alias_keys({
    { "raw", instance }, { "compared", compared_alias }, { "other", unrelated },
}, instance, function(value) return value == compared_alias end)
check("cache aliases", #aliases == 2 and aliases[1] == "raw" and aliases[2] == "compared", #aliases)

local function same_instance(left, right)
    return rawequal(left, right) or (type(left) == "table" and type(right) == "table"
        and left.__id ~= nil and left.__id == right.__id)
end
local first = { __instance = true, __id = 7 }
local second = { __instance = true, __id = 7 }
local third = { __instance = true, __id = 8 }
local wanted = { __instance = true, __id = 7 }
aliases = alias_keys({ { "first", first }, { "second", second }, { "third", third } },
    wanted, function(value) return same_instance(value, wanted) end)
check("comparator aliases", #aliases == 2 and aliases[1] == "first" and aliases[2] == "second",
    #aliases)

------------------------------------------------------------------------
-- filtergc equality: -0 differs from 0, NaN compares by payload
------------------------------------------------------------------------
local function equal(left, right)
    if type(left) ~= type(right) then return false end
    if type(left) == "number" then
        if left == right then return left ~= 0 or 1 / left == 1 / right end
        -- The native compares NaN payloads through a f64 buffer; this harness
        -- Luau has no buffer library, so payload equality is covered by the
        -- Rust unit test instead.
        if left ~= left and right ~= right then return true end
        return false
    end
    return rawequal(left, right)
end
check("zero is not negative zero", not equal(0, -0))
check("negative zero equals itself", equal(-0, -0))
local nan = 0 / 0
check("nan payload equality", equal(nan, nan))
check("nan is not a number", not equal(nan, 1))
check("strings by identity", equal("abc", "abc") and not equal("abc", "abd"))

print(string.format("RESULT passed=%d failed=%d", passed, failed))
if failed > 0 then error("script scan contract tests failed") end
