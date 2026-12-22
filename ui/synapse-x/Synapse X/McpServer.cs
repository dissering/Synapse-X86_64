using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;

namespace Synapse_X
{
    // "Synapse MCP" - a Model Context Protocol server over stdio. It is the
    // same single-file executable launched with --mcp, so an MCP client can
    // start it directly while the UI keeps running separately. Tools drive a
    // live Elixir client through the executor's control pipe and manage the
    // workspace, scripts and settings under %LOCALAPPDATA%\Synapse X.
    internal static class McpServer
    {
        private const string ProtocolVersion = "2024-11-05";
        private const string ServerName = "Synapse MCP";
        private const string ServerVersion = "2.1.3b";

        // MaxScriptBytes mirrors ExecutorBackendService.MaxScriptBytes: the
        // executor refuses larger sources, so the MCP layer refuses them first.
        private const int MaxScriptBytes = 10 * 1024 * 1024;
        private const int MaxRequestChars = 16 * 1024 * 1024;
        private const int MaxPathChars = 512;
        private const int MaxScriptNameChars = 120;
        private const int MaxSettingNameChars = 64;
        private const int MaxThemeChars = 120;
        private const int MaxScriptListEntries = 1000;

        private static readonly string[] ScriptExtensions = { ".lua", ".luau", ".txt" };
        private static readonly string[] ExecutableExtensions = { ".lua", ".luau" };
        private static readonly string[] SettingNames =
        {
            "auto_inject", "clear_editor_prompt", "console_enabled", "mcp_enabled",
            "tab_closing_prompt", "theme", "top_most", "unlock_fps",
        };
        private static readonly UTF8Encoding StrictUtf8 = new UTF8Encoding(false, true);
        private static readonly UTF8Encoding Utf8NoBom = new UTF8Encoding(false);

        private static readonly ExecutorBackendService Backend = ExecutorBackendService.CreateDefault();

        private sealed class McpProtocolException : Exception
        {
            internal int Code { get; }
            internal McpProtocolException(int code, string message) : base(message) { Code = code; }
        }

        // Reads newline-delimited requests without letting a hostile client grow
        // memory: anything past maxChars for one line is discarded, reported as
        // an invalid request, and the server keeps serving the next line.
        private sealed class BoundedLineReader
        {
            private readonly TextReader reader;
            private readonly int maxChars;
            private char[] buffer = Array.Empty<char>();
            private int offset;
            private int count;

            internal BoundedLineReader(TextReader reader, int maxChars)
            {
                this.reader = reader ?? throw new ArgumentNullException(nameof(reader));
                this.maxChars = maxChars;
            }

            internal string ReadLine()
            {
                var line = new StringBuilder();
                var tooLong = false;
                var sawAny = false;
                while (true)
                {
                    if (count == 0)
                    {
                        buffer = new char[8192];
                        count = reader.Read(buffer, 0, buffer.Length);
                        offset = 0;
                        if (count <= 0) { count = 0; break; }
                    }
                    sawAny = true;
                    int newline = Array.IndexOf(buffer, '\n', offset, count);
                    int take = newline < 0 ? count : newline - offset;
                    if (take > 0)
                    {
                        if (!tooLong)
                        {
                            if (line.Length + take > maxChars) tooLong = true;
                            else line.Append(buffer, offset, take);
                        }
                        offset += take;
                        count -= take;
                    }
                    if (newline >= 0)
                    {
                        offset++;
                        count--;
                        break;
                    }
                }
                if (tooLong)
                    throw new McpProtocolException(-32600, "Request exceeds the maximum size of " + maxChars + " characters.");
                if (!sawAny && line.Length == 0) return null;
                if (line.Length > 0 && line[line.Length - 1] == '\r') line.Length--;
                return line.ToString();
            }
        }

        internal static int Run()
        {
            // Speak UTF-8 regardless of the inherited console code page; MCP
            // hosts always frame messages as UTF-8 JSON.
            using var input = new StreamReader(Console.OpenStandardInput(), Utf8NoBom,
                detectEncodingFromByteOrderMarks: true, bufferSize: 4096, leaveOpen: true);
            using var output = new StreamWriter(Console.OpenStandardOutput(), Utf8NoBom,
                bufferSize: 4096, leaveOpen: true) { AutoFlush = true };
            return Run(input, output);
        }

        internal static int Run(TextReader input, TextWriter output)
        {
            if (!IsEnabledInSettings())
            {
                Console.Error.WriteLine("Synapse MCP is disabled in Synapse X options.");
                return 2;
            }
            try { UserDataPaths.Initialize(); }
            catch (IOException) { }
            catch (UnauthorizedAccessException) { }
            var lines = new BoundedLineReader(input, MaxRequestChars);
            while (true)
            {
                string line;
                try { line = lines.ReadLine(); }
                catch (McpProtocolException oversized)
                {
                    if (!TryWrite(output, ErrorResponse(null, oversized.Code, oversized.Message))) return 0;
                    continue;
                }
                catch (IOException) { return 0; }          // client vanished
                catch (ObjectDisposedException) { return 0; }
                if (line == null) return 0;                // clean end of input
                if (string.IsNullOrWhiteSpace(line)) continue;
                JsonObject response;
                try { response = ProcessLine(line); }
                catch (Exception exception)
                {
                    // One bad request must never take the server down.
                    Console.Error.WriteLine("Synapse MCP: request failed: " + exception.Message);
                    response = ErrorResponse(null, -32603, "Internal error: " + exception.Message);
                }
                if (response != null && !TryWrite(output, response)) return 0;
            }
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

        private static bool TryWrite(TextWriter output, JsonObject response)
        {
            try
            {
                output.WriteLine(response.ToJsonString());
                output.Flush();
                return true;
            }
            catch (IOException) { return false; }
            catch (ObjectDisposedException) { return false; }
        }

        private static JsonObject ProcessLine(string line)
        {
            JsonNode node;
            try { node = JsonNode.Parse(line); }
            catch (JsonException exception)
            { return ErrorResponse(null, -32700, "Parse error: " + exception.Message); }
            if (node is not JsonObject request)
                return ErrorResponse(null, -32600, "Invalid Request: expected a JSON object.");
            return Handle(request);
        }

        private static JsonObject Handle(JsonObject request)
        {
            JsonNode id = request["id"];
            if (!IsValidId(id))
                return ErrorResponse(null, -32600, "Invalid Request: id must be a string, number or null.");
            JsonNode methodNode = request["method"];
            if (methodNode is not JsonValue methodValue || !methodValue.TryGetValue(out string method) ||
                string.IsNullOrWhiteSpace(method))
            {
                return id == null ? null : ErrorResponse(id, -32600, "Invalid Request: method must be a non-empty string.");
            }
            JsonNode versionNode = request["jsonrpc"];
            if (versionNode != null &&
                !(versionNode is JsonValue versionValue && versionValue.TryGetValue(out string version) && version == "2.0"))
            {
                return id == null ? null : ErrorResponse(id, -32600, "Invalid Request: jsonrpc must be \"2.0\".");
            }
            try
            {
                JsonNode result = method switch
                {
                    "initialize" => Initialize(),
                    "ping" => new JsonObject(),
                    "tools/list" => ListTools(),
                    "tools/call" => CallTool(ToolCallParameters(request)),
                    _ => throw new McpProtocolException(-32601, "Method not found: " + method),
                };
                return id == null ? null : new JsonObject
                {
                    ["jsonrpc"] = "2.0",
                    ["id"] = Clone(id),
                    ["result"] = result,
                };
            }
            catch (McpProtocolException exception)
            {
                return id == null ? null : ErrorResponse(id, exception.Code, exception.Message);
            }
            catch (Exception exception)
            {
                return id == null ? null : ErrorResponse(id, -32603, "Internal error: " + exception.Message);
            }
        }

        private static JsonObject ToolCallParameters(JsonObject request)
        {
            JsonNode parameters = request["params"];
            if (parameters is JsonObject arguments) return arguments;
            throw new McpProtocolException(-32602, "tools/call requires params to be an object.");
        }

        private static bool IsValidId(JsonNode id)
        {
            if (id == null) return true;
            return id is JsonValue value &&
                (value.TryGetValue(out string _) || value.TryGetValue(out double _));
        }

        private static JsonNode Clone(JsonNode node)
            => node == null ? null : JsonNode.Parse(node.ToJsonString());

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
                ["instructions"] = "Synapse MCP drives the Synapse X executor. Call get_guidance for scripting notes; " +
                    "executor tools need a running Elixir client that already has Synapse X attached.",
            };
        }

        private static JsonObject TextResult(string text, bool isError = false)
        {
            return new JsonObject
            {
                ["content"] = new JsonArray(new JsonObject { ["type"] = "text", ["text"] = text ?? "" }),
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
        {
            return new JsonObject
            {
                ["type"] = "number",
                ["description"] = "Optional Elixir client PID; defaults to the first running client.",
                ["minimum"] = 1,
            };
        }

        private static JsonObject AfterIdProperty()
        {
            return new JsonObject
            {
                ["type"] = "number",
                ["description"] = "Only return entries newer than this id.",
                ["minimum"] = 0,
            };
        }

        private static JsonObject ListTools()
        {
            var tools = new JsonArray
            {
                Tool("execute_script",
                    "Run Luau in the attached Elixir client and return the execution output.",
                    new JsonObject
                    {
                        ["code"] = Property("string", "Luau source to execute (at most 10 MiB)."),
                        ["pid"] = PidProperty(),
                    }, "code"),
                Tool("execute_file",
                    "Read a .lua or .luau file under the Synapse X workspace folder and run it in the attached client.",
                    new JsonObject
                    {
                        ["path"] = Property("string",
                            "File path relative to %LOCALAPPDATA%\\Synapse X\\workspace (absolute paths inside it are accepted)."),
                        ["pid"] = PidProperty(),
                    }, "path"),
                Tool("get_console_output",
                    "Read buffered Synapse X console output (script prints, warnings and errors).",
                    new JsonObject
                    {
                        ["pid"] = PidProperty(),
                        ["after_id"] = AfterIdProperty(),
                    }),
                Tool("get_script_errors",
                    "Read structured script errors (kind, source, message, traceback).",
                    new JsonObject
                    {
                        ["pid"] = PidProperty(),
                        ["after_id"] = AfterIdProperty(),
                    }),
                Tool("get_diagnostic",
                    "Return the executor's VM diagnostic report for an attached client.",
                    new JsonObject { ["pid"] = PidProperty() }),
                Tool("list_clients",
                    "List the Elixir game clients visible to Synapse X.",
                    new JsonObject()),
                Tool("get_client_info",
                    "Describe one Elixir client: PID, start time, working set, attachment state and backend status.",
                    new JsonObject { ["pid"] = PidProperty() }),
                Tool("list_scripts",
                    "List the scripts in %LOCALAPPDATA%\\Synapse X\\scripts with size and modification time.",
                    new JsonObject()),
                Tool("read_script",
                    "Read a script from %LOCALAPPDATA%\\Synapse X\\scripts.",
                    new JsonObject
                    {
                        ["name"] = Property("string", "Plain file name inside the scripts folder (.lua, .luau or .txt)."),
                    }, "name"),
                Tool("write_script",
                    "Create or overwrite a script in %LOCALAPPDATA%\\Synapse X\\scripts.",
                    new JsonObject
                    {
                        ["name"] = Property("string", "Plain file name inside the scripts folder (.lua, .luau or .txt)."),
                        ["code"] = Property("string", "Script text to write (at most 10 MiB)."),
                    }, "name", "code"),
                Tool("get_settings",
                    "Read saved Synapse X settings (the license key is never returned).",
                    new JsonObject()),
                Tool("set_setting",
                    "Change one saved Synapse X setting; the change applies on the next launch.",
                    new JsonObject
                    {
                        ["name"] = new JsonObject
                        {
                            ["type"] = "string",
                            ["description"] = "Setting to change.",
                            ["enum"] = new JsonArray(
                                JsonValue.Create("auto_inject"),
                                JsonValue.Create("clear_editor_prompt"),
                                JsonValue.Create("console_enabled"),
                                JsonValue.Create("mcp_enabled"),
                                JsonValue.Create("tab_closing_prompt"),
                                JsonValue.Create("theme"),
                                JsonValue.Create("top_most"),
                                JsonValue.Create("unlock_fps")),
                        },
                        ["value"] = new JsonObject
                        {
                            ["type"] = new JsonArray(JsonValue.Create("boolean"), JsonValue.Create("string")),
                            ["description"] = "Boolean for boolean settings, or the editor theme name for theme.",
                        },
                    }, "name", "value"),
                Tool("get_guidance",
                    "Return Synapse MCP usage guidance and executor API notes.",
                    new JsonObject()),
            };
            return new JsonObject { ["tools"] = tools };
        }

        private static JsonObject CallTool(JsonObject parameters)
        {
            JsonNode nameNode = parameters["name"];
            if (nameNode is not JsonValue nameValue || !nameValue.TryGetValue(out string name) ||
                string.IsNullOrWhiteSpace(name))
                throw new McpProtocolException(-32602, "tools/call requires a tool name.");
            JsonNode argumentsNode = parameters["arguments"];
            if (argumentsNode != null && argumentsNode is not JsonObject)
                throw new McpProtocolException(-32602, "tools/call arguments must be an object.");
            JsonObject arguments = argumentsNode as JsonObject ?? new JsonObject();
            try
            {
                return Dispatch(name, arguments);
            }
            catch (McpProtocolException) { throw; }
            catch (Exception exception)
            {
                // Tool failures are values, not protocol failures.
                return TextResult(name + " failed: " + exception.Message, isError: true);
            }
        }

        private static JsonObject Dispatch(string name, JsonObject arguments)
        {
            switch (name)
            {
                case "execute_script": return ExecuteScript(arguments);
                case "execute_file": return ExecuteFile(arguments);
                case "get_console_output": return GetConsoleOutput(arguments);
                case "get_script_errors": return GetScriptErrors(arguments);
                case "get_diagnostic": return GetDiagnostic(arguments);
                case "list_clients": return ListClients();
                case "get_client_info": return GetClientInfo(arguments);
                case "list_scripts": return ListScripts();
                case "read_script": return ReadScript(arguments);
                case "write_script": return WriteScript(arguments);
                case "get_settings": return GetSettings();
                case "set_setting": return SetSetting(arguments);
                case "get_guidance": return TextResult(Guidance);
                default: throw new McpProtocolException(-32602, "Unknown tool: " + name);
            }
        }

        private static JsonObject ExecuteScript(JsonObject arguments)
        {
            string code = RequireString(arguments, "code", MaxScriptBytes);
            if (code.Length == 0) throw new McpProtocolException(-32602, "code must not be empty.");
            int pid = ResolvePid(arguments);
            BackendExecutionResult result = Backend.ExecuteAsync(pid, code).GetAwaiter().GetResult();
            return ExecutionResult(result);
        }

        private static JsonObject ExecuteFile(JsonObject arguments)
        {
            string requested = RequireString(arguments, "path", MaxPathChars);
            string path = ResolveUnderRoot(UserDataPaths.Workspace, requested, ExecutableExtensions, mustExist: true);
            string source = ReadScriptText(path, out int length);
            if (source.Length == 0) throw new InvalidOperationException("Script file is empty: " + requested);
            int pid = ResolvePid(arguments);
            BackendExecutionResult result = Backend.ExecuteAsync(pid, source).GetAwaiter().GetResult();
            string label = "Ran " + RelativeTo(UserDataPaths.Workspace, path) + " (" + length +
                " bytes) on pid " + pid + ".";
            string body = result.Success
                ? (string.IsNullOrWhiteSpace(result.Output) ? "" : result.Output)
                : "Execution failed: " + (string.IsNullOrWhiteSpace(result.Output) ? result.Message : result.Output);
            return TextResult(body.Length == 0 ? label : label + "\n" + body, !result.Success);
        }

        private static JsonObject ExecutionResult(BackendExecutionResult result)
        {
            string text = result.Success
                ? (string.IsNullOrWhiteSpace(result.Output) ? "Executed." : result.Output)
                : "Execution failed: " + (string.IsNullOrWhiteSpace(result.Output) ? result.Message : result.Output);
            return TextResult(text, !result.Success);
        }

        private static JsonObject GetConsoleOutput(JsonObject arguments)
        {
            ulong afterId = ResolveAfterId(arguments);
            int pid = ResolvePid(arguments);
            IReadOnlyList<BackendConsoleMessage> messages =
                Backend.PollConsoleOutputAsync(pid, afterId).GetAwaiter().GetResult();
            if (messages.Count == 0) return TextResult("(no console output)");
            return TextResult(string.Join("\n", messages.Select(message =>
                $"[{message.Id}] {LevelName(message.Level)} {message.Text}")));
        }

        private static JsonObject GetScriptErrors(JsonObject arguments)
        {
            ulong afterId = ResolveAfterId(arguments);
            int pid = ResolvePid(arguments);
            IReadOnlyList<ScriptErrorInfo> errors =
                Backend.PollScriptErrorsAsync(pid, afterId).GetAwaiter().GetResult();
            if (errors.Count == 0) return TextResult("(no script errors)");
            return TextResult(string.Join("\n\n", errors.Select(error =>
                $"[{error.Id}] {ScriptErrorInfo.KindLabel(error.Kind)} ({error.Source})\n{error.Message}" +
                (string.IsNullOrWhiteSpace(error.Traceback) ? "" : "\n" + error.Traceback))));
        }

        private static JsonObject GetDiagnostic(JsonObject arguments)
        {
            int pid = ResolvePid(arguments);
            string diagnostic = Backend.DiagnosticAsync(pid).GetAwaiter().GetResult();
            return TextResult(diagnostic);
        }

        private static JsonObject ListClients()
        {
            IReadOnlyList<RuntimeProcess> runtimes = Backend.DiscoverRuntimes();
            if (runtimes.Count == 0) return TextResult("(no Elixir clients)");
            return TextResult(string.Join("\n", runtimes.Select(runtime =>
                $"pid {runtime.Pid} started {FormatTime(runtime.StartTimeUtc)} working set {runtime.WorkingSetBytes} bytes")));
        }

        private static JsonObject GetClientInfo(JsonObject arguments)
        {
            int? requested = OptionalPid(arguments);
            IReadOnlyList<RuntimeProcess> runtimes = Backend.DiscoverRuntimes();
            RuntimeProcess runtime;
            if (requested is int pid)
            {
                runtime = runtimes.FirstOrDefault(candidate => candidate.Pid == pid);
                if (runtime == null) throw new InvalidOperationException("Elixir client " + pid + " is not running.");
            }
            else
            {
                runtime = runtimes.FirstOrDefault();
                if (runtime == null) throw new InvalidOperationException("No Elixir game client is running.");
            }
            bool attached;
            try { attached = Backend.IsAttachedAsync(runtime.Pid).GetAwaiter().GetResult(); }
            catch (Exception exception) when (exception is IOException || exception is UnauthorizedAccessException ||
                                             exception is OperationCanceledException)
            { attached = false; }
            var lines = new List<string>
            {
                "pid: " + runtime.Pid,
                "started: " + FormatTime(runtime.StartTimeUtc),
                "working_set: " + runtime.WorkingSetBytes + " bytes (" +
                    (runtime.WorkingSetBytes / (1024.0 * 1024.0)).ToString("0.0", CultureInfo.InvariantCulture) + " MiB)",
                "attached: " + (attached ? "yes" : "no"),
            };
            BackendStatus status = Backend.GetStatuses().FirstOrDefault(candidate => candidate.Pid == runtime.Pid);
            if (status != null)
            {
                lines.Add("state: " + status.State);
                lines.Add("message: " + status.Message);
                lines.Add("changed: " + FormatTime(status.ChangedUtc));
            }
            return TextResult(string.Join("\n", lines));
        }

        private static JsonObject ListScripts()
        {
            string root = UserDataPaths.Scripts;
            Directory.CreateDirectory(root);
            FileInfo[] files = Directory.EnumerateFiles(root, "*", SearchOption.TopDirectoryOnly)
                .Select(path => new FileInfo(path))
                .Where(info => ScriptExtensions.Any(extension =>
                    info.Extension.Equals(extension, StringComparison.OrdinalIgnoreCase)))
                .Where(info => (info.Attributes & FileAttributes.ReparsePoint) == 0)
                .OrderBy(info => info.Name, StringComparer.OrdinalIgnoreCase)
                .ThenBy(info => info.Name, StringComparer.Ordinal)
                .ToArray();
            if (files.Length == 0) return TextResult("(no scripts in " + root + ")");
            bool truncated = files.Length > MaxScriptListEntries;
            IEnumerable<string> lines = files.Take(MaxScriptListEntries).Select(info =>
                info.Name + "\t" + info.Length + " bytes\t" + FormatTime(info.LastWriteTimeUtc));
            return TextResult(string.Join("\n", lines) +
                (truncated ? "\n(truncated at " + MaxScriptListEntries + " files)" : ""));
        }

        private static JsonObject ReadScript(JsonObject arguments)
        {
            string name = RequireScriptName(arguments, "name");
            string path = ResolveUnderRoot(UserDataPaths.Scripts, name, ScriptExtensions, mustExist: true);
            return TextResult(ReadScriptText(path, out _));
        }

        private static JsonObject WriteScript(JsonObject arguments)
        {
            string name = RequireScriptName(arguments, "name");
            string code = RequireString(arguments, "code", MaxScriptBytes);
            byte[] bytes = Utf8NoBom.GetBytes(code);
            if (bytes.Length > MaxScriptBytes)
                throw new McpProtocolException(-32602, "code exceeds the 10 MiB limit.");
            string path = ResolveUnderRoot(UserDataPaths.Scripts, name, ScriptExtensions, mustExist: false);
            Directory.CreateDirectory(Path.GetDirectoryName(path));
            string temporary = path + ".tmp-" + Guid.NewGuid().ToString("N");
            try
            {
                File.WriteAllBytes(temporary, bytes);
                File.Move(temporary, path, overwrite: true);
            }
            finally
            {
                try { if (File.Exists(temporary)) File.Delete(temporary); }
                catch (IOException) { }
                catch (UnauthorizedAccessException) { }
            }
            return TextResult("Wrote " + bytes.Length + " bytes to " + name + ".");
        }

        private static JsonObject GetSettings()
        {
            LoadSettings();
            var lines = new List<string>
            {
                "auto_inject: " + BoolText(GlobalVariables.AutoInject),
                "top_most: " + BoolText(GlobalVariables.TopMostGlobal),
                "console_enabled: " + BoolText(GlobalVariables.ConsoleEnabled),
                "mcp_enabled: " + BoolText(GlobalVariables.McpEnabled),
                "theme: " + (GlobalVariables.CurrentEditorTheme ?? ""),
                "unlock_fps: " + BoolText(GlobalVariables.UnlockFPS),
                "tab_closing_prompt: " + BoolText(GlobalVariables.TabClosingPrompt),
                "clear_editor_prompt: " + BoolText(GlobalVariables.ClearEditorPrompt),
                "settings_file: " + UserDataPaths.Settings,
            };
            return TextResult(string.Join("\n", lines));
        }

        private static JsonObject SetSetting(JsonObject arguments)
        {
            string name = RequireString(arguments, "name", MaxSettingNameChars).Trim().ToLowerInvariant();
            if (Array.IndexOf(SettingNames, name) < 0)
                throw new McpProtocolException(-32602, "Unknown setting: " + name +
                    ". Expected one of: " + string.Join(", ", SettingNames) + ".");
            JsonNode value = arguments["value"];
            if (value == null) throw new McpProtocolException(-32602, "value is required.");
            LoadSettings();
            string display;
            switch (name)
            {
                case "auto_inject":
                {
                    bool enabled = RequireBooleanValue(value, name);
                    GlobalVariables.AutoInject = enabled;
                    display = BoolText(enabled);
                    break;
                }
                case "top_most":
                {
                    bool enabled = RequireBooleanValue(value, name);
                    GlobalVariables.TopMostGlobal = enabled;
                    display = BoolText(enabled);
                    break;
                }
                case "console_enabled":
                {
                    bool enabled = RequireBooleanValue(value, name);
                    GlobalVariables.ConsoleEnabled = enabled;
                    display = BoolText(enabled);
                    break;
                }
                case "mcp_enabled":
                {
                    bool enabled = RequireBooleanValue(value, name);
                    GlobalVariables.McpEnabled = enabled;
                    display = BoolText(enabled);
                    break;
                }
                case "unlock_fps":
                {
                    bool enabled = RequireBooleanValue(value, name);
                    GlobalVariables.UnlockFPS = enabled;
                    display = BoolText(enabled);
                    break;
                }
                case "tab_closing_prompt":
                {
                    bool enabled = RequireBooleanValue(value, name);
                    GlobalVariables.TabClosingPrompt = enabled;
                    display = BoolText(enabled);
                    break;
                }
                case "clear_editor_prompt":
                {
                    bool enabled = RequireBooleanValue(value, name);
                    GlobalVariables.ClearEditorPrompt = enabled;
                    display = BoolText(enabled);
                    break;
                }
                case "theme":
                {
                    string theme = RequireStringValue(value, name);
                    if (theme.Length == 0 || theme.Length > MaxThemeChars ||
                        theme.Any(character => !char.IsLetterOrDigit(character) &&
                                               character != '_' && character != '-' && character != ' '))
                        throw new McpProtocolException(-32602, "theme must be 1-" + MaxThemeChars +
                            " characters of letters, digits, spaces, '-' or '_'.");
                    GlobalVariables.CurrentEditorTheme = theme;
                    display = theme;
                    break;
                }
                default:
                    throw new McpProtocolException(-32602, "Unknown setting: " + name + ".");
            }
            SaveSettings();
            return TextResult(name + " = " + display + ".\nSaved to " + UserDataPaths.Settings +
                ". The running UI keeps its own in-memory copy and may overwrite this file when it saves; " +
                "changes apply on the next launch.");
        }

        private static string RequireString(JsonObject arguments, string name, int maxChars)
        {
            JsonNode node = arguments[name];
            if (node is not JsonValue value || !value.TryGetValue(out string text))
                throw new McpProtocolException(-32602, name + " must be a string.");
            if (text.Length > maxChars)
                throw new McpProtocolException(-32602, name + " exceeds " + maxChars + " characters.");
            return text;
        }

        private static bool RequireBooleanValue(JsonNode node, string name)
        {
            if (node is not JsonValue value || !value.TryGetValue(out bool parsed))
                throw new McpProtocolException(-32602, name + " expects a boolean value.");
            return parsed;
        }

        private static string RequireStringValue(JsonNode node, string name)
        {
            if (node is not JsonValue value || !value.TryGetValue(out string parsed))
                throw new McpProtocolException(-32602, name + " expects a string value.");
            return parsed;
        }

        private static int? OptionalPid(JsonObject arguments)
        {
            JsonNode node = arguments["pid"];
            if (node == null) return null;
            if (node is not JsonValue value || !value.TryGetValue(out double parsed) ||
                Math.Truncate(parsed) != parsed || parsed < 1 || parsed > int.MaxValue)
                throw new McpProtocolException(-32602, "pid must be a positive integer.");
            return (int)parsed;
        }

        private static int ResolvePid(JsonObject arguments)
        {
            if (OptionalPid(arguments) is int pid) return pid;
            RuntimeProcess runtime = Backend.DiscoverRuntimes().FirstOrDefault();
            if (runtime == null) throw new InvalidOperationException("No Elixir game client is running.");
            return runtime.Pid;
        }

        private static ulong ResolveAfterId(JsonObject arguments)
        {
            JsonNode node = arguments["after_id"];
            if (node == null) return 0UL;
            if (node is not JsonValue value || !value.TryGetValue(out double parsed) ||
                Math.Truncate(parsed) != parsed || parsed < 0 || parsed > ulong.MaxValue)
                throw new McpProtocolException(-32602, "after_id must be a non-negative integer.");
            return (ulong)parsed;
        }

        private static string RequireScriptName(JsonObject arguments, string argument)
        {
            string name = RequireString(arguments, argument, MaxScriptNameChars).Trim();
            if (name.Length == 0 || name != Path.GetFileName(name))
                throw new McpProtocolException(-32602, argument + " must be a plain file name in the scripts folder.");
            if (name.IndexOfAny(Path.GetInvalidFileNameChars()) >= 0 || IsReservedName(name))
                throw new McpProtocolException(-32602, argument + " contains an invalid file name.");
            if (!ScriptExtensions.Any(extension => name.EndsWith(extension, StringComparison.OrdinalIgnoreCase)))
                throw new McpProtocolException(-32602, argument + " must end with " +
                    string.Join(", ", ScriptExtensions) + ".");
            return name;
        }

        // Resolves a client-supplied path, refusing anything that leaves the
        // root, uses a disallowed extension, or passes through a link/reparse
        // point. Both relative paths and absolute paths under the root work.
        private static string ResolveUnderRoot(string root, string requested, string[] extensions, bool mustExist)
        {
            if (string.IsNullOrWhiteSpace(requested))
                throw new McpProtocolException(-32602, "path must not be empty.");
            if (requested.Length > MaxPathChars)
                throw new McpProtocolException(-32602, "path exceeds " + MaxPathChars + " characters.");
            if (requested.IndexOf('\0') >= 0)
                throw new McpProtocolException(-32602, "path contains an invalid character.");
            string rootFull;
            string candidate;
            try
            {
                rootFull = Path.GetFullPath(root)
                    .TrimEnd(Path.DirectorySeparatorChar, Path.AltDirectorySeparatorChar);
                candidate = Path.GetFullPath(Path.IsPathRooted(requested)
                    ? requested
                    : Path.Combine(rootFull, requested));
            }
            catch (Exception exception) when (exception is ArgumentException || exception is NotSupportedException ||
                                              exception is PathTooLongException)
            { throw new McpProtocolException(-32602, "path is not valid."); }
            string prefix = rootFull + Path.DirectorySeparatorChar;
            if (!candidate.StartsWith(prefix, StringComparison.OrdinalIgnoreCase))
                throw new McpProtocolException(-32602, "path must stay inside " + rootFull + ".");
            if (extensions != null)
            {
                string extension = Path.GetExtension(candidate);
                if (!extensions.Any(supported => extension.Equals(supported, StringComparison.OrdinalIgnoreCase)))
                    throw new McpProtocolException(-32602, "file must end with " +
                        string.Join(", ", extensions) + ".");
            }
            string relative = candidate.Substring(prefix.Length);
            string current = rootFull;
            foreach (string segment in relative.Split(Path.DirectorySeparatorChar))
            {
                if (segment.Length == 0 || segment == "." || segment == ".." ||
                    segment.IndexOfAny(Path.GetInvalidFileNameChars()) >= 0 || IsReservedName(segment))
                    throw new McpProtocolException(-32602, "path contains an invalid name.");
                current = Path.Combine(current, segment);
                FileAttributes attributes;
                try { attributes = File.GetAttributes(current); }
                catch (FileNotFoundException) { break; }
                catch (DirectoryNotFoundException) { break; }
                if ((attributes & FileAttributes.ReparsePoint) != 0)
                    throw new McpProtocolException(-32602, "path must not contain links.");
            }
            if (mustExist && !File.Exists(candidate))
                throw new McpProtocolException(-32602, "File not found: " + relative + ".");
            return candidate;
        }

        private static bool IsReservedName(string segment)
        {
            int dot = segment.IndexOf('.');
            string stem = (dot < 0 ? segment : segment.Substring(0, dot))
                .TrimEnd(' ').ToUpperInvariant();
            switch (stem)
            {
                case "CON": case "PRN": case "AUX": case "NUL": return true;
            }
            return stem.Length == 4 &&
                (stem.StartsWith("COM", StringComparison.Ordinal) || stem.StartsWith("LPT", StringComparison.Ordinal)) &&
                stem[3] >= '1' && stem[3] <= '9';
        }

        private static string ReadScriptText(string path, out int length)
        {
            using var stream = new FileStream(path, FileMode.Open, FileAccess.Read, FileShare.Read);
            long fileLength = stream.Length;
            if (fileLength > MaxScriptBytes)
                throw new McpProtocolException(-32602, "Script file exceeds the 10 MiB limit.");
            var bytes = new byte[(int)fileLength];
            var read = 0;
            while (read < bytes.Length)
            {
                int count = stream.Read(bytes, read, bytes.Length - read);
                if (count <= 0) throw new IOException("Script file changed while reading: " + Path.GetFileName(path));
                read += count;
            }
            length = read;
            string text;
            try { text = StrictUtf8.GetString(bytes); }
            catch (DecoderFallbackException)
            { throw new InvalidOperationException("Script file is not valid UTF-8: " + Path.GetFileName(path)); }
            return text.Length > 0 && text[0] == '\uFEFF' ? text.Substring(1) : text;
        }

        private static string RelativeTo(string root, string path)
        {
            string rootFull = Path.GetFullPath(root)
                .TrimEnd(Path.DirectorySeparatorChar, Path.AltDirectorySeparatorChar) + Path.DirectorySeparatorChar;
            return path.StartsWith(rootFull, StringComparison.OrdinalIgnoreCase)
                ? path.Substring(rootFull.Length)
                : Path.GetFileName(path);
        }

        private static void LoadSettings()
        {
            try { GlobalVariables.LoadSettingsAsync().GetAwaiter().GetResult(); }
            catch (IOException exception)
            { throw new InvalidOperationException("Could not read settings: " + exception.Message, exception); }
            catch (UnauthorizedAccessException exception)
            { throw new InvalidOperationException("Could not read settings: " + exception.Message, exception); }
        }

        private static void SaveSettings()
        {
            try { GlobalVariables.SaveSettingsAsync().GetAwaiter().GetResult(); }
            catch (IOException exception)
            { throw new InvalidOperationException("Could not save settings: " + exception.Message, exception); }
            catch (UnauthorizedAccessException exception)
            { throw new InvalidOperationException("Could not save settings: " + exception.Message, exception); }
        }

        private static string BoolText(bool value) => value ? "true" : "false";

        private static string FormatTime(DateTime value) =>
            value.ToString("u", CultureInfo.InvariantCulture);

        private static string LevelName(byte level)
        {
            return level == 1 ? "warn" : level == 2 ? "error" : "info";
        }

        private const string Guidance = @"# Synapse MCP guidance

Synapse MCP exposes the Synapse X executor (Elixir x86-64 client), the
workspace and scripts folders, and the saved settings to an MCP client.

## Executor tools
- execute_script: runs Luau with the executor's globals (game, task, syn.*, getgenv,
  hookfunction, getconnections, request, ...). Prefer yielding-aware code: top-level
  scripts run on a yieldable thread, so task.wait and WaitForChild work.
- execute_file: reads a .lua/.luau file under %LOCALAPPDATA%\Synapse X\workspace and
  runs it, so larger scripts never have to be pasted through JSON.
- get_console_output / get_script_errors: poll after_id to follow new entries.
- get_diagnostic: VM attachment details for a client.
- list_clients / get_client_info: running Elixir clients with PID, start time,
  working set and attachment state.

## Files and settings
- list_scripts / read_script / write_script work on the flat scripts folder
  (%LOCALAPPDATA%\Synapse X\scripts); names are single file names ending in
  .lua, .luau or .txt.
- get_settings / set_setting read and write settings.txt (auto inject, top most,
  console enabled, MCP enabled, editor theme, FPS unlock, prompts). Changes apply
  on the next launch; a running UI may overwrite the file when it saves. The
  license key is never returned.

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
