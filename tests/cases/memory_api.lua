-- Offline stub of the executor memory namespace contract. The native
-- implementation lives in rust/crates/synapse-x-executor/src/native/memory.rs;
-- this keeps the documented shapes, validation rules and failure returns
-- exercised by the harness without a Roblox client.
local passed, failed = 0, 0
local function check(name, condition, detail)
    if condition then
        passed += 1
    else
        failed += 1
        print("FAIL " .. name .. " " .. tostring(detail or ""))
    end
end

local REGION_BASE, REGION_SIZE = 0x10000000, 0x10000
local MAX_SCAN_RANGE = 256 * 1024 * 1024
local MAX_SCAN_HITS = 4096
local MAX_PATTERN_BYTES = 256
local MAX_PATCH_BYTES = 4096
local MAX_HEX_BYTES = 4096

local bytes = {}
for index = 0, REGION_SIZE - 1 do bytes[index] = 0 end
local flushed, cfg_marked = {}, {}

local function in_region(address, size)
    if type(address) ~= "number" or address ~= math.floor(address) or address < 0 then
        return false
    end
    if type(size) ~= "number" or size < 1 or size > MAX_SCAN_RANGE then return false end
    return address >= REGION_BASE and address + size <= REGION_BASE + REGION_SIZE
end

local function read_bytes(address, length)
    if not in_region(address, length) then return nil end
    local out = {}
    for index = 0, length - 1 do out[index + 1] = bytes[address - REGION_BASE + index] end
    return string.char(table.unpack(out))
end

local function write_bytes(address, data)
    if type(data) ~= "string" or #data == 0 then return false end
    if not in_region(address, #data) then return false end
    for index = 1, #data do
        bytes[address - REGION_BASE + index - 1] = string.byte(data, index)
    end
    return true
end

local function read_u8(address)
    local text = read_bytes(address, 1)
    return text and string.byte(text, 1) or nil
end

local function read_u32(address)
    local text = read_bytes(address, 4)
    if not text then return nil end
    local a, b, c, d = string.byte(text, 1, 4)
    return a + b * 256 + c * 65536 + d * 16777216
end

local function write_u32(address, value)
    value = value % 4294967296
    local data = string.char(value % 256, math.floor(value / 256) % 256,
        math.floor(value / 65536) % 256, math.floor(value / 16777216) % 256)
    return write_bytes(address, data)
end

-- IEEE-754 binary32 decoded without string.pack, which the harness does not
-- guarantee.
local function f32(b1, b2, b3, b4)
    local sign = b4 >= 128 and -1 or 1
    local exponent = (b4 % 128) * 2 + math.floor(b3 / 128)
    local mantissa = (b3 % 128) * 65536 + b2 * 256 + b1
    if exponent == 0 then return sign * mantissa * 2 ^ -149 end
    if exponent == 255 then
        if mantissa == 0 then return sign * math.huge end
        return 0 / 0
    end
    return sign * (1 + mantissa / 8388608) * 2 ^ (exponent - 127)
end

local function read_float(address)
    local text = read_bytes(address, 4)
    if not text then return nil end
    local a, b, c, d = string.byte(text, 1, 4)
    return f32(a, b, c, d)
end

local function read_bool(address)
    local value = read_u8(address)
    if value == nil then return nil end
    return value ~= 0
end

local function read_vector2(address)
    local x, y = read_float(address), read_float(address + 4)
    if x == nil or y == nil then return nil end
    return { X = x, Y = y }
end

local function read_vector3(address)
    local x, y, z = read_float(address), read_float(address + 4), read_float(address + 8)
    if x == nil or y == nil or z == nil then return nil end
    return { X = x, Y = y, Z = z }
end

local function parse_pattern(text)
    if type(text) ~= "string" then return nil end
    local pattern = {}
    for token in string.gmatch(text, "%S+") do
        if #pattern >= MAX_PATTERN_BYTES then return nil end
        if token == "?" or token == "??" then
            pattern[#pattern + 1] = false
        elseif #token == 2 and string.match(token, "^%x%x$") then
            pattern[#pattern + 1] = tonumber(token, 16)
        else
            return nil
        end
    end
    if #pattern == 0 then return nil end
    return pattern
end

local function scan(pattern, start, size, range_end)
    local parsed = parse_pattern(pattern)
    if not parsed then return nil end
    if range_end ~= nil then
        if not start or range_end <= start then return nil end
        size = range_end - start
    end
    start, size = start or REGION_BASE, size or REGION_SIZE
    if not in_region(start, size) then return nil end
    local hits = {}
    for address = start, start + size - #parsed do
        local matched = true
        for index, expected in ipairs(parsed) do
            if expected and bytes[address - REGION_BASE + index - 1] ~= expected then
                matched = false
                break
            end
        end
        if matched then
            hits[#hits + 1] = address
            if #hits >= MAX_SCAN_HITS then break end
        end
    end
    return hits
end

local function scan_one(pattern, start, size, range_end)
    local hits = scan(pattern, start, size, range_end)
    return hits and hits[1] or nil
end

local function patch_bytes(address, values)
    if type(values) ~= "table" then return false end
    local count = #values
    if count == 0 or count > MAX_PATCH_BYTES then return false end
    for index = 1, count do
        local value = values[index]
        if type(value) ~= "number" or value % 1 ~= 0 or value < 0 or value > 255 then
            return false
        end
    end
    return write_bytes(address, string.char(table.unpack(values)))
end

local function nop(address, count)
    if type(count) ~= "number" or count % 1 ~= 0 or count < 1 or count > 1024 * 1024 then
        return false
    end
    local fill = {}
    for index = 1, count do fill[index] = 0x90 end
    return write_bytes(address, string.char(table.unpack(fill)))
end

local function align(address, alignment)
    if type(address) ~= "number" or type(alignment) ~= "number" then return nil end
    if address % 1 ~= 0 or address < 0 or alignment < 1 or alignment % 1 ~= 0 then return nil end
    if alignment > 2 ^ 32 or bit32.band(alignment, alignment - 1) ~= 0 then return nil end
    return address - address % alignment
end

local function tohex(values)
    if type(values) ~= "table" or #values == 0 or #values > MAX_HEX_BYTES then return nil end
    local out = {}
    for index = 1, #values do
        local value = values[index]
        if type(value) ~= "number" or value % 1 ~= 0 or value < 0 or value > 255 then
            return nil
        end
        out[index] = string.format("%02x", value)
    end
    return table.concat(out)
end

local function fromhex(text)
    if type(text) ~= "string" then return nil end
    local digits = string.gsub(text, "%s", "")
    if #digits % 2 ~= 0 or #digits / 2 > MAX_HEX_BYTES then return nil end
    if #digits > 0 and not string.match(digits, "^%x+$") then return nil end
    local out = {}
    for index = 1, #digits, 2 do
        out[#out + 1] = tonumber(string.sub(digits, index, index + 1), 16)
    end
    return out
end

local function hexdump(address, length)
    if type(length) ~= "number" or length < 1 or length > 4096 then return nil end
    local data = read_bytes(address, length)
    if not data then return nil end
    local lines = {}
    for line = 0, math.ceil(#data / 16) - 1 do
        local parts = {}
        for column = 0, 15 do
            local value = string.byte(data, line * 16 + column + 1)
            parts[#parts + 1] = value and string.format("%02x ", value) or "   "
            if column == 7 then parts[#parts + 1] = " " end
        end
        local ascii = {}
        for column = 1, 16 do
            local value = string.byte(data, line * 16 + column)
            if value then ascii[#ascii + 1] = value >= 32 and value <= 126
                and string.char(value) or "." end
        end
        lines[#lines + 1] = string.format("%08x  %s |%s|", address + line * 16,
            table.concat(parts), table.concat(ascii))
    end
    return table.concat(lines, "\n")
end

local function flush(address, size)
    if not in_region(address, size) then return false end
    flushed[#flushed + 1] = { address, size }
    return true
end

local function mark_cfg(address)
    if not in_region(address, 1) then return false end
    cfg_marked[#cfg_marked + 1] = address
    return true
end

local INSTANCES = {
    [0x30000000] = {
        class = "Part",
        parent = 0x30000100,
        properties = {
            Name = { offset = 0x68, size = 24, type = "string", writable = true },
            Transparency = { offset = 0x110, size = 4, type = "float", writable = true },
            Parent = { offset = 0x60, size = 8, type = "Instance", writable = true },
        },
    },
    [0x30000100] = { class = "Model", parent = 0, properties = {} },
}

local function make_instance(address)
    return setmetatable({ __address = address }, { __tostring = function()
        return "Instance(" .. INSTANCES[address].class .. ")"
    end })
end

local function instance_address(value)
    if type(value) ~= "table" or not value.__address then return nil end
    if not INSTANCES[value.__address] then return nil end
    return value.__address
end

local function getaddress(instance)
    return instance_address(instance)
end

local function classof(address)
    if type(address) ~= "number" then return nil end
    local instance = INSTANCES[address]
    return instance and instance.class or nil
end

local function parent(address)
    if type(address) ~= "number" then return nil end
    local instance = INSTANCES[address]
    if not instance or instance.parent == 0 then return nil end
    return instance.parent
end

local function getproperty(instance, name)
    local address = instance_address(instance)
    if not address or type(name) ~= "string" then return nil end
    local info = INSTANCES[address].properties[name]
    if not info then return nil end
    return {
        address = address + info.offset,
        offset = info.offset,
        size = info.size,
        type = info.type,
        writable = info.writable,
    }
end

local memory = {
    read = function(address, kind)
        if kind == "u8" then return read_u8(address) end
        if kind == "u32" then return read_u32(address) end
        if kind == "f32" then return read_float(address) end
        return nil
    end,
    write = function(address, value, kind)
        if kind == "u8" then return write_bytes(address, string.char(value % 256)) end
        if kind == "u32" then return write_u32(address, value) end
        return false
    end,
    readbytes = read_bytes,
    writebytes = write_bytes,
    readbool = read_bool,
    readfloat = read_float,
    readvector2 = read_vector2,
    readvector3 = read_vector3,
    parse_pattern = function(text)
        local pattern = parse_pattern(text)
        return pattern and #pattern or nil
    end,
    scan = scan,
    scan_one = scan_one,
    patch_bytes = patch_bytes,
    nop = nop,
    flush = flush,
    mark_cfg = mark_cfg,
    align = align,
    hexdump = hexdump,
    tohex = tohex,
    fromhex = fromhex,
    getaddress = getaddress,
    getproperty = getproperty,
    classof = classof,
    parent = parent,
}
local mem = memory

-- mem is the same table, not a copy.
check("mem alias", mem == memory)

-- Typed reads and writes.
local address = REGION_BASE + 0x100
check("write u32", memory.write(address, 0x12345678, "u32"))
check("read u32", memory.read(address, "u32") == 0x12345678)
check("write u8", memory.write(address + 4, 0xAB, "u8"))
check("read u8", mem.read(address + 4, "u8") == 0xAB)
check("read u32 rejects short tail", memory.read(REGION_BASE + REGION_SIZE - 2, "u32") == nil)
check("read u8 rejects outside", memory.read(REGION_BASE - 1, "u8") == nil)

-- Bool, float and vector reads.
write_bytes(address + 0x20, string.char(1, 0, 0, 0, 0, 0, 0xC0, 0x3F, 0, 0, 0x20, 0x40, 0, 0, 0x60, 0x40))
check("read bool true", memory.readbool(address + 0x20) == true)
check("read bool false", memory.readbool(address + 0x21) == false)
check("read float", memory.readfloat(address + 0x24) == 1.5)
local v2 = memory.readvector2(address + 0x24)
check("read vector2", v2 and v2.X == 1.5 and v2.Y == 2.5)
local v3 = memory.readvector3(address + 0x24)
check("read vector3", v3 and v3.X == 1.5 and v3.Y == 2.5 and v3.Z == 3.5)
check("read vector3 rejects partial", memory.readvector3(REGION_BASE + REGION_SIZE - 4) == nil)

-- Patterns and scans.
check("parse pattern count", memory.parse_pattern("48 8B ?? E8") == 4)
check("parse pattern single wildcard", memory.parse_pattern("?") == 1)
check("parse pattern rejects empty", memory.parse_pattern("") == nil)
check("parse pattern rejects short token", memory.parse_pattern("4") == nil)
check("parse pattern rejects junk", memory.parse_pattern("zz") == nil)
check("parse pattern rejects non-string", memory.parse_pattern(5) == nil)
write_bytes(address + 0x40, string.char(0x48, 0x8B, 0x00, 0xE8, 0x48, 0x8B, 0x11, 0xE8))
local hits = memory.scan("48 8B ?? E8", address + 0x40, 8)
check("scan wildcard hits", hits and #hits == 2 and hits[1] == address + 0x40
    and hits[2] == address + 0x44)
check("scan explicit range", memory.scan_one("48 8B ?? E8", address + 0x40, 8) == address + 0x40)
check("scan explicit end", memory.scan_one("48 8B ?? E8", address + 0x40, nil, address + 0x48) == address + 0x40)
check("scan rejects unmanaged range", memory.scan("48", REGION_BASE - 1, 8) == nil)
check("scan rejects zero range", memory.scan("48", REGION_BASE, 0) == nil)

-- Patching is validated and bounded.
check("patch bytes", memory.patch_bytes(address + 0x80, { 0xAA, 0xBB }))
check("patched bytes read back", read_bytes(address + 0x80, 2) == string.char(0xAA, 0xBB))
check("patch rejects empty", memory.patch_bytes(address + 0x80, {}) == false)
check("patch rejects out of range value", memory.patch_bytes(address + 0x80, { 256 }) == false)
check("patch rejects fractional value", memory.patch_bytes(address + 0x80, { 1.5 }) == false)
check("patch rejects non-table", memory.patch_bytes(address + 0x80, "AA") == false)
check("patch rejects unmanaged address", memory.patch_bytes(REGION_BASE - 1, { 1 }) == false)
check("nop", memory.nop(address + 0x90, 4))
check("nop bytes read back", read_bytes(address + 0x90, 4) == string.char(0x90, 0x90, 0x90, 0x90))
check("nop rejects zero", memory.nop(address + 0x90, 0) == false)
check("nop rejects unmanaged", memory.nop(REGION_BASE - 1, 1) == false)

-- Flush and CFG marking stay on managed pages.
check("flush", memory.flush(address, 16) and #flushed == 1)
check("flush rejects guard-free outside", memory.flush(REGION_BASE - 1, 1) == false)
check("flush rejects zero", memory.flush(address, 0) == false)
check("flush rejects oversize", memory.flush(address, MAX_SCAN_RANGE + 1) == false)
check("flush did not call on failure", #flushed == 1)
check("mark cfg", memory.mark_cfg(address) and #cfg_marked == 1)
check("mark cfg rejects outside", memory.mark_cfg(REGION_BASE - 1) == false)
check("mark cfg did not call on failure", #cfg_marked == 1)

-- Alignment, hexdump and hex conversions.
check("align down", memory.align(0x1234, 0x1000) == 0x1000)
check("align exact", memory.align(0x1000, 0x1000) == 0x1000)
check("align rejects zero", memory.align(0x1234, 0) == nil)
check("align rejects non-power-of-two", memory.align(0x1234, 3) == nil)
check("tohex", memory.tohex({ 0xDE, 0xAD, 0xBE, 0xEF }) == "deadbeef")
check("fromhex", table.concat(memory.fromhex("de ad BE ef"), ",") == "222,173,190,239")
check("fromhex rejects odd digits", memory.fromhex("abc") == nil)
check("fromhex rejects junk", memory.fromhex("zz") == nil)
check("fromhex rejects non-string", memory.fromhex(5) == nil)
local dump = memory.hexdump(address + 0x80, 4)
check("hexdump", dump == "10000180  aa bb 00 00                                       |....|")
check("hexdump rejects unmanaged", memory.hexdump(REGION_BASE - 1, 1) == nil)
check("hexdump rejects zero", memory.hexdump(address, 0) == nil)

-- Instance helpers.
local part = make_instance(0x30000000)
local model = make_instance(0x30000100)
check("getaddress", memory.getaddress(part) == 0x30000000)
check("getaddress rejects table", memory.getaddress({}) == nil)
check("classof", memory.classof(0x30000000) == "Part")
check("classof rejects unknown", memory.classof(0) == nil)
check("parent", memory.parent(0x30000000) == 0x30000100)
check("parent of root", memory.parent(0x30000100) == nil)
local info = memory.getproperty(part, "Transparency")
check("getproperty", info and info.offset == 0x110 and info.size == 4
    and info.type == "float" and info.writable == true
    and info.address == 0x30000000 + 0x110)
check("getproperty parent", memory.getproperty(part, "Parent").type == "Instance")
check("getproperty rejects missing", memory.getproperty(part, "Nope") == nil)
check("getproperty rejects non-instance", memory.getproperty({}, "Name") == nil)
check("getproperty rejects non-string name", memory.getproperty(part, 5) == nil)
check("instance relationship", memory.parent(memory.getaddress(part)) == memory.getaddress(model))

print(string.format("RESULT passed=%d failed=%d", passed, failed))
