-- Offline contract stubs for the Signal / MessageBox / DirectoryWatcher /
-- hooksignal family. The runtime implementation is native now; this mirrors
-- the old Lua logic so the object shapes, once/disconnect semantics, the
-- message box state machine, watcher polling and hooksignal proxying stay
-- exercised.
local passed, failed = 0, 0
local function check(name, condition, detail)
    if condition then passed += 1 else failed += 1; print("FAIL " .. name .. " " .. tostring(detail or "")) end
end

-- Task stub: spawn runs inline unless a test defers it, wait is replaced per
-- test and delay queues its callback.
local deferred_spawns = {}
local defer_spawns = false
local wait_stub = function() end
task = {
    spawn = function(fn, ...)
        if defer_spawns then deferred_spawns[#deferred_spawns + 1] = { fn, ... }; return end
        return fn(...)
    end,
    wait = function(...) return wait_stub(...) end,
    delay = function(_, fn) deferred_spawns[#deferred_spawns + 1] = { fn }; end,
}

local env = {}
function getgenv() return env end
local reported = {}
env.__synx_report_error_raw = function(kind, source, message, trace)
    reported[#reported + 1] = { kind = kind, source = source, message = message, trace = trace }
end

-- Filesystem stubs for DirectoryWatcher.
local files = {}
local folders = {}
function listfiles(path, recursive)
    local result = {}
    if folders[path] ~= nil then
        for entry in pairs(folders[path]) do result[#result + 1] = entry end
    end
    for entry in pairs(files) do
        if string.sub(entry, 1, #path) == path then result[#result + 1] = entry end
    end
    return result
end
function isfile(path) return files[path] ~= nil end
function readfile(path)
    if files[path] == nil then error("cannot read " .. path) end
    return files[path]
end

-- Signal stubs for hooksignal.
local fake_signal = { connected = nil, connect_count = 0 }
function fake_signal:Connect(callback)
    self.connected = callback
    self.connect_count += 1
    local signal = self
    return { Disconnect = function() signal.connected = nil end }
end
local connection_state = {}
local function make_connection(enabled, callback, lua_connection)
    local connection = { Enabled = enabled, Function = callback, LuaConnection = lua_connection }
    function connection:Disable() connection_state.disabled += 1; self.Enabled = false end
    function connection:Enable() connection_state.enabled += 1; self.Enabled = true end
    return connection
end
local connections = {}
function getconnections(signal)
    if signal ~= fake_signal then error("unexpected signal") end
    return connections
end
function typeof(value)
    if value == fake_signal then return "RBXScriptSignal" end
    if type(value) == "table" and value.__signal then return "RBXScriptSignal" end
    return type(value)
end
function __synx_signal_layout_raw(signal) return "class=Fake|event=Fire" end

-- @@INSERT_FAMILY@@
Signal = Signal or {}
function Signal.new()
    local listeners = {}
    local event = {}
    local function connect(callback, once)
        assert(type(callback) == "function", "Connect expects a function")
        local record = { callback = callback, once = once }
        local connection = { Connected = true }
        function connection:Disconnect()
            self.Connected = false
            listeners[record] = nil
        end
        function connection:Fire(...)
            return callback(...)
        end
        record.connection = connection
        listeners[record] = true
        return connection
    end
    function event:Connect(callback) return connect(callback, false) end
    function event:Once(callback) return connect(callback, true) end
    function event:Wait()
        assert(coroutine.isyieldable(), "Wait requires a yieldable thread")
        local waiting = coroutine.running()
        self:Once(function(...) task.spawn(waiting, ...) end)
        return coroutine.yield()
    end
    function event:Fire(...)
        local pending = {}
        for record in pairs(listeners) do pending[#pending + 1] = record end
        for _, record in ipairs(pending) do
            if record.connection.Connected then
                if record.once then record.connection:Disconnect() end
                task.spawn(record.callback, ...)
            end
        end
    end
    return event
end

DirectoryWatcher = DirectoryWatcher or {}
function DirectoryWatcher.new(path)
    assert(type(path) == "string", "DirectoryWatcher.new expects a path")
    local watcher = { OnChanged = Signal.new(), _destroyed = false, _snapshot = {} }
    local function snapshot()
        local state = {}
        local ok, entries = pcall(listfiles, path, true)
        if ok and type(entries) == "table" then
            for _, entry in ipairs(entries) do
                local file_ok, is_file = pcall(isfile, entry)
                if file_ok and is_file then
                    local read_ok, content = pcall(readfile, entry)
                    if read_ok then state[entry] = content end
                end
            end
        end
        return state
    end
    watcher._snapshot = snapshot()
    task.spawn(function()
        while not watcher._destroyed do
            task.wait(0.05)
            if watcher._destroyed then break end
            local next_state = snapshot()
            for entry, content in pairs(next_state) do
                if watcher._snapshot[entry] ~= content then
                    pcall(function() watcher.OnChanged:Fire(entry) end)
                end
            end
            watcher._snapshot = next_state
        end
    end)
    function watcher:Destroy()
        self._destroyed = true
    end
    return watcher
end
DirectoryWatcher.New = DirectoryWatcher.new

MessageBox = MessageBox or {}
MessageBox.Icons = MessageBox.Icons or {
    Error = "Error", Question = "Question", Warning = "Warning", Information = "Information",
}
local message_box_methods = {}
function message_box_methods:OnChoice(callback)
    assert(type(callback) == "function", "OnChoice expects a function")
    self._callback = callback
end
function message_box_methods:Close()
    if self._done then return end
    self:__deliver("ForceClosed")
end
function message_box_methods:Show()
    if self._done or self._showing then return end
    self._showing = true
    if self._yield == false then
        if type(self._duration) == "number" and self._duration > 0 then
            task.delay(self._duration, function()
                if not self._done and not self._closed then self:__deliver("TimedOut") end
            end)
        end
        return
    end
    local started = os.clock()
    local duration = type(self._duration) == "number" and self._duration or nil
    while not self._done do
        if duration and os.clock() - started >= duration then
            self:__deliver("TimedOut")
            break
        end
        task.wait(0.05)
    end
    self._showing = false
end
local function report_callback_error(failure)
    local text_ok, text = pcall(tostring, failure)
    local message = text_ok and text or "unknown error"
    local trace = message
    if type(debug) == "table" and type(debug.traceback) == "function" then
        local trace_ok, traced = pcall(debug.traceback, message, 2)
        if trace_ok and type(traced) == "string" and #traced > 0 then trace = traced end
    end
    local report = rawget(getgenv(), "__synx_report_error_raw")
    if type(report) == "function" then
        pcall(report, "runtime", "Synapse X User Script", message, trace)
    else
        pcall(warn, "[Synapse X] Runtime Error\n" .. trace)
    end
    return message
end
function message_box_methods:__deliver(choice)
    if self._done then return end
    self._done = true
    self._closed = true
    local callback = self._callback
    if type(callback) == "function" then
        xpcall(callback, report_callback_error, choice)
    end
end
function MessageBox.new(options)
    assert(type(options) == "table" or options == nil, "MessageBox.new expects an options table")
    options = options or {}
    local object = setmetatable({
        _callback = options.Callback,
        _yield = options.Yield ~= false,
        _duration = options.Duration,
        _done = false,
        _closed = false,
        _showing = false,
        Title = options.Title,
        Text = options.Text,
        Icon = options.Icon,
        Buttons = options.Buttons,
    }, { __index = message_box_methods })
    return object
end
MessageBox.New = MessageBox.new

local signal_hook_states = {}
local function signal_key(signal)
    if type(__synx_signal_layout_raw) == "function" then
        local layout = __synx_signal_layout_raw(signal)
        if type(layout) == "string" then return layout end
    end
    return tostring(signal)
end
function hooksignal(signal, hook)
    assert(typeof(signal) == "RBXScriptSignal", "hooksignal expects an RBXScriptSignal")
    assert(type(hook) == "function", "hooksignal expects a hook function")
    restoresignal(signal)
    local connections = getconnections(signal)
    assert(type(connections) == "table", "hooksignal could not enumerate connections")
    local entries = {}
    for index, connection in ipairs(connections) do
        if type(connection) == "table" and connection.LuaConnection and connection.Enabled then
            local original = connection.Function
            if type(original) == "function" then
                local ok = pcall(function() connection:Disable() end)
                if ok then
                    entries[#entries + 1] = { connection = connection, callback = original }
                end
            end
        end
    end
    local proxy
    proxy = signal:Connect(function(...)
        local arguments = table.pack(...)
        local count = #entries
        for index, entry in ipairs(entries) do
            local info = {
                Connection = entry.connection,
                Function = entry.callback,
                Index = count - index,
            }
            local allow = hook(info, table.unpack(arguments, 1, arguments.n))
            if allow ~= false then
                xpcall(entry.callback, report_callback_error,
                    table.unpack(arguments, 1, arguments.n))
            end
        end
    end)
    signal_hook_states[signal_key(signal)] = { entries = entries, proxy = proxy }
end
hook_signal = hooksignal
function restoresignal(signal)
    local key = signal_key(signal)
    local state = signal_hook_states[key]
    if not state then return end
    signal_hook_states[key] = nil
    if state.proxy then pcall(function() state.proxy:Disconnect() end) end
    for _, entry in ipairs(state.entries) do
        pcall(function() entry.connection:Enable() end)
    end
end
restore_signal = restoresignal
function issignalhooked(signal)
    return signal_hook_states[signal_key(signal)] ~= nil
end
is_signal_hooked = issignalhooked

-- Signal shape and semantics.
local event = Signal.new()
check("signal shape", type(event.Connect) == "function" and type(event.Once) == "function"
    and type(event.Wait) == "function" and type(event.Fire) == "function")
local seen = {}
local connection = event:Connect(function(value) seen[#seen + 1] = value; return value * 2 end)
check("connection shape", connection.Connected == true and type(connection.Disconnect) == "function"
    and type(connection.Fire) == "function")
check("connection fire returns results", connection:Fire(3) == 6)
event:Fire(4)
check("fire delivers", #seen == 2 and seen[1] == 3 and seen[2] == 4, #seen)
connection:Disconnect()
check("disconnect clears connected", connection.Connected == false)
event:Fire(5)
check("disconnected listener stays quiet", #seen == 2, #seen)
local once_count = 0
event:Once(function() once_count += 1 end)
event:Fire()
event:Fire()
check("once fires once", once_count == 1, once_count)
local ok, reason = pcall(function() event:Connect("nope") end)
check("connect validates", ok == false and tostring(reason):find("Connect expects a function", 1, true) ~= nil, reason)

-- MessageBox shape and state machine.
check("icons kept", MessageBox.Icons.Error == "Error" and MessageBox.Icons.Question == "Question")
local box = MessageBox.new({ Title = "T", Text = "X", Duration = 5 })
check("box fields", box.Title == "T" and box.Text == "X" and box._yield == true and box._duration == 5)
check("box alias", MessageBox.New == MessageBox.new)
local choice = nil
box:OnChoice(function(value) choice = value end)
local ok_onchoice = pcall(function() box:OnChoice(1) end)
check("onchoice validates", ok_onchoice == false)
deferred_spawns = {}
box._yield = false
box:Show()
check("non-yield show schedules timeout", #deferred_spawns == 1)
deferred_spawns[1][1]()
check("timeout delivers", choice == "TimedOut", choice)
box = MessageBox.new()
choice = nil
box:OnChoice(function(value) choice = value end)
box:Close()
check("close delivers once", choice == "ForceClosed", choice)
box:Close()
check("close is idempotent", choice == "ForceClosed")
box = MessageBox.new()
local errored = nil
box:OnChoice(function() error("boom-box") end)
reported = {}
box:Close()
check("callback errors reported", #reported == 1 and string.find(reported[1].message, "boom-box", 1, true) ~= nil,
    reported[1] and reported[1].message)

-- DirectoryWatcher polls and diffs.
files = { ["watched/a.lua"] = "one", ["watched/b.lua"] = "same" }
deferred_spawns = {}
defer_spawns = true
local watcher = DirectoryWatcher.new("watched")
defer_spawns = false
check("watcher shape", type(watcher.OnChanged) == "table" and watcher._destroyed == false
    and type(watcher._snapshot) == "table" and type(watcher.Destroy) == "function")
check("watcher aliases", DirectoryWatcher.New == DirectoryWatcher.new)
check("initial snapshot", watcher._snapshot["watched/a.lua"] == "one")
local changed = {}
watcher.OnChanged:Connect(function(entry) changed[#changed + 1] = entry end)
files["watched/a.lua"] = "two"
files["watched/c.lua"] = "new"
local waits = 0
wait_stub = function()
    waits += 1
    if waits >= 2 then watcher._destroyed = true end
end
deferred_spawns[1][1](table.unpack(deferred_spawns[1], 2, deferred_spawns[1].n or #deferred_spawns[1]))
wait_stub = function() end
table.sort(changed)
check("watcher fires changed entries", #changed == 2 and changed[1] == "watched/a.lua"
    and changed[2] == "watched/c.lua", table.concat(changed, ","))
check("watcher refreshes snapshot", watcher._snapshot["watched/a.lua"] == "two"
    and watcher._snapshot["watched/c.lua"] == "new")
local stopped
defer_spawns = true
stopped = DirectoryWatcher.new("watched")
defer_spawns = false
stopped:Destroy()
check("destroy stops watcher", stopped._destroyed == true)

-- hooksignal disables, proxies and restores.
connection_state = { disabled = 0, enabled = 0 }
local first_callback = function(value) return "first", value end
local second_callback = function(value) return "second", value end
connections = {
    make_connection(true, first_callback, true),
    make_connection(false, second_callback, true),
    make_connection(true, first_callback, false),
}
fake_signal.connected = nil
local hook_calls = {}
hooksignal(fake_signal, function(info, value)
    hook_calls[#hook_calls + 1] = { info = info, value = value }
    return value ~= "blocked"
end)
check("hook disables live connections", connection_state.disabled == 1, connection_state.disabled)
check("hook installs proxy", fake_signal.connect_count == 1 and type(fake_signal.connected) == "function")
check("hook state visible", issignalhooked(fake_signal) == true and is_signal_hooked == issignalhooked)
fake_signal.connected("hello")
check("hook sees info", #hook_calls == 1 and hook_calls[1].info.Index == 0
    and hook_calls[1].info.Function == first_callback
    and hook_calls[1].info.Connection == connections[1] and hook_calls[1].value == "hello")
fake_signal.connected("blocked")
check("hook false blocks callback", #hook_calls == 2)
restoresignal(fake_signal)
check("restore enables connections", connection_state.enabled == 1, connection_state.enabled)
check("restore clears state", issignalhooked(fake_signal) == false)
check("restore aliases", restore_signal == restoresignal and hook_signal == hooksignal)

print(string.format("RESULT passed=%d failed=%d", passed, failed))
if failed > 0 then error("signal family tests failed") end
