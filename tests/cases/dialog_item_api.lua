-- Offline contract stubs for the file-dialog item family. The runtime
-- implementation is native now; this mirrors the old Lua logic so the weak
-- store, option parsing and item naming stay exercised.
local passed, failed = 0, 0
local function check(name, condition, detail)
    if condition then passed += 1 else failed += 1; print("FAIL " .. name .. " " .. tostring(detail or "")) end
end

local item_paths = setmetatable({}, { __mode = "k" })
local item_methods = {}
local item_metatable = {
    __index = function(_, key) return item_methods[key] end,
    __tostring = function(self) return item_paths[self] or "" end,
    __type = "MadiumFileDialogItem",
}
local function wrap_item(path)
    local item = setmetatable({}, item_metatable)
    item_paths[item] = path
    return item
end

local item = wrap_item("C:\\work\\file.lua")
check("path stored", item_paths[item] == "C:\\work\\file.lua")
check("tostring uses the path", tostring(item) == "C:\\work\\file.lua")
check("store is weak-keyed", getmetatable(item_paths).__mode == "k")
if type(collectgarbage) == "function" then
    item = nil
    collectgarbage()
    collectgarbage()
    local live = 0
    for _ in pairs(item_paths) do live += 1 end
    check("weak store drops dead items", live == 0, live)
end

local NUL = string.char(0)
local function build_extension_filter(entries)
    assert(type(entries) == "table", "extensionFilter must be a table")
    local patterns = {}
    for index = 1, #entries do
        local entry = entries[index]
        assert(type(entry) == "string", "extensionFilter entries must be strings")
        if string.find(entry, "*", 1, true) then patterns[#patterns + 1] = entry
        else patterns[#patterns + 1] = "*." .. entry end
    end
    local joined = table.concat(patterns, ";")
    local label = joined == "*.*" and "All Files" or "Custom Files"
    return label .. NUL .. joined .. NUL .. "All Files" .. NUL .. "*.*" .. NUL
end
local function parse_dialog_options(options)
    assert(type(options) == "table", "dialog options must be a table")
    local function option_string(name)
        local value = options[name]
        if value == nil then return "" end
        assert(type(value) == "string", name .. " must be a string")
        return value
    end
    local parsed = {
        title = option_string("title"),
        initialDir = option_string("defaultPath"),
        suggestedName = option_string("suggestedName"),
        defExt = option_string("defaultExtension"),
        filter = "",
    }
    if options.extensionFilter ~= nil then
        parsed.filter = build_extension_filter(options.extensionFilter)
    end
    return parsed
end

local reads = {}
local backing = { title = "T", defaultPath = "D", suggestedName = "S",
    defaultExtension = "E", extensionFilter = { "lua" } }
local options = setmetatable({}, { __index = function(_, key)
    reads[#reads + 1] = key
    return backing[key]
end })
local parsed = parse_dialog_options(options)
check("option read order", reads[1] == "title" and reads[2] == "defaultPath"
    and reads[3] == "suggestedName" and reads[4] == "defaultExtension"
    and reads[5] == "extensionFilter", table.concat(reads, ","))
check("option values", parsed.title == "T" and parsed.initialDir == "D"
    and parsed.suggestedName == "S" and parsed.defExt == "E")
check("filter built", parsed.filter == "Custom Files" .. NUL .. "*.lua" .. NUL
    .. "All Files" .. NUL .. "*.*" .. NUL)
local invalid = setmetatable({}, { __index = function(_, key)
    if key == "title" then return 5 end
end })
check("option type validated", not pcall(parse_dialog_options, invalid))

item_methods.GetName = function(self)
    local path = item_paths[self]
    if path == nil then return nil end
    local name = string.match(path, "([^\\/]+)[\\/]*$")
    return name or path
end
check("item name", wrap_item("C:\\work\\folder\\").GetName(wrap_item("C:\\work\\folder\\")) == "folder")
check("missing path returns nil", item_methods.GetName({}) == nil)

print(string.format("RESULT passed=%d failed=%d", passed, failed))
if failed > 0 then error("dialog item tests failed") end
