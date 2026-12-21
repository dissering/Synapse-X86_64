using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Threading.Tasks;

namespace Synapse_X
{
    // "Synapse MCP" - a Model Context Protocol server over stdio. It is the
    // same single-file executable launched with --mcp, so an MCP client can
    // start it directly while the UI keeps running separately. Tools drive a
    // live Elixir client through the executor's control pipe.
    internal static class McpServer
    {
        private const string ProtocolVersion = "2024-11-05";
        private const string ServerName = "Synapse MCP";
        private const string ServerVersion = "2.1.3b";

        private static readonly ExecutorBackendService Backend = ExecutorBackendService.CreateDefault();

        private sealed class McpProtocolException : Exception
        {
            internal int Code { get; }
            internal McpProtocolException(int code, string message) : base(message) { Code = code; }
        }

        internal static int Run()
        {
            if (!IsEnabledInSettings())
            {
                Console.Error.WriteLine("Synapse MCP is disabled in Synapse X options.");
                return 2;
            }
            string line;
            while ((line = Console.In.ReadLine()) != null)
            {
                if (string.IsNullOrWhiteSpace(line)) continue;
                try
                {
                    if (JsonNode.Parse(line) is JsonObject request)
                    {
                        JsonObject response = Handle(request);
                        if (response != null)
                        {
                            Console.Out.WriteLine(response.ToJsonString());
                            Console.Out.Flush();
                        }
                    }
                }
                catch (JsonException exception)
                {
                    Console.Error.WriteLine("Synapse MCP: invalid JSON: " + exception.Message);
                }
            }
            return 0;
        }

        private static bool IsEnabledInSettings()
        {
            try
            {
                string path = UserDataPaths.Settings;
                if (!File.Exists(path)) return true;
                string[] lines = File.ReadAllLines(path);
                if (lines.Length < 9) return true;
                return !bool.TryParse(lines[8], out bool enabled) || enabled;
            }
            catch (IOException) { return true; }
            catch (UnauthorizedAccessException) { return true; }
        }

        private static JsonObject Handle(JsonObject request)
        {
            JsonNode id = request["id"];
            if (id == null) return null; // notifications never get a response
            string method = request["method"]?.GetValue<string>() ?? "";
            try
            {
                JsonNode result = method switch
                {
                    "initialize" => Initialize(),
                    "ping" => new JsonObject(),
                    "tools/list" => ListTools(),
                    "tools/call" => CallTool(request["params"] as JsonObject),
                    _ => throw new McpProtocolException(-32601, "Method not found: " + method),
                };
                return new JsonObject { ["jsonrpc"] = "2.0", ["id"] = Clone(id), ["result"] = result };
            }
            catch (McpProtocolException exception)
            {
                return ErrorResponse(id, exception.Code, exception.Message);
            }
            catch (Exception exception)
            {
                return ErrorResponse(id, -32603, exception.Message);
            }
        }

        private static JsonNode Clone(JsonNode node)
            => node == null ? null : JsonNode.Parse(node.ToJsonString());

        private static bool TryNumber(JsonNode node, out double number)
        {
            number = 0;
            return node is JsonValue value && value.TryGetValue(out double parsed)
                && (number = parsed) == parsed;
        }

        private static JsonObject ErrorResponse(JsonNode id, int code, string message)
        {
            return new JsonObject
            {
                ["jsonrpc"] = "2.0",
                ["id"] = Clone(id),
                ["error"] = new JsonObject { ["code"] = code, ["message"] = message },
            };
        }

        private static JsonObject Initialize()
        {
            return new JsonObject
            {
                ["protocolVersion"] = ProtocolVersion,
                ["capabilities"] = new JsonObject { ["tools"] = new JsonObject() },
                ["serverInfo"] = new JsonObject
                {
                    ["name"] = ServerName,
                    ["version"] = ServerVersion,
                },
            };
        }

        private static JsonObject TextResult(string text, bool isError = false)
        {
            return new JsonObject
            {
                ["content"] = new JsonArray(new JsonObject { ["type"] = "text", ["text"] = text }),
                ["isError"] = isError,
            };
        }

        private static JsonObject Property(string type, string description)
        {
            return new JsonObject { ["type"] = type, ["description"] = description };
        }

        private static JsonObject Tool(string name, string description,
            JsonObject properties, params string[] required)
        {
            var schema = new JsonObject
            {
                ["type"] = "object",
                ["properties"] = properties,
            };
            if (required.Length > 0)
            {
                var list = new JsonArray();
                foreach (string item in required) list.Add(JsonValue.Create(item));
                schema["required"] = list;
            }
            return new JsonObject
            {
                ["name"] = name,
                ["description"] = description,
                ["inputSchema"] = schema,
            };
        }

        private static JsonObject PidProperty()
            => Property("number", "Optional Elixir client PID; defaults to the first running client.");

        private static JsonObject ListTools()
        {
            var tools = new JsonArray
            {
                Tool("execute_script",
                    "Run Luau in the attached Elixir client and return the execution output.",
                    new JsonObject
                    {
                        ["code"] = Property("string", "Luau source to execute."),
                        ["pid"] = PidProperty(),
                    }, "code"),
                Tool("get_console_output",
                    "Read buffered Synapse X console output (script prints, warnings and errors).",
                    new JsonObject
                    {
                        ["pid"] = PidProperty(),
                        ["after_id"] = Property("number", "Only return entries newer than this id."),
                    }),
                Tool("get_script_errors",
                    "Read structured script errors (kind, source, message, traceback).",
                    new JsonObject
                    {
                        ["pid"] = PidProperty(),
                        ["after_id"] = Property("number", "Only return errors newer than this id."),
                    }),
                Tool("get_diagnostic",
                    "Return the executor's VM diagnostic report for an attached client.",
                    new JsonObject { ["pid"] = PidProperty() }),
                Tool("list_clients",
                    "List the Elixir game clients visible to Synapse X.",
                    new JsonObject()),
                Tool("get_guidance",
                    "Return Synapse MCP usage guidance and executor API notes.",
                    new JsonObject()),
            };
            return new JsonObject { ["tools"] = tools };
        }

        private static int ResolvePid(JsonObject arguments)
        {
            if (TryNumber(arguments?["pid"], out double pid))
                return (int)pid;
            RuntimeProcess runtime = Backend.DiscoverRuntimes().FirstOrDefault();
            if (runtime == null) throw new InvalidOperationException("No Elixir game client is running.");
            return runtime.Pid;
        }

        private static ulong ResolveAfterId(JsonObject arguments)
        {
            return TryNumber(arguments?["after_id"], out double afterId) && afterId >= 0
                ? (ulong)afterId
                : 0UL;
        }

        private static JsonObject CallTool(JsonObject parameters)
        {
            string name = parameters?["name"]?.GetValue<string>() ?? "";
            JsonObject arguments = parameters?["arguments"] as JsonObject ?? new JsonObject();
            switch (name)
            {
                case "execute_script":
                {
                    string code = arguments["code"]?.GetValue<string>()
                        ?? throw new McpProtocolException(-32602, "execute_script requires code");
                    int pid = ResolvePid(arguments);
                    BackendExecutionResult result = Backend.ExecuteAsync(pid, code).GetAwaiter().GetResult();
                    string text = result.Success
                        ? (string.IsNullOrWhiteSpace(result.Output) ? "Executed." : result.Output)
                        : "Execution failed: " + (string.IsNullOrWhiteSpace(result.Output) ? result.Message : result.Output);
                    return TextResult(text, !result.Success);
                }
                case "get_console_output":
                {
                    int pid = ResolvePid(arguments);
                    IReadOnlyList<BackendConsoleMessage> messages =
                        Backend.PollConsoleOutputAsync(pid, ResolveAfterId(arguments)).GetAwaiter().GetResult();
                    if (messages.Count == 0) return TextResult("(no console output)");
                    return TextResult(string.Join("\n", messages.Select(message =>
                        $"[{message.Id}] {LevelName(message.Level)} {message.Text}")));
                }
                case "get_script_errors":
                {
                    int pid = ResolvePid(arguments);
                    IReadOnlyList<ScriptErrorInfo> errors =
                        Backend.PollScriptErrorsAsync(pid, ResolveAfterId(arguments)).GetAwaiter().GetResult();
                    if (errors.Count == 0) return TextResult("(no script errors)");
                    return TextResult(string.Join("\n\n", errors.Select(error =>
                        $"[{error.Id}] {ScriptErrorInfo.KindLabel(error.Kind)} ({error.Source})\n{error.Message}" +
                        (string.IsNullOrWhiteSpace(error.Traceback) ? "" : "\n" + error.Traceback))));
                }
                case "get_diagnostic":
                {
                    int pid = ResolvePid(arguments);
                    string diagnostic = Backend.DiagnosticAsync(pid).GetAwaiter().GetResult();
                    return TextResult(diagnostic);
                }
                case "list_clients":
                {
                    IReadOnlyList<RuntimeProcess> runtimes = Backend.DiscoverRuntimes();
                    if (runtimes.Count == 0) return TextResult("(no Elixir clients)");
                    return TextResult(string.Join("\n", runtimes.Select(runtime =>
                        $"pid {runtime.Pid} started {runtime.StartTimeUtc:u} working set {runtime.WorkingSetBytes} bytes")));
                }
                case "get_guidance":
                    return TextResult(Guidance);
                default:
                    throw new McpProtocolException(-32602, "Unknown tool: " + name);
            }
        }

        private static string LevelName(byte level)
        {
            return level == 1 ? "warn" : level == 2 ? "error" : "info";
        }

        private const string Guidance = @"# Synapse MCP guidance

Synapse MCP exposes the Synapse X executor (Elixir x86-64 client) to an MCP client.

## Tools
- execute_script: runs Luau with the executor's globals (game, task, syn.*, getgenv,
  hookfunction, getconnections, request, ...). Prefer yielding-aware code: top-level
  scripts run on a yieldable thread, so task.wait and WaitForChild work.
- get_console_output / get_script_errors: poll after_id to follow new entries.
- get_diagnostic: VM attachment details for a client.
- list_clients: PIDs of running Elixir clients.

## Practical notes
- Use WaitForChild with a timeout instead of busy loops when a service or child may
  not exist yet.
- RemoteEvents: :FireServer(...) for events, :InvokeServer(...) for functions;
  BindableEvent uses :Fire(...).
- For long-running UI or loops, keep references in getgenv() so GC does not collect
  them, and clean up connections when done.
- Anti-cheat work: stay inside the executor sandbox (hookfunction, getrawmetatable,
  debug.*), avoid writing files the game can read, and test one change at a time.
- Errors raised inside task.spawn/defer/delay callbacks are reported to the Synapse X
  console; when the console is disabled they go to the Roblox console instead.
";
    }
}
