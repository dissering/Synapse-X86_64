using System;
using System.Collections.Generic;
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
        private readonly Dictionary<int, ulong> lastScriptErrorIds = new Dictionary<int, ulong>();
        private ScriptErrorConsole scriptErrorConsole;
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
            if (IsDisposed || !IsHandleCreated) return;
            BeginInvoke(new Action(() =>
            {
                if (IsDisposed) return;
                if (e.Status.State == BackendState.Attached)
                    AddToExecutionPIDS(e.Status.Pid);
                else if (e.Status.State == BackendState.Failed)
                    RemoveFromExecutionPIDS(e.Status.Pid);
                UpdateAttachButtonState();
            }));
        }

        private void StartClientRefresh()
        {
            if (clientRefreshTimer != null) return;
            clientRefreshTimer = new System.Windows.Forms.Timer { Interval = 2000 };
            clientRefreshTimer.Tick += (_, _) => RefreshAttachedClients();
            clientRefreshTimer.Start();
            scriptErrorTimer = new System.Windows.Forms.Timer { Interval = 750 };
            scriptErrorTimer.Tick += async (_, _) => await PollScriptErrorsAsync();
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
                        removedSelected |= GlobalVariables.ExecutionPIDS[pid];
                        GlobalVariables.RemoveExecutionPID(pid);
                        if (int.TryParse(pid, out var removedPid))
                            lock (lastScriptErrorIds) lastScriptErrorIds.Remove(removedPid);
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
            catch (Exception)
            {
                                                                             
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
            catch (Exception)
            {
                                                                             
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
                        if (result.Success) continue;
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
                var selected = GlobalVariables.ExecutionPIDS
                    .Where(entry => entry.Value && int.TryParse(entry.Key, out _))
                    .Select(entry => int.Parse(entry.Key)).ToArray();
                if (selected.Length == 0) return;
                var reports = new List<ScriptErrorInfo>();
                foreach (var pid in selected)
                {
                    ulong lastId;
                    lock (lastScriptErrorIds)
                    {
                        lastScriptErrorIds.TryGetValue(pid, out lastId);
                    }
                    var batch = await Backend.PollScriptErrorsAsync(pid, lastId);
                    if (batch.Count == 0) continue;
                    ulong newest = lastId;
                    foreach (var report in batch)
                    {
                        reports.Add(report);
                        if (report.Id > newest) newest = report.Id;
                    }
                    lock (lastScriptErrorIds) lastScriptErrorIds[pid] = newest;
                }
                if (reports.Count > 0) ShowErrorReports(reports);
            }
            catch (Exception) { }
            finally { scriptErrorPollRunning = false; }
        }

        private void ShowErrorReports(IEnumerable<ScriptErrorInfo> reports)
        {
            var list = reports?.Where(report => report != null).ToList();
            if (list == null || list.Count == 0) return;
            if (IsDisposed) return;
            if (InvokeRequired)
            {
                BeginInvoke(new Action(() => ShowErrorReports(list)));
                return;
            }
            ScriptErrorLog.Write(list);
            if (scriptErrorConsole == null || scriptErrorConsole.IsDisposed)
                scriptErrorConsole = new ScriptErrorConsole();
            scriptErrorConsole.AppendReports(list);
            if (!scriptErrorConsole.Visible) scriptErrorConsole.Show(this);
            scriptErrorConsole.BringToFront();
        }

        private void DisposeErrorConsole()
        {
            if (scriptErrorConsole == null) return;
            try { scriptErrorConsole.Dispose(); }
            catch (ObjectDisposedException) { }
            scriptErrorConsole = null;
        }

        private void SetExecuteButtonEnabled(bool enabled)
        {
            if (IsDisposed || !IsHandleCreated) return;
            if (InvokeRequired)
                BeginInvoke(new Action(() => SetExecuteButtonEnabled(enabled)));
            else
                Execute.Enabled = enabled;
        }
    }
}
