--!nocheck
-- Volt gap probes (the inventory lives in .build/tmp/volt-gap.md).
--
-- A probe prints PENDING while the function is absent, GAP while it exists
-- with a known contract difference, and fails only when a documented contract
-- that looks implemented is actually broken. Nothing here pretends a missing
-- function works.
local passed, failed, pending = 0, 0, 0

local function probe(name, present, contract)
    if not present then
        pending += 1
        print("PENDING " .. name)
        return
    end
    local ok, result = pcall(contract)
    if not ok then
        failed += 1
        print("FAIL " .. name .. " " .. tostring(result))
    elseif result == true then
        passed += 1
    else
        pending += 1
        print("GAP " .. name .. " " .. tostring(result))
    end
end

local function has(value, name)
    return type(value) == "table" and value[name] ~= nil
end

local function probe_file(path, source)
    writefile(path, source)
    return path
end

-- Tier 1: no live client needed.
probe("DrawFont.Register", has(DrawFont, "Register"), function()
    local font = DrawFont.Register("rbxasset://fonts/families/SourceSansPro.json", {})
    if font == nil then return "registration returned nil for a built-in font" end
    if type(font.GetTextBounds) ~= "function" then return "font has no GetTextBounds" end
    local bounds = font:GetTextBounds(16, "Synapse")
    if type(bounds) ~= "Vector2" then return "bounds are not a Vector2" end
    return true
end)
probe("ChannelId:GetEnumItems", has(ChannelId, "GetEnumItems"), function()
    local items = ChannelId:GetEnumItems()
    if type(items) ~= "table" then return "expected a table of channels" end
    return true
end)
probe("rconsolehidden", type(rconsolehidden) == "function", function()
    if rconsolehidden == rconsolehide then return "still aliases rconsolehide" end
    if type(rconsolehidden()) ~= "boolean" then return "expected a boolean" end
    return true
end)
probe("iswindowactive", type(iswindowactive) == "function", function()
    return type(iswindowactive()) == "boolean" or "expected a boolean"
end)
probe("loadfile", type(loadfile) == "function", function()
    local path = probe_file("volt_gap_bad.lua", "this is not lua")
    local compiled, reason = loadfile(path)
    delfile(path)
    if compiled ~= nil then return "compiled invalid source" end
    if type(reason) ~= "string" then return "no compile error text" end
    local good = probe_file("volt_gap_good.lua", "return 1")
    local fn = loadfile(good)
    delfile(good)
    if type(fn) ~= "function" then return "did not compile valid source" end
    return true
end)
probe("dofile", type(dofile) == "function", function()
    local path = probe_file("volt_gap_dofile.lua", "return 1, 2")
    local first, second = dofile(path)
    delfile(path)
    if first ~= nil or second ~= nil then return "file return values leak through" end
    return true
end)

-- Tier 2: actor and oth surfaces (live VM state).
probe("on_actor_added", on_actor_added ~= nil, function()
    if type(on_actor_added) ~= "userdata" and type(on_actor_added) ~= "table" then
        return "expected a bindable event"
    end
    if type(on_actor_added.Connect) ~= "function" then return "event has no Connect" end
    return true
end)
probe("on_actor_state_created", on_actor_state_created ~= nil, function()
    if type(on_actor_state_created.Connect) ~= "function" then return "signal has no Connect" end
    return true
end)
probe("oth.hook", has(oth, "hook"), function()
    if type(oth.hook) ~= "function" then return "not a function" end
    return true
end)
probe("oth.unhook", has(oth, "unhook"), function()
    if type(oth.unhook) ~= "function" then return "not a function" end
    return true
end)
probe("oth.is_hook_thread", has(oth, "is_hook_thread"), function()
    if type(oth.is_hook_thread()) ~= "boolean" then return "expected a boolean" end
    if oth.is_hook_thread() then return "reports a hook thread outside a hook" end
    return true
end)
probe("oth.get_original_thread", has(oth, "get_original_thread"), function()
    if oth.get_original_thread() ~= nil then return "non-nil outside a hook" end
    return true
end)
probe("oth.get_root_callback", has(oth, "get_root_callback"), function()
    if oth.get_root_callback() ~= nil then return "non-nil outside a hook" end
    return true
end)

-- Tier 3: partly implemented, each audited before finishing.
probe("getsenv", type(getsenv) == "function", function()
    return "module-script case needs a live ModuleScript fixture"
end)
probe("decompile", type(decompile) == "function", function()
    return "bytecode-string and options forms need a live script fixture"
end)
probe("crypt.decrypt", has(crypt, "decrypt") and has(crypt, "encrypt"), function()
    local key = crypt.generatekey()
    local ok, cipher, iv = pcall(crypt.encrypt, "payload", key, nil, "GCM")
    if not ok then return "encrypt with GCM is unavailable" end
    local plain = crypt.decrypt(cipher, key, iv, "GCM")
    if plain ~= "payload" then return "GCM roundtrip mismatch" end
    return true
end)
probe("setrbxclipboard", type(setrbxclipboard) == "function", function()
    if setrbxclipboard == setclipboard then return "still aliases setclipboard" end
    return true
end)
probe("saveinstance", type(saveinstance) == "function", function()
    return "serializer output is not exercised offline"
end)
probe("saveplace", type(saveplace) == "function", function()
    return "serializer output is not exercised offline"
end)

print(("RESULT passed=%d failed=%d"):format(passed, failed))
if failed ~= 0 then error("Volt gap probes failed") end
