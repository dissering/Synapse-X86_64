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
            RefreshAttachedClients();
        }

        private void StopClientRefresh()
        {
            clientRefreshTimer?.Stop();
            clientRefreshTimer?.Dispose();
            clientRefreshTimer = null;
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

                var errors = new List<string>();
                foreach (var pid in selected)
                {
                    try
                    {
                        var result = await Backend.ExecuteAsync(pid, source);
                        if (result.Success) continue;
                        var reason = string.IsNullOrWhiteSpace(result.Output)
                            ? result.Message : result.Output;
                        errors.Add($"PID {pid}: {reason}");
                    }
                    catch (Exception ex)
                    {
                        errors.Add($"PID {pid}: {ex.Message}");
                    }
                }
                if (errors.Count > 0)
                    MessageBox.Show(string.Join(Environment.NewLine, errors), "Synapse X",
                                    MessageBoxButtons.OK, MessageBoxIcon.Error);
                return errors.Count == 0;
            }
            finally
            {
                try { SetExecuteButtonEnabled(true); }
                finally { executionGate.Release(); }
            }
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
