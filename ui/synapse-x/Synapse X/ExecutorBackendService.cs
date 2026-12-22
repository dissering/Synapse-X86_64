using System;
using System.Buffers.Binary;
using System.Collections.Concurrent;
using System.Collections.Generic;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.IO.Pipes;
using System.Linq;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;
using System.Threading.Tasks;

namespace Synapse_X
{
    public enum BackendState { Detected, Injecting, Attached, Failed }

    public sealed class RuntimeProcess
    {
        public int Pid { get; internal set; }
        public DateTime StartTimeUtc { get; internal set; }
        public long WorkingSetBytes { get; internal set; }
    }

    public sealed class BackendStatus
    {
        public int Pid { get; internal set; }
        public DateTime StartTimeUtc { get; internal set; }
        public BackendState State { get; internal set; }
        public string Message { get; internal set; } = "";
        public DateTime ChangedUtc { get; internal set; }
    }

    public sealed class BackendStatusEventArgs : EventArgs
    {
        public BackendStatusEventArgs(BackendStatus status) { Status = status; }
        public BackendStatus Status { get; }
    }

    public class BackendResult
    {
        public int Pid { get; internal set; }
        public bool Success { get; internal set; }
        public string Message { get; internal set; } = "";
    }

    public sealed class BackendExecutionResult : BackendResult
    {
        public string Output { get; internal set; } = "";
    }

    public sealed class BackendConsoleMessage
    {
        public int Pid { get; internal set; }
        public ulong Id { get; internal set; }
        public byte Level { get; internal set; }
        public string Text { get; internal set; } = "";
    }

                                                                             
                                                                      
    public sealed class ExecutorBackendService : IAsyncDisposable
    {
        private const int MaxScriptBytes = 10 * 1024 * 1024;
        private const int MaxAutoExecFiles = 128;
        private const long MaxAutoExecBytes = 16L * 1024 * 1024;
        private const int MaxReplyBytes = 1024 * 1024;
        private const string GameWindowClass = "ElixirGameWindow";
        private const string LauncherWindowClass = "ElixirLauncherWindow";
        private const string RestartGameMessage = "Fully close and reopen the game to load the updated executor. " +
            "Reopening Synapse X alone cannot replace the DLL already loaded by the game.";
        private const string PendingGameMaskMessage =
            "bootstrap 0: no two live game Protos share the normal capability mask";
        private const string PendingScriptJobMessage = "matching script job not found";
        private static readonly UTF8Encoding StrictUtf8 = new UTF8Encoding(false, true);
        private readonly string pipeTag;
        private readonly ConcurrentDictionary<int, string> attachedPipeTags = new ConcurrentDictionary<int, string>();
        private readonly ConcurrentDictionary<int, BackendStatus> statuses = new ConcurrentDictionary<int, BackendStatus>();
        private readonly ConcurrentDictionary<int, SemaphoreSlim> injectionLocks = new ConcurrentDictionary<int, SemaphoreSlim>();
        private readonly ConcurrentDictionary<int, SemaphoreSlim> preparationLocks = new ConcurrentDictionary<int, SemaphoreSlim>();
        private readonly ConcurrentDictionary<int, SemaphoreSlim> executionLocks = new ConcurrentDictionary<int, SemaphoreSlim>();
        private readonly ConcurrentDictionary<int, (DateTime Start, string Tag, ulong Session)> preparedRuntimes =
            new ConcurrentDictionary<int, (DateTime Start, string Tag, ulong Session)>();
        private readonly ConcurrentDictionary<int, DateTime> missingPipeSince = new ConcurrentDictionary<int, DateTime>();
        private readonly ConcurrentDictionary<int, DateTime> lastSessionProbe = new ConcurrentDictionary<int, DateTime>();
        private readonly object autoLock = new object();
        private readonly object autoExecLock = new object();
        private readonly Dictionary<int, (DateTime Start, string Tag, ulong Session)> autoExecScheduled =
            new Dictionary<int, (DateTime Start, string Tag, ulong Session)>();
        private readonly List<Task> autoExecTasks = new List<Task>();
        private readonly CancellationTokenSource autoExecCancellation = new CancellationTokenSource();
        private bool autoExecDisposed;
        private CancellationTokenSource autoCancellation;
        private Task autoTask;

        public event EventHandler<BackendStatusEventArgs> StatusChanged;
        public TimeSpan InjectionTimeout { get; set; } = TimeSpan.FromSeconds(45);
        public TimeSpan ExecutionTimeout { get; set; } = Timeout.InfiniteTimeSpan;
        public TimeSpan TeleportRecoveryTimeout { get; set; } = TimeSpan.FromSeconds(30);
        public TimeSpan AutoInjectInterval { get; set; } = TimeSpan.FromSeconds(1);

        public ExecutorBackendService(string injectorPath, string dllPath, string pipeTag = "cpp")
            : this(pipeTag) { }

        private ExecutorBackendService(string pipeTag)
        {
            if (string.IsNullOrWhiteSpace(pipeTag) || pipeTag.Any(c => !char.IsLetterOrDigit(c) && c != '_'))
                throw new ArgumentException("Pipe tag must contain only letters, digits, or underscores", nameof(pipeTag));
            if (!BundledPayloads.HasExecutor)
                throw new FileNotFoundException("Bundled executor DLL is missing from this Synapse X build.");
            this.pipeTag = pipeTag;
        }

        public static ExecutorBackendService CreateDefault()
        {
            return new ExecutorBackendService("cpp");
        }

        private static bool HasPayloadHash(string tag) =>
            tag.Length == 20 && tag.StartsWith("cpp_", StringComparison.Ordinal) &&
            tag.Substring(4).All(Uri.IsHexDigit);

        private static string ExpectedPayloadTag() => BundledPayloads.ExecutorHashTag;

        private static bool IsSessionTransitionMessage(string message)
        {
            if (string.IsNullOrWhiteSpace(message)) return false;
            foreach (var marker in new[]
            {
                "changing servers",
                "still loading",
                "guest VM not attached",
                "guest session",
                "DataModel",
                "ScriptContext",
                "session changed",
                "matching script job",
                "VM scheduler",
                "environment prelude failed",
                "environment stage",
                "executor environment changed",
                "guest image",
                "no x86_64 ELF",
                "VisualEngine",
                "not attached",
            })
            {
                if (message.IndexOf(marker, StringComparison.OrdinalIgnoreCase) >= 0) return true;
            }
            return false;
        }

        private static bool IsProcessAlive(int pid)
        {
            try { using var process = Process.GetProcessById(pid); return !process.HasExited; }
            catch (ArgumentException) { return false; }
            catch (InvalidOperationException) { return false; }
            catch (System.ComponentModel.Win32Exception) { return false; }
        }

        public IReadOnlyList<RuntimeProcess> DiscoverRuntimes()
        {
            var windows = WindowClassesByPid();
            var found = new List<RuntimeProcess>();
            var candidates = Process.GetProcessesByName("ElixirGameClient")
                .Concat(Process.GetProcessesByName("Elixir"))
                .Concat(Process.GetProcessesByName("elixir-runtime"));
            foreach (var process in candidates)
            {
                using (process)
                {
                    try
                    {
                        if (process.HasExited || !windows.TryGetValue(process.Id, out var classes) ||
                            !classes.Contains(GameWindowClass) || classes.Contains(LauncherWindowClass)) continue;
                        found.Add(new RuntimeProcess
                        {
                            Pid = process.Id,
                            StartTimeUtc = process.StartTime.ToUniversalTime(),
                            WorkingSetBytes = process.WorkingSet64
                        });
                    }
                    catch (InvalidOperationException) { }
                    catch (System.ComponentModel.Win32Exception) { }
                }
            }
            return found.OrderBy(process => process.Pid).ToArray();
        }

        public IReadOnlyList<BackendStatus> GetStatuses() => statuses.Values.OrderBy(status => status.Pid).ToArray();

        public async Task<bool> IsAttachedAsync(int pid, CancellationToken cancellationToken = default)
        {
            cancellationToken.ThrowIfCancellationRequested();
            var tried = new HashSet<string>(StringComparer.Ordinal);
            if (attachedPipeTags.TryGetValue(pid, out var attachedTag) && tried.Add(attachedTag) &&
                await ProbePipeAsync(pid, attachedTag, 750, cancellationToken).ConfigureAwait(false)) return true;
                                                                                
                                                                                
                                                                             
            string[] endpoints;
            try { endpoints = Directory.GetFiles(@"\\.\pipe\"); }
            catch (Exception ex) when (ex is IOException || ex is UnauthorizedAccessException)
            {
                                                                              
                                                                             
                if (!tried.Add(pipeTag)) return false;
                if (!await ProbePipeAsync(pid, pipeTag, 750, cancellationToken).ConfigureAwait(false)) return false;
                attachedPipeTags[pid] = pipeTag;
                return true;
            }
            foreach (var tag in PipeTagsForPid(endpoints, pid, pipeTag))
            {
                if (!tried.Add(tag)) continue;
                if (!await ProbePipeAsync(pid, tag, 150, cancellationToken).ConfigureAwait(false)) continue;
                attachedPipeTags[pid] = tag;
                return true;
            }
            return false;
        }

        internal static string[] PipeTagsForPid(IEnumerable<string> endpoints, int pid, string preferredTag)
        {
            const string prefix = "elixir_lua_";
            var suffix = "_" + pid;
            return endpoints.Select(Path.GetFileName)
                .Where(name => name.StartsWith(prefix, StringComparison.Ordinal) &&
                               name.EndsWith(suffix, StringComparison.Ordinal) &&
                               name.Length > prefix.Length + suffix.Length)
                .Select(name => name.Substring(prefix.Length, name.Length - prefix.Length - suffix.Length))
                .Where(tag => tag == preferredTag || tag == "cpp" || HasPayloadHash(tag))
                .Distinct(StringComparer.Ordinal)
                .OrderBy(tag => tag == preferredTag ? 0 : 1)
                .ThenBy(tag => tag, StringComparer.Ordinal)
                .Take(16).ToArray();
        }

        private static DateTime ProcessStartTime(int pid)
        {
            try { using var process = Process.GetProcessById(pid); return process.StartTime.ToUniversalTime(); }
            catch (ArgumentException) { return DateTime.MinValue; }
            catch (InvalidOperationException) { return DateTime.MinValue; }
            catch (System.ComponentModel.Win32Exception) { return DateTime.MinValue; }
        }

        public async Task<BackendResult> PrepareAsync(int pid, CancellationToken cancellationToken = default)
        {
            var gate = preparationLocks.GetOrAdd(pid, _ => new SemaphoreSlim(1, 1));
            await gate.WaitAsync(cancellationToken).ConfigureAwait(false);
            try
            {
                var identity = (ProcessStartTime(pid), attachedPipeTags.TryGetValue(pid, out var tag) ? tag : pipeTag);
                                                                           
                                                                              
                                                                                  
                if (HasPayloadHash(identity.Item2) &&
                    !string.Equals(identity.Item2, ExpectedPayloadTag(), StringComparison.OrdinalIgnoreCase))
                {
                    preparedRuntimes.TryRemove(pid, out _);
                    return new BackendResult { Pid = pid, Message = RestartGameMessage };
                }
                var knownPayload = preparedRuntimes.TryGetValue(pid, out var prepared) &&
                    prepared.Start == identity.Item1 && prepared.Tag == identity.Item2;
                using var timeout = CancellationTokenSource.CreateLinkedTokenSource(cancellationToken);
                timeout.CancelAfter(ExecutionTimeout);
                if (!knownPayload)
                {
                    using var versionPipe = await OpenPipeAsync(pid, identity.Item2, 1500, timeout.Token).ConfigureAwait(false);
                    await versionPipe.WriteAsync(new byte[] { (byte)'V' }, timeout.Token).ConfigureAwait(false);
                    var version = new byte[1];
                    await ReadExactlyAsync(versionPipe, version, timeout.Token).ConfigureAwait(false);
                    if (version[0] != (byte)'3')
                        return new BackendResult { Pid = pid,
                            Message = "Restart the game to load the updated executor DLL." };
                }
                var session = await QuerySessionAsync(pid, identity.Item2, timeout.Token).ConfigureAwait(false);
                if (session == 0)
                {
                    preparedRuntimes.TryRemove(pid, out _);
                    return new BackendResult { Pid = pid, Message = "The game is changing servers or still loading. Try again when the new session is ready." };
                }
                if (knownPayload && prepared.Session == session)
                {
                    ScheduleAutoExec(pid, identity.Item1, identity.Item2, session);
                    return new BackendResult { Pid = pid, Success = true, Message = "Executor ready." };
                }
                preparedRuntimes.TryRemove(pid, out _);
                var witnessWait = Stopwatch.StartNew();
                var triedScriptJobProbe = false;
                while (true)
                {
                    using var pipe = await OpenPipeAsync(pid, identity.Item2, 1500, timeout.Token).ConfigureAwait(false);
                    await pipe.WriteAsync(new byte[] { (byte)'W' }, timeout.Token).ConfigureAwait(false);
                    var status = new byte[1];
                    await ReadExactlyAsync(pipe, status, timeout.Token).ConfigureAwait(false);
                    if (status[0] != (byte)'0' && status[0] != (byte)'1')
                        throw new IOException("The executor returned an invalid initialization status.");
                    var message = await ReadBlobAsync(pipe, timeout.Token).ConfigureAwait(false);
                                                                                  
                                                     
                    pipe.Dispose();
                    if (status[0] == (byte)'1')
                    {
                        var current = await QuerySessionAsync(pid, identity.Item2, timeout.Token).ConfigureAwait(false);
                        if (current == 0 || current != session)
                            return new BackendResult { Pid = pid, Message = "The game session changed during initialization. Try again when the new session is ready." };
                        preparedRuntimes[pid] = (identity.Item1, identity.Item2, session);
                        ScheduleAutoExec(pid, identity.Item1, identity.Item2, session);
                        return new BackendResult { Pid = pid, Success = true,
                            Message = string.IsNullOrWhiteSpace(message) ? "Executor initialization failed." : message };
                    }
                    if (!triedScriptJobProbe &&
                        string.Equals(message, PendingScriptJobMessage, StringComparison.Ordinal) &&
                        witnessWait.Elapsed < TimeSpan.FromSeconds(15))
                    {
                        triedScriptJobProbe = true;
                                                                               
                                                                              
                                                                            
                        var probe = await QueueSourceAsync(pid, identity.Item2,
                            StrictUtf8.GetBytes("return true"), timeout.Token, session).ConfigureAwait(false);
                        if (probe.Success)
                        {
                            var current = await QuerySessionAsync(pid, identity.Item2, timeout.Token)
                                .ConfigureAwait(false);
                            if (current == 0 || current != session || ProcessStartTime(pid) != identity.Item1)
                                return new BackendResult { Pid = pid,
                                    Message = "The game session changed during initialization. Try again when the new session is ready." };
                            preparedRuntimes[pid] = (identity.Item1, identity.Item2, session);
                            ScheduleAutoExec(pid, identity.Item1, identity.Item2, session);
                            return new BackendResult { Pid = pid, Success = true, Message = "Executor ready." };
                        }
                    }
                    if ((!string.Equals(message, PendingGameMaskMessage, StringComparison.Ordinal) &&
                         !string.Equals(message, PendingScriptJobMessage, StringComparison.Ordinal)) ||
                        witnessWait.Elapsed >= TimeSpan.FromSeconds(15))
                        return new BackendResult { Pid = pid, Message = string.IsNullOrWhiteSpace(message)
                            ? "Executor initialization failed." : message };
                    await Task.Delay(500, timeout.Token).ConfigureAwait(false);
                    if (ProcessStartTime(pid) != identity.Item1 ||
                        await QuerySessionAsync(pid, identity.Item2, timeout.Token).ConfigureAwait(false) != session)
                        return new BackendResult { Pid = pid,
                            Message = "The game session changed during initialization. Try again when the new session is ready." };
                }
            }
            catch (OperationCanceledException) when (cancellationToken.IsCancellationRequested)
            { preparedRuntimes.TryRemove(pid, out _); throw; }
            catch (OperationCanceledException)
            { preparedRuntimes.TryRemove(pid, out _); return new BackendResult { Pid = pid, Message = "Executor initialization timed out." }; }
            catch (Exception ex) when (ex is IOException || ex is TimeoutException ||
                                       ex is UnauthorizedAccessException || ex is DecoderFallbackException)
            { preparedRuntimes.TryRemove(pid, out _); return new BackendResult { Pid = pid, Message = "Executor initialization failed: " + ex.Message }; }
            finally { gate.Release(); }
        }

        private async Task<ulong> QuerySessionAsync(int pid, string tag, CancellationToken token)
        {
            using var pipe = await OpenPipeAsync(pid, tag, 1500, token).ConfigureAwait(false);
            await pipe.WriteAsync(new byte[] { (byte)'I' }, token).ConfigureAwait(false);
            var fields = (await ReadBlobAsync(pipe, token).ConfigureAwait(false)).Split('\t');
            return fields.Length == 3 && ulong.TryParse(fields[2], NumberStyles.None,
                CultureInfo.InvariantCulture, out var session) ? session : 0;
        }

        private async Task<bool> ProbePipeAsync(int pid, string tag, int milliseconds, CancellationToken token)
        {
            try
            {
                using var timeout = CancellationTokenSource.CreateLinkedTokenSource(token);
                timeout.CancelAfter(milliseconds);
                using var pipe = await OpenPipeAsync(pid, tag, milliseconds, timeout.Token).ConfigureAwait(false);
                await pipe.WriteAsync(new byte[] { (byte)'P' }, timeout.Token).ConfigureAwait(false);
                var answer = new byte[1];
                await ReadExactlyAsync(pipe, answer, timeout.Token).ConfigureAwait(false);
                return answer[0] == (byte)'1';
            }
            catch (OperationCanceledException) when (token.IsCancellationRequested) { throw; }
            catch (Exception ex) when (ex is IOException || ex is TimeoutException ||
                                       ex is UnauthorizedAccessException || ex is OperationCanceledException)
            { return false; }
        }

        public async Task<BackendResult> InjectAsync(int pid, CancellationToken cancellationToken = default)
        {
            var gate = injectionLocks.GetOrAdd(pid, _ => new SemaphoreSlim(1, 1));
            await gate.WaitAsync(cancellationToken).ConfigureAwait(false);
            var runtimeStart = DateTime.MinValue;
            try
            {
                var runtime = DiscoverRuntimes().FirstOrDefault(process => process.Pid == pid);
                if (runtime == null) return Fail(pid, DateTime.MinValue, "The selected Synapse X game runtime is no longer running.");
                runtimeStart = runtime.StartTimeUtc;
                if (await IsAttachedAsync(pid, cancellationToken).ConfigureAwait(false))
                {
                    var preparation = await PrepareAsync(pid, cancellationToken).ConfigureAwait(false);
                    if (!preparation.Success) return Fail(pid, runtime.StartTimeUtc, preparation.Message);
                    missingPipeSince.TryRemove(pid, out _);
                    SetStatus(pid, runtime.StartTimeUtc, BackendState.Attached, "Executor already attached.");
                    return new BackendResult { Pid = pid, Success = true, Message = "Executor already attached." };
                }
                SetStatus(pid, runtime.StartTimeUtc, BackendState.Injecting, "Injecting embedded executor...");
                using var timeout = CancellationTokenSource.CreateLinkedTokenSource(cancellationToken);
                timeout.CancelAfter(InjectionTimeout);
                try
                {
                    var inject = Task.Run(() => EmbeddedInjector.Inject(pid, BundledPayloads.ExecutorBytes));
                    await inject.WaitAsync(timeout.Token).ConfigureAwait(false);
                }
                catch (OperationCanceledException)
                {
                    if (cancellationToken.IsCancellationRequested)
                    {
                        SetStatus(pid, runtime.StartTimeUtc, BackendState.Detected, "Injection canceled.");
                        throw;
                    }
                    return Fail(pid, runtime.StartTimeUtc, "Injection timed out.");
                }
                catch (Exception ex)
                {
                    return Fail(pid, runtime.StartTimeUtc, "Injection failed: " + ex.Message);
                }
                if (!await WaitForAttachmentAsync(pid, pipeTag, cancellationToken).ConfigureAwait(false))
                    return Fail(pid, runtime.StartTimeUtc,
                        "The embedded executor was mapped, but its control pipe did not respond.");
                attachedPipeTags[pid] = pipeTag;
                var initialized = await PrepareAsync(pid, cancellationToken).ConfigureAwait(false);
                if (!initialized.Success) return Fail(pid, runtime.StartTimeUtc, initialized.Message);
                SetStatus(pid, runtime.StartTimeUtc, BackendState.Attached, "Executor attached.");
                missingPipeSince.TryRemove(pid, out _);
                return new BackendResult { Pid = pid, Success = true, Message = "Executor attached." };
            }
            catch (OperationCanceledException) when (cancellationToken.IsCancellationRequested) { throw; }
            catch (Exception ex)
            {
                return Fail(pid, runtimeStart, "Injection failed: " + ex.Message);
            }
            finally { gate.Release(); }
        }

        public async Task<BackendExecutionResult> ExecuteAsync(int pid, string source,
            CancellationToken cancellationToken = default)
        {
            if (source == null) return new BackendExecutionResult { Pid = pid, Message = "Script is null." };
            byte[] payload;
            try { payload = StrictUtf8.GetBytes(source); }
            catch (EncoderFallbackException) { return new BackendExecutionResult { Pid = pid, Message = "Script is not valid UTF-8." }; }
            if (payload.Length == 0 || payload.Length > MaxScriptBytes)
                return new BackendExecutionResult { Pid = pid, Message = "Script must be between 1 byte and 10 MiB." };
            var recovery = Stopwatch.StartNew();
            try
            {
                using var timeout = CancellationTokenSource.CreateLinkedTokenSource(cancellationToken);
                timeout.CancelAfter(ExecutionTimeout);
                while (true)
                {
                    timeout.Token.ThrowIfCancellationRequested();
                    BackendResult preparation;
                    try { preparation = await PrepareAsync(pid, timeout.Token).ConfigureAwait(false); }
                    catch (Exception ex) when (IsTransientPipeException(ex) &&
                        recovery.Elapsed < TeleportRecoveryTimeout && IsProcessAlive(pid))
                    {
                        await Task.Delay(250, timeout.Token).ConfigureAwait(false);
                        continue;
                    }
                    if (!preparation.Success)
                    {
                        if (IsSessionTransitionMessage(preparation.Message) &&
                            recovery.Elapsed < TeleportRecoveryTimeout && IsProcessAlive(pid))
                        {
                            await Task.Delay(250, timeout.Token).ConfigureAwait(false);
                            continue;
                        }
                        return new BackendExecutionResult { Pid = pid, Message = preparation.Message };
                    }
                    var tag = preparedRuntimes.TryGetValue(pid, out var prepared)
                        ? prepared.Tag
                        : (attachedPipeTags.TryGetValue(pid, out var attached) ? attached : pipeTag);
                    try
                    {
                        var result = await QueueSourceAsync(pid, tag, payload, timeout.Token).ConfigureAwait(false);
                        if (!result.Success && IsSessionTransitionMessage(result.Output) &&
                            recovery.Elapsed < TeleportRecoveryTimeout && IsProcessAlive(pid))
                        {
                            await Task.Delay(250, timeout.Token).ConfigureAwait(false);
                            continue;
                        }
                        return result;
                    }
                    catch (Exception ex) when (IsTransientPipeException(ex))
                    {
                        if (recovery.Elapsed < TeleportRecoveryTimeout && IsProcessAlive(pid))
                        {
                            await Task.Delay(250, timeout.Token).ConfigureAwait(false);
                            continue;
                        }
                        return new BackendExecutionResult
                        { Pid = pid, Message = "Executor pipe error: " + ex.Message };
                    }
                }
            }
            catch (OperationCanceledException) when (cancellationToken.IsCancellationRequested) { throw; }
            catch (OperationCanceledException)
            { return new BackendExecutionResult { Pid = pid, Message = "Execution timed out." }; }
            catch (Exception ex) when (IsTransientPipeException(ex))
            { return new BackendExecutionResult { Pid = pid, Message = "Executor pipe error: " + ex.Message }; }
        }

        public async Task<IReadOnlyList<ScriptErrorInfo>> PollScriptErrorsAsync(int pid, ulong afterId,
            CancellationToken cancellationToken = default)
        {
            if (!IsProcessAlive(pid)) return Array.Empty<ScriptErrorInfo>();
            string tag = preparedRuntimes.TryGetValue(pid, out var prepared)
                ? prepared.Tag
                : (attachedPipeTags.TryGetValue(pid, out var attached) ? attached : pipeTag);
            var gate = executionLocks.GetOrAdd(pid, _ => new SemaphoreSlim(1, 1));
            bool acquired = false;
            try
            {
                using var timeout = CancellationTokenSource.CreateLinkedTokenSource(cancellationToken);
                timeout.CancelAfter(TimeSpan.FromMilliseconds(750));
                acquired = await gate.WaitAsync(TimeSpan.FromMilliseconds(150), timeout.Token).ConfigureAwait(false);
                if (!acquired) return Array.Empty<ScriptErrorInfo>();
                using var pipe = await OpenPipeAsync(pid, tag, 150, timeout.Token).ConfigureAwait(false);
                var request = new byte[9];
                request[0] = (byte)'R';
                BinaryPrimitives.WriteUInt64LittleEndian(request.AsSpan(1), afterId);
                await pipe.WriteAsync(request, timeout.Token).ConfigureAwait(false);
                await pipe.FlushAsync(timeout.Token).ConfigureAwait(false);
                var countBytes = new byte[4];
                await ReadExactlyAsync(pipe, countBytes, timeout.Token).ConfigureAwait(false);
                uint count = BinaryPrimitives.ReadUInt32LittleEndian(countBytes);
                if (count > 64) throw new IOException("The executor returned an invalid error batch.");
                var results = new List<ScriptErrorInfo>((int)count);
                for (uint index = 0; index < count; index++)
                {
                    var header = new byte[9];
                    await ReadExactlyAsync(pipe, header, timeout.Token).ConfigureAwait(false);
                    ulong id = BinaryPrimitives.ReadUInt64LittleEndian(header.AsSpan(0, 8));
                    byte kindCode = header[8];
                    string source = await ReadBlobAsync(pipe, timeout.Token).ConfigureAwait(false);
                    string message = await ReadBlobAsync(pipe, timeout.Token).ConfigureAwait(false);
                    string traceback = await ReadBlobAsync(pipe, timeout.Token).ConfigureAwait(false);
                    results.Add(new ScriptErrorInfo
                    {
                        Pid = pid,
                        Id = id,
                        Kind = ParseScriptErrorKind(kindCode),
                        Source = string.IsNullOrWhiteSpace(source) ? "Synapse X User Script" : source,
                        Message = message,
                        Traceback = traceback,
                        TimestampUtc = DateTime.UtcNow
                    });
                }
                return results;
            }
            catch (OperationCanceledException) when (cancellationToken.IsCancellationRequested) { throw; }
            catch (Exception ex) when (IsTransientPipeException(ex) ||
                                       ex is OperationCanceledException ||
                                       ex is System.ComponentModel.Win32Exception)
            {
                if (!(ex is OperationCanceledException))
                    Trace.TraceWarning("Script error poll for PID {0} failed: {1}", pid, ex.Message);
                return Array.Empty<ScriptErrorInfo>();
            }
            finally
            {
                if (acquired) gate.Release();
            }
        }

        public async Task<IReadOnlyList<BackendConsoleMessage>> PollConsoleOutputAsync(int pid, ulong afterId,
            CancellationToken cancellationToken = default)
        {
            if (!IsProcessAlive(pid)) return Array.Empty<BackendConsoleMessage>();
            string tag = preparedRuntimes.TryGetValue(pid, out var prepared)
                ? prepared.Tag
                : (attachedPipeTags.TryGetValue(pid, out var attached) ? attached : pipeTag);
            var gate = executionLocks.GetOrAdd(pid, _ => new SemaphoreSlim(1, 1));
            bool acquired = false;
            try
            {
                using var timeout = CancellationTokenSource.CreateLinkedTokenSource(cancellationToken);
                timeout.CancelAfter(TimeSpan.FromMilliseconds(750));
                acquired = await gate.WaitAsync(TimeSpan.FromMilliseconds(150), timeout.Token).ConfigureAwait(false);
                if (!acquired) return Array.Empty<BackendConsoleMessage>();
                using var pipe = await OpenPipeAsync(pid, tag, 150, timeout.Token).ConfigureAwait(false);
                var request = new byte[9];
                request[0] = (byte)'O';
                BinaryPrimitives.WriteUInt64LittleEndian(request.AsSpan(1), afterId);
                await pipe.WriteAsync(request, timeout.Token).ConfigureAwait(false);
                await pipe.FlushAsync(timeout.Token).ConfigureAwait(false);
                var countBytes = new byte[4];
                await ReadExactlyAsync(pipe, countBytes, timeout.Token).ConfigureAwait(false);
                uint count = BinaryPrimitives.ReadUInt32LittleEndian(countBytes);
                if (count > 64) throw new IOException("The executor returned an invalid output batch.");
                var results = new List<BackendConsoleMessage>((int)count);
                for (uint index = 0; index < count; index++)
                {
                    var header = new byte[9];
                    await ReadExactlyAsync(pipe, header, timeout.Token).ConfigureAwait(false);
                    ulong id = BinaryPrimitives.ReadUInt64LittleEndian(header.AsSpan(0, 8));
                    byte level = header[8];
                    string text = await ReadBlobAsync(pipe, timeout.Token).ConfigureAwait(false);
                    results.Add(new BackendConsoleMessage
                    {
                        Pid = pid,
                        Id = id,
                        Level = level,
                        Text = text
                    });
                }
                return results;
            }
            catch (OperationCanceledException) when (cancellationToken.IsCancellationRequested) { throw; }
            catch (Exception ex) when (IsTransientPipeException(ex) ||
                                       ex is OperationCanceledException ||
                                       ex is System.ComponentModel.Win32Exception)
            {
                if (!(ex is OperationCanceledException))
                    Trace.TraceWarning("Console output poll for PID {0} failed: {1}", pid, ex.Message);
                return Array.Empty<BackendConsoleMessage>();
            }
            finally
            {
                if (acquired) gate.Release();
            }
        }

        private static ScriptErrorKind ParseScriptErrorKind(byte code)
        {
            switch (code)
            {
                case 0: return ScriptErrorKind.Syntax;
                case 1: return ScriptErrorKind.Runtime;
                case 2: return ScriptErrorKind.Timeout;
                case 3: return ScriptErrorKind.Environment;
                default: return ScriptErrorKind.Internal;
            }
        }

        private static bool IsTransientPipeException(Exception exception) =>
            exception is IOException || exception is TimeoutException ||
            exception is UnauthorizedAccessException || exception is DecoderFallbackException;

        private async Task<BackendExecutionResult> QueueSourceAsync(int pid, string tag,
            byte[] payload, CancellationToken token, ulong expectedSession = 0)
        {
            var gate = executionLocks.GetOrAdd(pid, _ => new SemaphoreSlim(1, 1));
            await gate.WaitAsync(token).ConfigureAwait(false);
            try
            {
                if (expectedSession != 0 &&
                    await QuerySessionAsync(pid, tag, token).ConfigureAwait(false) != expectedSession)
                    return new BackendExecutionResult { Pid = pid,
                        Message = "The game session changed before Auto Exec could queue this file." };
                using var pipe = await OpenPipeAsync(pid, tag, 1500, token).ConfigureAwait(false);
                var header = new byte[5];
                header[0] = (byte)'A';                                                                 
                BinaryPrimitives.WriteUInt32LittleEndian(header.AsSpan(1), (uint)payload.Length);
                await pipe.WriteAsync(header, token).ConfigureAwait(false);
                await pipe.WriteAsync(payload, token).ConfigureAwait(false);
                var status = new byte[1];
                await ReadExactlyAsync(pipe, status, token).ConfigureAwait(false);
                if (status[0] != (byte)'0' && status[0] != (byte)'1')
                    throw new IOException("The executor returned an invalid status byte.");
                var output = await ReadBlobAsync(pipe, token).ConfigureAwait(false);
                return new BackendExecutionResult
                {
                    Pid = pid, Success = status[0] == (byte)'1',
                    Message = status[0] == (byte)'1' ? "Executed." : "Execution failed.",
                    Output = output
                };
            }
            finally { gate.Release(); }
        }

        private void ScheduleAutoExec(int pid, DateTime start, string tag, ulong session)
        {
            lock (autoExecLock)
            {
                if (autoExecDisposed) return;
                var identity = (Start: start, Tag: tag, Session: session);
                if (autoExecScheduled.TryGetValue(pid, out var previous) && previous == identity)
                    return;
                autoExecScheduled[pid] = identity;
                autoExecTasks.RemoveAll(task => task.IsCompleted);
                                                                                 
                                                       
                autoExecTasks.Add(Task.Run(() => RunAutoExecAsync(pid, identity,
                    autoExecCancellation.Token)));
            }
        }

        private async Task RunAutoExecAsync(int pid,
            (DateTime Start, string Tag, ulong Session) identity, CancellationToken token)
        {
            try
            {
                UserDataPaths.Initialize();
                var files = Directory.EnumerateFiles(UserDataPaths.AutoExec, "*", SearchOption.TopDirectoryOnly)
                    .Where(path =>
                    {
                        var extension = Path.GetExtension(path);
                        return string.Equals(extension, ".lua", StringComparison.OrdinalIgnoreCase) ||
                               string.Equals(extension, ".luau", StringComparison.OrdinalIgnoreCase);
                    })
                    .OrderBy(Path.GetFileName, StringComparer.OrdinalIgnoreCase)
                    .ThenBy(path => path, StringComparer.Ordinal)
                    .Take(MaxAutoExecFiles + 1).ToArray();
                if (files.Length > MaxAutoExecFiles)
                {
                    Trace.TraceWarning("Auto Exec for PID {0}: more than {1} scripts; later files were skipped.",
                        pid, MaxAutoExecFiles);
                }
                long aggregate = 0;
                foreach (var path in files.Take(MaxAutoExecFiles))
                {
                    token.ThrowIfCancellationRequested();
                    if (ProcessStartTime(pid) != identity.Start ||
                        !preparedRuntimes.TryGetValue(pid, out var current) ||
                        current.Start != identity.Start || current.Tag != identity.Tag ||
                        current.Session != identity.Session) return;
                    try
                    {
                        var info = new FileInfo(path);
                        if ((info.Attributes & FileAttributes.ReparsePoint) != 0 ||
                            info.Length <= 0 || info.Length > MaxScriptBytes)
                        {
                            Trace.TraceWarning("Auto Exec skipped {0}: invalid file size or link.", info.Name);
                            continue;
                        }
                        using var timeout = CancellationTokenSource.CreateLinkedTokenSource(token);
                        timeout.CancelAfter(ExecutionTimeout);
                        var source = await File.ReadAllTextAsync(path, StrictUtf8, timeout.Token)
                            .ConfigureAwait(false);
                        var payload = StrictUtf8.GetBytes(source);
                        if (payload.Length == 0 || payload.Length > MaxScriptBytes ||
                            aggregate > MaxAutoExecBytes - payload.Length)
                        {
                            Trace.TraceWarning("Auto Exec skipped {0}: source exceeds the size limit.", info.Name);
                            continue;
                        }
                        aggregate += payload.Length;
                        var result = await QueueSourceAsync(pid, identity.Tag, payload,
                                timeout.Token, identity.Session)
                            .ConfigureAwait(false);
                        if (!result.Success)
                        {
                            Trace.TraceWarning("Auto Exec failed for PID {0}, {1}: {2} {3}",
                                pid, info.Name, result.Message, result.Output);
                            if (result.Message.StartsWith("The game session changed", StringComparison.Ordinal))
                                return;
                        }
                    }
                    catch (OperationCanceledException) when (token.IsCancellationRequested) { return; }
                    catch (Exception ex) when (ex is IOException || ex is UnauthorizedAccessException ||
                                               ex is DecoderFallbackException || ex is OperationCanceledException ||
                                               ex is TimeoutException)
                    {
                        Trace.TraceWarning("Auto Exec failed for PID {0}, {1}: {2}",
                            pid, Path.GetFileName(path), ex.Message);
                    }
                }
            }
            catch (OperationCanceledException) when (token.IsCancellationRequested) { }
            catch (Exception ex) when (ex is IOException || ex is UnauthorizedAccessException)
            {
                Trace.TraceWarning("Auto Exec could not read its folder for PID {0}: {1}", pid, ex.Message);
            }
        }

        public async Task<string> DiagnosticAsync(int pid, CancellationToken cancellationToken = default)
        {
            using var timeout = CancellationTokenSource.CreateLinkedTokenSource(cancellationToken);
            timeout.CancelAfter(ExecutionTimeout);
            try
            {
                using var pipe = await OpenPipeAsync(pid, 1500, timeout.Token).ConfigureAwait(false);
                await pipe.WriteAsync(new byte[] { (byte)'D' }, timeout.Token).ConfigureAwait(false);
                return await ReadBlobAsync(pipe, timeout.Token).ConfigureAwait(false);
            }
            catch (OperationCanceledException) when (!cancellationToken.IsCancellationRequested)
            { throw new TimeoutException("Executor diagnostic request timed out."); }
        }

        public async Task<bool> SetConsoleEnabledAsync(int pid, bool enabled,
            CancellationToken cancellationToken = default)
        {
            if (!IsProcessAlive(pid)) return false;
            string tag = preparedRuntimes.TryGetValue(pid, out var prepared)
                ? prepared.Tag
                : (attachedPipeTags.TryGetValue(pid, out var attached) ? attached : pipeTag);
            var gate = executionLocks.GetOrAdd(pid, _ => new SemaphoreSlim(1, 1));
            bool acquired = false;
            try
            {
                using var timeout = CancellationTokenSource.CreateLinkedTokenSource(cancellationToken);
                timeout.CancelAfter(TimeSpan.FromMilliseconds(750));
                acquired = await gate.WaitAsync(TimeSpan.FromMilliseconds(150), timeout.Token).ConfigureAwait(false);
                if (!acquired) return false;
                using var pipe = await OpenPipeAsync(pid, tag, 150, timeout.Token).ConfigureAwait(false);
                await pipe.WriteAsync(new[] { (byte)'C', enabled ? (byte)1 : (byte)0 }, timeout.Token).ConfigureAwait(false);
                await pipe.FlushAsync(timeout.Token).ConfigureAwait(false);
                var ack = new byte[1];
                await ReadExactlyAsync(pipe, ack, timeout.Token).ConfigureAwait(false);
                return ack[0] == (byte)'1';
            }
            catch (OperationCanceledException) when (cancellationToken.IsCancellationRequested) { throw; }
            catch (Exception ex) when (IsTransientPipeException(ex) ||
                                       ex is OperationCanceledException ||
                                       ex is System.ComponentModel.Win32Exception)
            {
                return false;
            }
            finally
            {
                if (acquired) gate.Release();
            }
        }

        // Runs source synchronously on the executor VM and returns the chunk's
        // return value. Used for quick identity queries from the UI.
        public async Task<string> QuerySourceAsync(int pid, string source,
            CancellationToken cancellationToken = default)
        {
            if (!IsProcessAlive(pid)) return "";
            string tag = preparedRuntimes.TryGetValue(pid, out var prepared)
                ? prepared.Tag
                : (attachedPipeTags.TryGetValue(pid, out var attached) ? attached : pipeTag);
            var gate = executionLocks.GetOrAdd(pid, _ => new SemaphoreSlim(1, 1));
            bool acquired = false;
            try
            {
                using var timeout = CancellationTokenSource.CreateLinkedTokenSource(cancellationToken);
                timeout.CancelAfter(TimeSpan.FromSeconds(5));
                acquired = await gate.WaitAsync(TimeSpan.FromMilliseconds(500), timeout.Token).ConfigureAwait(false);
                if (!acquired) return "";
                using var pipe = await OpenPipeAsync(pid, tag, 500, timeout.Token).ConfigureAwait(false);
                byte[] payload = StrictUtf8.GetBytes(source);
                var request = new byte[5 + payload.Length];
                request[0] = (byte)'X';
                BinaryPrimitives.WriteUInt32LittleEndian(request.AsSpan(1), (uint)payload.Length);
                Buffer.BlockCopy(payload, 0, request, 5, payload.Length);
                await pipe.WriteAsync(request, timeout.Token).ConfigureAwait(false);
                await pipe.FlushAsync(timeout.Token).ConfigureAwait(false);
                var status = new byte[1];
                await ReadExactlyAsync(pipe, status, timeout.Token).ConfigureAwait(false);
                string reply = await ReadBlobAsync(pipe, timeout.Token).ConfigureAwait(false);
                return status[0] == (byte)'1' ? reply : "";
            }
            catch (OperationCanceledException) when (cancellationToken.IsCancellationRequested) { throw; }
            catch (Exception ex) when (IsTransientPipeException(ex) ||
                                       ex is OperationCanceledException ||
                                       ex is System.ComponentModel.Win32Exception)
            {
                return "";
            }
            finally
            {
                if (acquired) gate.Release();
            }
        }

        public void StartAutoInject()
        {
            lock (autoLock)
            {
                if (autoTask != null && !autoTask.IsCompleted) return;
                var cancellation = new CancellationTokenSource();
                autoCancellation = cancellation;
                autoTask = Task.Run(() => AutoInjectLoopAsync(cancellation.Token));
            }
        }

        public async Task StopAutoInjectAsync()
        {
            Task task;
            CancellationTokenSource cancellation;
            lock (autoLock)
            {
                task = autoTask;
                cancellation = autoCancellation;
                autoTask = null;
                autoCancellation = null;
            }
            if (cancellation == null) return;
            cancellation.Cancel();
            try { if (task != null) await task.ConfigureAwait(false); }
            catch (OperationCanceledException) { }
            cancellation.Dispose();
        }

        private async Task AutoInjectLoopAsync(CancellationToken token)
        {
            while (!token.IsCancellationRequested)
            {
                try
                {
                    var current = DiscoverRuntimes();
                    var identities = current.ToDictionary(process => process.Pid);
                    foreach (var entry in statuses)
                        if (!identities.TryGetValue(entry.Key, out var runtime) ||
                            runtime.StartTimeUtc != entry.Value.StartTimeUtc)
                        {
                            if (statuses.TryRemove(entry.Key, out var removed))
                            {
                                missingPipeSince.TryRemove(entry.Key, out _);
                                lastSessionProbe.TryRemove(entry.Key, out _);
                                attachedPipeTags.TryRemove(entry.Key, out _);
                                preparedRuntimes.TryRemove(entry.Key, out _);
                                lock (autoExecLock) autoExecScheduled.Remove(entry.Key);
                                PublishStatus(new BackendStatus
                                {
                                    Pid = removed.Pid, StartTimeUtc = removed.StartTimeUtc,
                                    State = BackendState.Detected, Message = "Game runtime exited.",
                                    ChangedUtc = DateTime.UtcNow
                                });
                            }
                        }
                    foreach (var runtime in current)
                    {
                        token.ThrowIfCancellationRequested();
                        if (statuses.TryGetValue(runtime.Pid, out var known))
                        {
                            if (known.State == BackendState.Attached)
                            {
                                if (await IsAttachedAsync(runtime.Pid, token).ConfigureAwait(false))
                                {
                                    missingPipeSince.TryRemove(runtime.Pid, out _);
                                                                                  
                                                                               
                                                                                  
                                                                 
                                    var now = DateTime.UtcNow;
                                    if (!lastSessionProbe.TryGetValue(runtime.Pid, out var previous) ||
                                        now - previous >= TimeSpan.FromSeconds(1))
                                    {
                                        lastSessionProbe[runtime.Pid] = now;
                                        await PrepareAsync(runtime.Pid, token).ConfigureAwait(false);
                                    }
                                    continue;
                                }
                                var since = missingPipeSince.GetOrAdd(runtime.Pid, DateTime.UtcNow);
                                if (DateTime.UtcNow - since < TimeSpan.FromSeconds(90)) continue;
                            }
                            if (known.State == BackendState.Failed &&
                                DateTime.UtcNow - known.ChangedUtc < TimeSpan.FromSeconds(10)) continue;
                        }
                        await InjectAsync(runtime.Pid, token).ConfigureAwait(false);
                    }
                }
                catch (OperationCanceledException) when (token.IsCancellationRequested) { break; }
                catch (Exception ex)
                {
                    Trace.TraceWarning("Auto inject cycle failed: {0}", ex.Message);
                }
                try { await Task.Delay(AutoInjectInterval, token).ConfigureAwait(false); }
                catch (OperationCanceledException) { break; }
            }
        }

        private BackendResult Fail(int pid, DateTime startTimeUtc, string message)
        {
            SetStatus(pid, startTimeUtc, BackendState.Failed, message);
            return new BackendResult { Pid = pid, Success = false, Message = message };
        }

        private async Task<bool> WaitForAttachmentAsync(int pid, string tag, CancellationToken token)
        {
            for (var attempt = 0; attempt < 20; ++attempt)
            {
                if (await ProbePipeAsync(pid, tag, 750, token).ConfigureAwait(false)) return true;
                await Task.Delay(100, token).ConfigureAwait(false);
            }
            return false;
        }

        private void SetStatus(int pid, DateTime startTimeUtc, BackendState state, string message)
        {
            var status = new BackendStatus
            {
                Pid = pid, StartTimeUtc = startTimeUtc, State = state,
                Message = message, ChangedUtc = DateTime.UtcNow
            };
            statuses[pid] = status;
            PublishStatus(status);
        }

        private void PublishStatus(BackendStatus status)
        {
            try { StatusChanged?.Invoke(this, new BackendStatusEventArgs(status)); }
            catch (Exception ex)
            {
                Trace.TraceWarning("Backend status listener failed: {0}", ex.Message);
            }
        }

        private static string Tail(string value)
        {
            value = value.Trim();
            return value.Length <= 4000 ? value : value.Substring(value.Length - 4000);
        }

        private static string PipeName(int pid, string tag) => "elixir_lua_" + tag + "_" + pid;

        private async Task<NamedPipeClientStream> OpenPipeAsync(int pid, int milliseconds,
            CancellationToken token)
            => await OpenPipeAsync(pid, attachedPipeTags.TryGetValue(pid, out var tag) ? tag : pipeTag,
                milliseconds, token).ConfigureAwait(false);

        private static async Task<NamedPipeClientStream> OpenPipeAsync(int pid, string tag, int milliseconds,
            CancellationToken token)
        {
            var pipe = new NamedPipeClientStream(".", PipeName(pid, tag), PipeDirection.InOut,
                PipeOptions.Asynchronous);
            try
            {
                await pipe.ConnectAsync(milliseconds, token).ConfigureAwait(false);
                return pipe;
            }
            catch { pipe.Dispose(); throw; }
        }

        private static async Task ReadExactlyAsync(Stream stream, byte[] bytes, CancellationToken token)
        {
            var read = 0;
            while (read < bytes.Length)
            {
                var count = await stream.ReadAsync(bytes.AsMemory(read), token).ConfigureAwait(false);
                if (count == 0) throw new EndOfStreamException("The executor pipe closed early.");
                read += count;
            }
        }

        private static async Task<string> ReadBlobAsync(Stream stream, CancellationToken token)
        {
            var sizeBytes = new byte[4];
            await ReadExactlyAsync(stream, sizeBytes, token).ConfigureAwait(false);
            var size = BinaryPrimitives.ReadUInt32LittleEndian(sizeBytes);
            if (size > MaxReplyBytes) throw new IOException("The executor reply exceeds 1 MiB.");
            var bytes = new byte[(int)size];
            await ReadExactlyAsync(stream, bytes, token).ConfigureAwait(false);
            return StrictUtf8.GetString(bytes);
        }

        private static Dictionary<int, HashSet<string>> WindowClassesByPid()
        {
            var classes = new Dictionary<int, HashSet<string>>();
            EnumWindows((window, _) =>
            {
                GetWindowThreadProcessId(window, out var pid);
                if (pid == 0) return true;
                var name = new StringBuilder(256);
                if (GetClassName(window, name, name.Capacity) <= 0) return true;
                var key = unchecked((int)pid);
                if (!classes.TryGetValue(key, out var names))
                    classes[key] = names = new HashSet<string>(StringComparer.Ordinal);
                names.Add(name.ToString());
                return true;
            }, IntPtr.Zero);
            return classes;
        }

        public async ValueTask DisposeAsync()
        {
            await StopAutoInjectAsync().ConfigureAwait(false);
            Task[] pending;
            lock (autoExecLock)
            {
                autoExecDisposed = true;
                autoExecCancellation.Cancel();
                pending = autoExecTasks.ToArray();
            }
            try { await Task.WhenAll(pending).ConfigureAwait(false); }
            catch (OperationCanceledException) { }
            autoExecCancellation.Dispose();
            foreach (var gate in injectionLocks.Values) gate.Dispose();
            foreach (var gate in preparationLocks.Values) gate.Dispose();
            foreach (var gate in executionLocks.Values) gate.Dispose();
        }

        private delegate bool EnumWindowsCallback(IntPtr window, IntPtr parameter);
        [DllImport("user32.dll")]
        [return: MarshalAs(UnmanagedType.Bool)]
        private static extern bool EnumWindows(EnumWindowsCallback callback, IntPtr parameter);
        [DllImport("user32.dll", CharSet = CharSet.Unicode)]
        private static extern int GetClassName(IntPtr window, StringBuilder className, int maxCount);
        [DllImport("user32.dll")]
        private static extern uint GetWindowThreadProcessId(IntPtr window, out uint processId);
    }
}
