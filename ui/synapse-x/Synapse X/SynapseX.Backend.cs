using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Linq;
using System.Threading;
using System.Threading.Tasks;
using System.Windows.Forms;

namespace Synapse_X
{
    public partial class SynapseX
    {
        private ExecutorBackendService backend;
        private readonly SemaphoreSlim executionGate = new SemaphoreSlim(1, 1);
        private string lastQueuedSource;
        private DateTime lastQueuedAtUtc;
        private System.Windows.Forms.Timer clientRefreshTimer;
        private bool clientRefreshRunning;
        private System.Windows.Forms.Timer scriptErrorTimer;
        private bool scriptErrorPollRunning;
        private bool consoleOutputPollRunning;
        private readonly Dictionary<int, ulong> lastScriptErrorIds = new Dictionary<int, ulong>();
        private readonly Dictionary<int, ulong> lastConsoleOutputIds = new Dictionary<int, ulong>();
        private readonly List<ConsoleEntry> pendingConsoleEntries = new List<ConsoleEntry>();
        private const int MaxDrainRounds = 16;
        private const int MaxPendingConsoleEntries = 1024;
        private int pendingConsoleEntriesDropped;
        private ExecutionConsoleForm executionConsole;
        private bool closing;
        private readonly Dictionary<int, DateTime> observedRuntimeStarts = new Dictionary<int, DateTime>();
        private readonly Dictionary<int, DateTime> lastAttachProbe = new Dictionary<int, DateTime>();

        public ExecutorBackendService Backend
        {
            get
            {
                if (backend != null) return backend;
                backend = ExecutorBackendService.CreateDefault();
                backend.StatusChanged += BackendStatusChanged;
                return backend;
            }
        }

        private void BackendStatusChanged(object sender, BackendStatusEventArgs e)
        {
            if (IsDisposed || closing || !IsHandleCreated) return;
            try
            {
                BeginInvoke(new Action(() =>
                {
                    if (IsDisposed || closing) return;
                    var status = e.Status;
                    if (status.State == BackendState.Attached)
                    {
                        AddToExecutionPIDS(status.Pid);
                        ClearExecutionConsoleLog();
                        ShowExecutionConsoleIfEnabled(false);
                        _ = PushConsoleEnabledAsync(GlobalVariables.ConsoleEnabled);
                    }
                    else if (status.State == BackendState.Failed)
                    {
                        RemoveFromExecutionPIDS(status.Pid);
                    }
                    UpdateAttachButtonState();
                }));
            }
            catch (ObjectDisposedException) { }
            catch (InvalidOperationException ex)
            {
                Trace.TraceWarning("Backend status update could not be dispatched: {0}", ex.Message);
            }
        }

        private void StartClientRefresh()
        {
            if (clientRefreshTimer != null) return;
            clientRefreshTimer = new System.Windows.Forms.Timer { Interval = 2000 };
            clientRefreshTimer.Tick += (_, _) => RefreshAttachedClients();
            clientRefreshTimer.Start();
            scriptErrorTimer = new System.Windows.Forms.Timer { Interval = 750 };
            scriptErrorTimer.Tick += async (_, _) =>
            {
                // Console first: a session reset marker clears the error cursor before
                // the error ring is read, so a reset is not mistaken for dropped errors.
                await PollConsoleOutputAsync();
                await PollScriptErrorsAsync();
            };
            scriptErrorTimer.Start();
            RefreshAttachedClients();
        }

        private void StopClientRefresh()
        {
            clientRefreshTimer?.Stop();
            clientRefreshTimer?.Dispose();
            clientRefreshTimer = null;
            scriptErrorTimer?.Stop();
            scriptErrorTimer?.Dispose();
            scriptErrorTimer = null;
        }

        internal async void RefreshAttachedClients()
        {
            if (IsDisposed) return;
            IReadOnlyList<RuntimeProcess> runtimes;
            try
            {
                runtimes = Backend.DiscoverRuntimes();
                var livePids = runtimes.Select(runtime => runtime.Pid).ToHashSet();
                var removedSelected = false;
                var restartedPids = runtimes
                    .Where(runtime => observedRuntimeStarts.TryGetValue(runtime.Pid, out var oldStart) &&
                                      oldStart != runtime.StartTimeUtc)
                    .Select(runtime => runtime.Pid).ToHashSet();

                                                                               
                                                                          
                foreach (var pid in GlobalVariables.ExecutionPIDS.Keys.ToArray())
                {
                    if (!int.TryParse(pid, out var parsed) ||
                        !livePids.Contains(parsed) || restartedPids.Contains(parsed))
                    {
                        var wasSelected = GlobalVariables.ExecutionPIDS[pid];
                        removedSelected |= wasSelected;
                        GlobalVariables.RemoveExecutionPID(pid);
                        if (wasSelected) ClearExecutionConsoleLog();
                        if (int.TryParse(pid, out var removedPid))
                        {
                            lock (lastScriptErrorIds) lastScriptErrorIds.Remove(removedPid);
                            lock (lastConsoleOutputIds) lastConsoleOutputIds.Remove(removedPid);
                        }
                    }
                }

                foreach (var pid in observedRuntimeStarts.Keys.Where(pid => !livePids.Contains(pid)).ToArray())
                    observedRuntimeStarts.Remove(pid);
                foreach (var pid in lastAttachProbe.Keys.Where(pid => !livePids.Contains(pid) ||
                                                                     restartedPids.Contains(pid)).ToArray())
                    lastAttachProbe.Remove(pid);

                foreach (var runtime in runtimes)
                    observedRuntimeStarts[runtime.Pid] = runtime.StartTimeUtc;

                if (removedSelected && !GlobalVariables.ExecutionPIDS.Values.Any(selected => selected))
                {
                    var replacement = GlobalVariables.ExecutionPIDS.Keys
                        .OrderBy(key => int.Parse(key)).FirstOrDefault();
                    if (replacement != null) GlobalVariables.UpdateExecutionPIDS(replacement, true);
                }
                UpdateAttachButtonState();
            }
            catch (Exception ex)
            {
                Trace.TraceWarning("Attached client refresh failed: {0}", ex.Message);
                return;
            }

            if (clientRefreshRunning) return;
            clientRefreshRunning = true;
            try
            {
                foreach (var runtime in runtimes)
                {
                    var key = runtime.Pid.ToString();
                    if (GlobalVariables.ExecutionPIDS.ContainsKey(key)) continue;
                    var now = DateTime.UtcNow;
                    if (lastAttachProbe.TryGetValue(runtime.Pid, out var lastProbe) &&
                        now - lastProbe < TimeSpan.FromSeconds(10)) continue;
                    lastAttachProbe[runtime.Pid] = now;
                    if (await Backend.IsAttachedAsync(runtime.Pid) &&
                        Backend.DiscoverRuntimes().Any(current => current.Pid == runtime.Pid &&
                                                                   current.StartTimeUtc == runtime.StartTimeUtc))
                        AddToExecutionPIDS(runtime.Pid);
                }
                UpdateAttachButtonState();
            }
            catch (Exception ex)
            {
                Trace.TraceWarning("Attached client probe failed: {0}", ex.Message);
            }
            finally { clientRefreshRunning = false; }
        }

        private async Task AttachPidsAsync(int[] processIds, bool automatic)
        {
            if (processIds == null || processIds.Length == 0) return;
            foreach (var pid in processIds.Distinct())
            {
                var result = await Backend.InjectAsync(pid);
                if (result.Success)
                    AddToExecutionPIDS(pid);
                else if (!automatic)
                    MessageBox.Show(result.Message, "Synapse X", MessageBoxButtons.OK,
                                    MessageBoxIcon.Error);
            }
            UpdateAttachButtonState();
        }

        public async Task<bool> ExecuteSourceForSelectedClientsAsync(string source)
        {
            if (string.IsNullOrWhiteSpace(source)) return false;
                                                                                 
                                                                                  
            if (!await executionGate.WaitAsync(0)) return false;
            try
            {
                SetExecuteButtonEnabled(false);
                var selected = GlobalVariables.ExecutionPIDS
                    .Where(entry => entry.Value && int.TryParse(entry.Key, out _))
                    .Select(entry => int.Parse(entry.Key)).ToArray();
                if (selected.Length == 0)
                {
                    MessageBox.Show("Select an attached game client first.", "Synapse X",
                                    MessageBoxButtons.OK, MessageBoxIcon.Information);
                    return false;
                }

                                                                             
                                                                              
                                                                       
                if (source == lastQueuedSource &&
                    DateTime.UtcNow - lastQueuedAtUtc < TimeSpan.FromMilliseconds(600))
                    return false;
                lastQueuedSource = source;
                lastQueuedAtUtc = DateTime.UtcNow;

                var errors = new List<ScriptErrorInfo>();
                foreach (var pid in selected)
                {
                    try
                    {
                        var result = await Backend.ExecuteAsync(pid, source);
                        if (result.Success)
                        {
                            AppendExecutionOutput(pid, result);
                            continue;
                        }
                        errors.Add(ScriptErrorInfo.FromExecutionFailure(pid, result.Output, result.Message));
                    }
                    catch (Exception ex)
                    {
                        errors.Add(ScriptErrorInfo.FromException(pid, ex));
                    }
                }
                if (errors.Count > 0) ShowErrorReports(errors);
                return errors.Count == 0;
            }
            finally
            {
                try { SetExecuteButtonEnabled(true); }
                finally { executionGate.Release(); }
            }
        }

        private async Task PollScriptErrorsAsync()
        {
            if (scriptErrorPollRunning || IsDisposed || !IsHandleCreated) return;
            scriptErrorPollRunning = true;
            try
            {
                // Errors are persisted and shown for every attached client, not
                // only the selected one: a background Auto Exec failure must not
                // vanish because the user selected another game window.
                var attached = GlobalVariables.ExecutionPIDS.Keys
                    .Where(key => int.TryParse(key, out _))
                    .Select(int.Parse).ToArray();
                if (attached.Length == 0) return;
                foreach (var pid in attached)
                {
                    try
                    {
                        ulong lastId;
                        lock (lastScriptErrorIds)
                        {
                            lastScriptErrorIds.TryGetValue(pid, out lastId);
                        }
                        ulong newest = lastId;
                        var reports = new List<ScriptErrorInfo>();
                        // Keep pulling full batches until the ring is drained for this tick.
                        for (int round = 0; round < MaxDrainRounds; round++)
                        {
                            var batch = await Backend.PollScriptErrorsAsync(pid, newest);
                            if (batch.Count == 0) break;
                            AppendDroppedNotice(newest, batch[0].Id);
                            ulong previous = newest;
                            foreach (var report in batch)
                            {
                                reports.Add(report);
                                if (report.Id > newest) newest = report.Id;
                            }
                            if (newest == previous) break;
                        }
                        lock (lastScriptErrorIds) lastScriptErrorIds[pid] = newest;
                        if (reports.Count > 0) ShowErrorReports(reports);
                    }
                    catch (Exception ex)
                    {
                        Trace.TraceWarning("Script error polling failed for PID {0}: {1}", pid, ex.Message);
                    }
                }
            }
            catch (Exception ex)
            {
                Trace.TraceWarning("Script error polling failed: {0}", ex.Message);
            }
            finally { scriptErrorPollRunning = false; }
        }

        private async Task PollConsoleOutputAsync()
        {
            if (consoleOutputPollRunning || IsDisposed || !IsHandleCreated) return;
            consoleOutputPollRunning = true;
            try
            {
                var selected = GlobalVariables.ExecutionPIDS
                    .Where(entry => entry.Value && int.TryParse(entry.Key, out _))
                    .Select(entry => int.Parse(entry.Key)).ToArray();
                if (selected.Length == 0) return;
                foreach (var pid in selected)
                {
                    try
                    {
                        ulong lastId;
                        lock (lastConsoleOutputIds)
                        {
                            lastConsoleOutputIds.TryGetValue(pid, out lastId);
                        }
                        ulong newest = lastId;
                        for (int round = 0; round < MaxDrainRounds; round++)
                        {
                            var batch = await Backend.PollConsoleOutputAsync(pid, newest);
                            if (batch.Count == 0) break;
                            AppendDroppedNotice(newest, batch[0].Id);
                            ulong previous = newest;
                            foreach (var message in batch)
                            {
                                if (message.Id > newest) newest = message.Id;
                                if (string.Equals(message.Text, "__synx_session_reset__", StringComparison.Ordinal))
                                {
                                    ClearExecutionConsoleLog();
                                    // The native error ring is cleared on the same reset, so its
                                    // cursor must start over too or the id jump looks like loss.
                                    lock (lastScriptErrorIds) lastScriptErrorIds.Remove(pid);
                                    continue;
                                }
                                AppendConsoleEntry(ConsoleEntry.Stream(pid, message.Level, message.Text));
                            }
                            if (newest == previous) break;
                        }
                        lock (lastConsoleOutputIds) lastConsoleOutputIds[pid] = newest;
                    }
                    catch (Exception ex)
                    {
                        Trace.TraceWarning("Console output polling failed for PID {0}: {1}", pid, ex.Message);
                    }
                }
            }
            catch (Exception ex)
            {
                Trace.TraceWarning("Console output polling failed: {0}", ex.Message);
            }
            finally { consoleOutputPollRunning = false; }
        }

        private void AppendDroppedNotice(ulong previousId, ulong nextId)
        {
            int dropped = DroppedBetween(previousId, nextId);
            if (dropped <= 0) return;
            AppendConsoleEntry(ConsoleEntry.Notice(dropped == 1
                ? "1 entry dropped"
                : dropped + " entries dropped"));
        }

        private static int DroppedBetween(ulong previousId, ulong nextId)
        {
            // id 0 means nothing has been read yet; a jump from there is history, not loss.
            if (previousId == 0 || nextId <= previousId) return 0;
            ulong gap = nextId - previousId - 1;
            return gap > int.MaxValue ? int.MaxValue : (int)gap;
        }

        private void ShowErrorReports(IEnumerable<ScriptErrorInfo> reports)
        {
            var list = reports?.Where(report => report != null).ToList();
            if (list == null || list.Count == 0) return;
            // Persist first: errors.log must receive the report even when the UI
            // console is disabled or the window is already gone.
            ScriptErrorLog.Write(list);
            if (IsDisposed) return;
            if (InvokeRequired)
            {
                try { BeginInvoke(new Action(() => ShowErrorReports(list))); }
                catch (ObjectDisposedException) { }
                catch (InvalidOperationException ex)
                {
                    Trace.TraceWarning("Script error could not be dispatched to the console: {0}", ex.Message);
                }
                return;
            }
            ShowExecutionConsoleIfEnabled(false);
            foreach (var report in list)
                AppendConsoleEntry(ConsoleEntry.FromReport(report));
        }

        private static bool IsQueueAcknowledgement(string output)
        {
            if (string.IsNullOrWhiteSpace(output)) return true;
            string trimmed = output.Trim();
            if (trimmed.Length >= 2 && trimmed[0] == '"' && trimmed[trimmed.Length - 1] == '"')
                trimmed = trimmed.Substring(1, trimmed.Length - 2).Trim();
            return string.Equals(trimmed, "queued", StringComparison.OrdinalIgnoreCase);
        }

        private void AppendExecutionOutput(int pid, BackendExecutionResult result)
        {
            if (result == null) return;
            string raw = result.Output;
            if (string.IsNullOrWhiteSpace(raw) || IsQueueAcknowledgement(raw)) return;
            AppendConsoleEntry(ConsoleEntry.Output(pid, raw));
        }

        private void AppendConsoleEntry(ConsoleEntry entry)
        {
            if (entry == null || closing || IsDisposed) return;
            if (!GlobalVariables.ConsoleEnabled)
            {
                // Error entries are persisted by ShowErrorReports before this point;
                // everything else is intentionally not shown while the console is off.
                return;
            }
            if (!IsHandleCreated) return;
            if (InvokeRequired)
            {
                try { BeginInvoke(new Action(() => AppendConsoleEntry(entry))); }
                catch (ObjectDisposedException) { }
                catch (InvalidOperationException ex)
                {
                    Trace.TraceWarning("Console entry could not be dispatched: {0}", ex.Message);
                }
                return;
            }
            if (IsDisposed || closing || !GlobalVariables.ConsoleEnabled) return;
            try
            {
                var console = executionConsole;
                if (console == null || console.IsDisposed || !console.AppendEntry(entry))
                {
                    QueueConsoleEntry(entry);
                }
            }
            catch (ObjectDisposedException) { QueueConsoleEntry(entry); }
            catch (InvalidOperationException) { QueueConsoleEntry(entry); }
        }

        private void QueueConsoleEntry(ConsoleEntry entry)
        {
            if (entry == null) return;
            lock (pendingConsoleEntries)
            {
                if (pendingConsoleEntries.Count >= MaxPendingConsoleEntries)
                {
                    pendingConsoleEntries.RemoveAt(0);
                    pendingConsoleEntriesDropped++;
                }
                pendingConsoleEntries.Add(entry);
            }
        }

        private void FlushPendingConsoleEntries(ExecutionConsoleForm console)
        {
            if (console == null) return;
            List<ConsoleEntry> pending;
            int dropped;
            lock (pendingConsoleEntries)
            {
                dropped = pendingConsoleEntriesDropped;
                pendingConsoleEntriesDropped = 0;
                pending = new List<ConsoleEntry>(pendingConsoleEntries);
                pendingConsoleEntries.Clear();
            }
            if (dropped > 0)
            {
                var notice = ConsoleEntry.Notice(dropped == 1
                    ? "1 entry dropped"
                    : dropped + " entries dropped");
                if (!console.AppendEntry(notice))
                {
                    lock (pendingConsoleEntries) pendingConsoleEntriesDropped += dropped;
                }
            }
            for (int index = 0; index < pending.Count; index++)
            {
                if (console.AppendEntry(pending[index])) continue;
                for (int rest = index; rest < pending.Count; rest++)
                    QueueConsoleEntry(pending[rest]);
                break;
            }
        }

        private ExecutionConsoleForm EnsureExecutionConsole()
        {
            if (closing || IsDisposed) return null;
            if (executionConsole == null || executionConsole.IsDisposed)
            {
                executionConsole = new ExecutionConsoleForm();
                FlushPendingConsoleEntries(executionConsole);
            }
            return executionConsole;
        }

        private void ShowExecutionConsoleIfEnabled(bool activate)
        {
            if (closing || IsDisposed || !GlobalVariables.ConsoleEnabled) return;
            if (!IsHandleCreated) return;
            if (InvokeRequired)
            {
                try { BeginInvoke(new Action(() => ShowExecutionConsoleIfEnabled(activate))); }
                catch (ObjectDisposedException) { }
                catch (InvalidOperationException ex)
                {
                    Trace.TraceWarning("Console window could not be dispatched: {0}", ex.Message);
                }
                return;
            }
            if (closing || IsDisposed || !GlobalVariables.ConsoleEnabled) return;
            try
            {
                var console = EnsureExecutionConsole();
                if (console == null) return;
                console.TopMost = GlobalVariables.TopMostGlobal;
                if (!console.Visible) console.Show(this);
                if (activate)
                {
                    console.BringToFront();
                    console.Activate();
                }
            }
            catch (ObjectDisposedException) { }
            catch (InvalidOperationException ex)
            {
                Trace.TraceWarning("Console window could not be shown: {0}", ex.Message);
            }
        }

        private void ApplyConsoleEnabled(bool enabled)
        {
            if (IsDisposed || closing) return;
            if (InvokeRequired)
            {
                try { BeginInvoke(new Action(() => ApplyConsoleEnabled(enabled))); }
                catch (ObjectDisposedException) { }
                catch (InvalidOperationException ex)
                {
                    Trace.TraceWarning("Console toggle could not be dispatched: {0}", ex.Message);
                }
                return;
            }
            if (IsDisposed || closing) return;
            if (enabled)
                ShowExecutionConsoleIfEnabled(true);
            else
                DisposeExecutionConsole();
            SyncOptionsConsoleEnabled(enabled);
            _ = PushConsoleEnabledAsync(enabled);
        }

        private async Task PushConsoleEnabledAsync(bool enabled)
        {
            try
            {
                if (backend == null) return;
                var pids = GlobalVariables.ExecutionPIDS
                    .Where(entry => entry.Value && int.TryParse(entry.Key, out _))
                    .Select(entry => int.Parse(entry.Key)).ToArray();
                foreach (var pid in pids)
                    await backend.SetConsoleEnabledAsync(pid, enabled).ConfigureAwait(false);
            }
            catch (Exception ex)
            {
                Trace.TraceWarning("Console state could not be pushed to the executor: {0}", ex.Message);
            }
        }

        private void SyncOptionsConsoleEnabled(bool enabled)
        {
            if (optionsFormInstance != null && !optionsFormInstance.IsDisposed)
                optionsFormInstance.SyncConsoleEnabled(enabled);
        }

        private void ClearExecutionConsoleLog()
        {
            if (IsDisposed || closing) return;
            if (InvokeRequired)
            {
                try { BeginInvoke(new Action(ClearExecutionConsoleLog)); }
                catch (ObjectDisposedException) { }
                catch (InvalidOperationException ex)
                {
                    Trace.TraceWarning("Console clear could not be dispatched: {0}", ex.Message);
                }
                return;
            }
            try
            {
                lock (pendingConsoleEntries)
                {
                    pendingConsoleEntries.Clear();
                    pendingConsoleEntriesDropped = 0;
                }
                executionConsole?.ClearLog();
            }
            catch (ObjectDisposedException) { }
            catch (InvalidOperationException ex)
            {
                Trace.TraceWarning("Console could not be cleared: {0}", ex.Message);
            }
        }

        private void DisposeExecutionConsole()
        {
            var console = executionConsole;
            executionConsole = null;
            if (console == null) return;
            try { console.Dispose(); }
            catch (ObjectDisposedException) { }
            catch (InvalidOperationException ex)
            {
                Trace.TraceWarning("Console window could not be disposed: {0}", ex.Message);
            }
        }

        private void SetExecuteButtonEnabled(bool enabled)
        {
            if (IsDisposed || !IsHandleCreated) return;
            if (InvokeRequired)
            {
                try { BeginInvoke(new Action(() => SetExecuteButtonEnabled(enabled))); }
                catch (ObjectDisposedException) { }
                catch (InvalidOperationException ex)
                {
                    Trace.TraceWarning("Execute button state could not be dispatched: {0}", ex.Message);
                }
            }
            else
                Execute.Enabled = enabled;
        }
    }
}
