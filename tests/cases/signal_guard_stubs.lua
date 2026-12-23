-- Lua stub of the signal __namecall guard install block that now lives in
-- native/signal.rs. The signal_api case injects this so the old contract
-- stays exercised offline.
local guard_signal_callback = __synx_signal_guard_callback_raw
local executor_caller = __synx_signal_executor_caller_raw
do
    local sample_ok, sample = pcall(function() return game:GetService("RunService").Heartbeat end)
    local sample_metatable
    if sample_ok then
        pcall(function() sample_metatable = getrawmetatable(sample) end)
    end
    if type(sample_metatable) == "table"
        and type(rawget(sample_metatable, "__namecall")) == "function"
        and type(hookmetamethod) == "function" and type(getnamecallmethod) == "function" then
        local original
        local hooked, previous = pcall(hookmetamethod, sample, "__namecall", function(self, ...)
            local method = getnamecallmethod()
            if (method == "Connect" or method == "Once" or method == "ConnectParallel")
                and executor_caller() then
                local arguments = table.pack(...)
                if type(arguments[1]) == "function" then
                    arguments[1] = guard_signal_callback(arguments[1])
                end
                return original(self, table.unpack(arguments, 1, arguments.n))
            end
            return original(self, ...)
        end)
        if hooked and type(previous) == "function" then
            original = previous
        else
            local report = rawget(getgenv(), "__synx_report_error_raw")
            if type(report) == "function" then
                pcall(report, "internal", "Synapse X Executor",
                    "signal callback guard unavailable: " .. tostring(previous), "")
            end
        end
    end
end
