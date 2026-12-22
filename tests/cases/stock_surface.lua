local passed, failed = 0, 0
local function check(name, condition, detail)
    if condition then passed += 1 else failed += 1; print("FAIL " .. name .. " " .. tostring(detail or "")) end
end

-- The byteswap shim may build a private bit32, but it must never replace the
-- stock table that protected loaders fingerprint against getrenv().
local GLOBAL_ENV = {}
local function run_bit32_shim(bit32)
-- @@INSERT_BIT32_SHIM@@
end

local modern = {
    band = function(a, b) return a end,
    bor = function(a, b) return a end,
    bxor = function(a, b) return a end,
    lshift = function(a, b) return a end,
    rshift = function(a, b) return a end,
    byteswap = function() return 3569595041 end,
}
local modern_identity = modern
run_bit32_shim(modern)
check("bit32 modern table identity", modern == modern_identity)
check("bit32 modern not republished", GLOBAL_ENV.bit32 == nil)

local legacy = {
    band = function(a, b) return a end,
    bor = function(a, b) return a end,
    bxor = function(a, b) return a end,
    lshift = function(a, b) return a end,
    rshift = function(a, b) return a end,
}
local legacy_identity = legacy
run_bit32_shim(legacy)
check("bit32 legacy table identity", legacy == legacy_identity)
check("bit32 legacy not patched", rawget(legacy, "byteswap") == nil)
check("bit32 legacy not republished", GLOBAL_ENV.bit32 == nil)

-- The environment keeps these names as C closures, the way stock Roblox exposes
-- them; Luraph fingerprints C-ness before it trusts a runtime.
for _, name in ipairs({
    "type", "typeof", "tostring", "tonumber", "rawget", "select",
    "pcall", "error", "getfenv", "setfenv",
}) do
    local fn = _G[name]
    check("cclosure " .. name, type(fn) == "function" and iscclosure(fn),
        type(fn) == "function" and debug.info(fn, "s") or type(fn))
end
check("bit32 C closure", iscclosure(bit32.band))

-- Stock loadstring names the chunk after the source when no name is given, and
-- stores an explicit name verbatim (only '=' and '@' are special to the VM).
-- debug.info reports the VM's rendered short source.
local function source_of(fn)
    return debug.info(fn, "s")
end
check("loadstring default source", source_of(loadstring("return 1")) == "[string \"return 1\"]",
    source_of(loadstring("return 1")))
check("loadstring named source", source_of(loadstring("return 1", "CustomChunk")) == "[string \"CustomChunk\"]",
    source_of(loadstring("return 1", "CustomChunk")))
check("loadstring literal source", source_of(loadstring("return 1", "=CustomChunk")) == "CustomChunk",
    source_of(loadstring("return 1", "=CustomChunk")))
check("loadstring path source", source_of(loadstring("return 1", "@file.lua")) == "file.lua",
    source_of(loadstring("return 1", "@file.lua")))

print(("RESULT passed=%d failed=%d"):format(passed, failed))
if failed ~= 0 then error("stock surface checks failed") end
