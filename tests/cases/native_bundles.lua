-- Offline contract stubs for the extension bundles moved into Rust natives.
-- Like hook_api.lua, this keeps the old Lua behavior exercised by the harness
-- even though the runtime now installs the native implementations.
local passed, failed = 0, 0
local function check(name, condition, detail)
    if condition then passed += 1 else failed += 1; print("FAIL " .. name .. " " .. tostring(detail or "")) end
end
local function pack(...) return table.pack(...) end

local env = {}
function getgenv() return env end

------------------------------------------------------------------------
-- compression / crypt / base64 aliases
------------------------------------------------------------------------
do
    local compressed, decompressed = {}, {}
    function __synx_zstd_compress_raw(data, level)
        compressed[#compressed + 1] = { data = data, level = level }
        return "z" .. data
    end
    function __synx_zstd_decompress_raw(data)
        decompressed[#decompressed + 1] = data
        return data:sub(2)
    end
    local function zstdcompress(data, level)
        assert(type(data) == "string", "zstdcompress expects a string")
        if level ~= nil then assert(type(level) == "number", "zstdcompress level must be a number") end
        local result, reason = __synx_zstd_compress_raw(data, level)
        assert(result ~= nil, reason or "zstdcompress failed")
        return result
    end
    local function zstddecompress(data)
        assert(type(data) == "string", "zstddecompress expects a string")
        local result, reason = __synx_zstd_decompress_raw(data)
        assert(result ~= nil, reason or "zstddecompress failed")
        return result
    end
    local lz4compress, lz4decompress = function() end, function() end
    local base64encode, base64decode = function() end, function() end
    local crypt = {}
    crypt.lz4compress = lz4compress
    crypt.lz4decompress = lz4decompress
    crypt.zstdcompress = zstdcompress
    crypt.zstddecompress = zstddecompress
    crypt.base64 = crypt.base64 or {}
    local crypt_ordered = crypt.base64
    crypt_ordered.encode = base64encode
    crypt_ordered.decode = base64decode
    crypt_ordered.lz4compress = lz4compress
    crypt_ordered.lz4decompress = lz4decompress
    crypt_ordered.zstdcompress = zstdcompress
    crypt_ordered.zstddecompress = zstddecompress
    crypt.base64 = crypt_ordered
    local base64 = {}
    base64.encode = base64encode
    base64.decode = base64decode

    check("zstd compress forwards", zstdcompress("abc", 4) == "zabc"
        and compressed[1].data == "abc" and compressed[1].level == 4)
    check("zstd decompress forwards", zstddecompress("zabc") == "abc" and decompressed[1] == "zabc")
    check("crypt lz4 aliases", crypt.lz4compress == lz4compress and crypt.lz4decompress == lz4decompress)
    check("crypt zstd aliases", crypt.zstdcompress == zstdcompress
        and crypt.zstddecompress == zstddecompress)
    check("crypt base64 ordered", crypt.base64.encode == base64encode
        and crypt.base64.decode == base64decode and crypt.base64.zstdcompress == zstdcompress)
    check("base64 aliases", base64.encode == base64encode and base64.decode == base64decode)
    local ok, reason = pcall(zstdcompress, 5)
    check("zstd validates data", not ok and string.find(reason, "zstdcompress expects a string", 1, true) ~= nil)
    ok, reason = pcall(zstdcompress, "abc", "level")
    check("zstd validates level", not ok
        and string.find(reason, "zstdcompress level must be a number", 1, true) ~= nil)
end

------------------------------------------------------------------------
-- copyfile
------------------------------------------------------------------------
do
    local calls = {}
    function __synx_copyfile_raw(source, destination)
        calls[#calls + 1] = { source = source, destination = destination }
        if destination == "bad" then return nil, "copyfile: blocked" end
        return true
    end
    local copyfile_raw = __synx_copyfile_raw
    local function copyfile(source, destination)
        local ok, reason = copyfile_raw(source, destination)
        if ok ~= true then error(reason or "copyfile failed", 2) end
    end
    copyfile("a", "b")
    check("copyfile forwards", calls[1].source == "a" and calls[1].destination == "b")
    local ok, reason = pcall(copyfile, "a", "bad")
    check("copyfile raises the native reason", not ok
        and string.find(reason, "copyfile: blocked", 1, true) ~= nil)
end

------------------------------------------------------------------------
-- console show / hide / toggle / top
------------------------------------------------------------------------
do
    local calls = {}
    function __synx_console_show(...) calls[#calls + 1] = { "show", pack(...) }; return true end
    function __synx_console_hide(...) calls[#calls + 1] = { "hide", pack(...) }; return true end
    function __synx_console_toggle(...) calls[#calls + 1] = { "toggle", pack(...) }; return true end
    function __synx_console_top(...) calls[#calls + 1] = { "top", pack(...) }; return true end
    local function console_operation(name, ...)
        local callback = assert(rawget(getgenv(), name))
        local ok, reason = callback(...)
        assert(ok == true, reason or "console operation failed")
    end
    for _, name in ipairs({ "__synx_console_show", "__synx_console_hide",
        "__synx_console_toggle", "__synx_console_top" }) do
        rawset(env, name, _G[name])
    end
    local rconsolehidden
    local function rconsoleshow() console_operation("__synx_console_show") end
    local function rconsolehide() console_operation("__synx_console_hide") end
    local function rconsoletoggle() console_operation("__synx_console_toggle") end
    local function rconsoletop(...)
        local topmost = true
        if select("#", ...) > 0 then topmost = not not (select(1, ...)) end
        console_operation("__synx_console_top", topmost)
    end
    rconsolehidden = rconsolehide
    rconsoleshow(); rconsolehide(); rconsoletoggle(); rconsoletop(); rconsoletop(false)
    check("console control routes", #calls == 5 and calls[1][1] == "show" and calls[2][1] == "hide"
        and calls[3][1] == "toggle" and calls[4][2][1] == true and calls[5][2][1] == false)
    check("rconsolehidden alias", rconsolehidden == rconsolehide)
end

------------------------------------------------------------------------
-- HttpGet / HttpPost
------------------------------------------------------------------------
do
    local game = {
        HttpGet = function(_, url, no_cache) return "engine:" .. url .. ":" .. tostring(no_cache) end,
    }
    local requests = {}
    local function request(options)
        requests[#requests + 1] = options
        return { Success = true, StatusCode = 200, Body = "body:" .. tostring(options.Url) }
    end
    local content_types = {
        [0] = "application/json", [1] = "application/xml",
        [2] = "application/x-www-form-urlencoded", [3] = "text/plain", [4] = "text/xml",
    }
    local function HttpGet(first, second, third)
        local url, no_cache = first, second
        if type(first) ~= "string" then url, no_cache = second, third end
        assert(type(url) == "string", "HttpGet expects a URL string")
        assert(no_cache == nil or type(no_cache) == "boolean", "HttpGet NoCache flag must be a boolean")
        local ok, result = pcall(function() return game:HttpGet(url, no_cache) end)
        if ok then return result end
        local response = request({ Url = url, Method = "GET" })
        assert(response.Success, "HttpGet failed: HTTP " .. tostring(response.StatusCode))
        return response.Body
    end
    local function HttpPost(first, second, third, fourth)
        local url, body, content_type
        if type(first) == "string" then url, body, content_type = first, second, third
        else url, body, content_type = second, third, fourth end
        assert(type(url) == "string", "HttpPost expects a URL string")
        assert(string.sub(url, 1, 7) == "http://" or string.sub(url, 1, 8) == "https://",
            "invalid protocol (expected 'http' or 'https')")
        if type(content_type) == "number" then
            content_type = content_types[math.floor(content_type)] or "application/json"
        end
        if type(content_type) ~= "string" then content_type = "application/json" end
        local payload = type(body) == "string" and body or ""
        local response = request({ Url = url, Method = "POST", Body = payload,
            Headers = { ["Content-Type"] = content_type } })
        assert(response.Success, "HttpPost failed: HTTP " .. tostring(response.StatusCode))
        return response.Body
    end
    check("http get engine path", HttpGet("https://a", true) == "engine:https://a:true")
    game.HttpGet = function() error("engine refused") end
    check("http get fallback", HttpGet("https://b") == "body:https://b"
        and requests[1].Method == "GET")
    check("http post", HttpPost("https://c", "payload", 3) == "body:https://c"
        and requests[2].Body == "payload" and requests[2].Headers["Content-Type"] == "text/plain")
    local ok = pcall(HttpPost, "ftp://d")
    check("http post protocol", not ok)
    ok = pcall(HttpGet, "https://e", "cache")
    check("http get no-cache type", not ok)
end

------------------------------------------------------------------------
-- small APIs
------------------------------------------------------------------------
do
    local third = coroutine.create(function() end)
    local other = coroutine.create(function() end)
    function getallthreads() return { other, third, third } end
    local function getthreads()
        local current = coroutine.running()
        local result, seen = {}, {}
        local ok, threads = pcall(getallthreads)
        if ok and type(threads) == "table" then
            for _, thread in ipairs(threads) do
                if type(thread) == "thread" and thread ~= current and not seen[thread] then
                    seen[thread] = true
                    result[#result + 1] = thread
                end
            end
        end
        return result
    end
    local threads
    other = coroutine.create(function() threads = getthreads() end)
    coroutine.resume(other)
    check("getthreads filters current and duplicates", #threads == 1 and threads[1] == third)

    local value = 17
    local function getscriptglobals(target)
        if target == nil then return getgenv() end
        if type(target) == "thread" then return { thread = true } end
        if type(target) == "function" then return { ["function"] = true } end
        if typeof(target) == "Instance" then return { instance = true } end
        error("getscriptglobals expects script, thread, function, or nil", 2)
    end
    function typeof(target)
        if type(target) == "table" and target.__instance then return "Instance" end
        return type(target)
    end
    check("globals nil", getscriptglobals() == env)
    check("globals thread", getscriptglobals(other).thread == true)
    check("globals function", getscriptglobals(function() end)["function"] == true)
    check("globals instance", getscriptglobals({ __instance = true }).instance == true)
    check("globals rejects", not pcall(getscriptglobals, value))
end

------------------------------------------------------------------------
-- metatable helpers
------------------------------------------------------------------------
do
    local readonly = {}
    local metatables = {}
    function getrawmetatable(object) return metatables[object] end
    function isreadonly(object) return readonly[object] == true end
    function setreadonly(object, value) readonly[object] = value end
    local restored = {}
    function restorefunction(target) restored[#restored + 1] = target end
    local function getmetafield(object, field)
        assert(type(field) == "string", "getmetafield expects a string field")
        local ok, metatable_ = pcall(getrawmetatable, object)
        if not ok or type(metatable_) ~= "table" then return nil end
        return rawget(metatable_, field)
    end
    local function iswritable(object)
        assert(type(object) == "table", "iswritable expects a table")
        return not isreadonly(object)
    end
    local function makewritable(object)
        assert(type(object) == "table", "makewritable expects a table")
        setreadonly(object, false)
        return object
    end
    local object = {}
    metatables[object] = { __index = function() end, __call = function() end }
    check("metafield present", getmetafield(object, "__call") ~= nil)
    check("metafield absent", getmetafield(object, "__add") == nil)
    check("writable", iswritable(object))
    check("make writable", makewritable(object) == object)
    readonly[object] = true
    check("readonly detected", not iswritable(object))
    restorefunction(metatables[object].__call)
    check("restore forwarded", #restored == 1)
end

------------------------------------------------------------------------
-- connection helpers
------------------------------------------------------------------------
do
    local connection
    function getconnections() return { connection } end
    function typeof(value)
        if type(value) == "table" and value.__instance then return "Instance" end
        return type(value)
    end
    local function getconnection(signal, index)
        assert(typeof(signal) == "RBXScriptSignal", "getconnection expects an RBXScriptSignal")
        assert(type(index) == "number", "getconnection expects a connection index")
        index = math.floor(index)
        if index < 1 then return nil end
        local connections = getconnections(signal)
        return connections and connections[index] or nil
    end
    local enabled = false
    connection = {
        __instance = true,
        Enabled = true,
        ForeignState = false,
        LuaConnection = true,
        Thread = coroutine.create(function() end),
        Function = function() return "callback" end,
        Enable = function() enabled = true; connection.Enabled = true end,
        Disable = function() enabled = false; connection.Enabled = false end,
    }
    local signal = setmetatable({ __instance = true, __signal = true }, {
        __tostring = function() return "signal" end,
    })
    -- typeof sees the marker as a plain table; the stub accepts the signal table.
    local previous = typeof
    typeof = function(value)
        if type(value) == "table" and value.__signal then return "RBXScriptSignal" end
        return previous(value)
    end
    check("getconnection finds row", getconnection(signal, 1.9) == connection)
    check("getconnection rejects low index", getconnection(signal, 0) == nil)
    check("getconnection validates signal", not pcall(getconnection, {}, 1))
    check("enabled flag", connection.Enabled == true)
    connection:Disable()
    check("disable", enabled == false and connection.Enabled == false)
    connection:Enable()
    check("enable", enabled == true and connection.Enabled == true)
    check("function field", type(connection.Function) == "function")
    check("thread field", type(connection.Thread) == "thread")
end

print(string.format("RESULT passed=%d failed=%d", passed, failed))
if failed > 0 then error("native bundle tests failed") end
