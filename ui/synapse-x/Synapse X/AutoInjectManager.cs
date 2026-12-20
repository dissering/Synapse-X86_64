using System;
using System.Linq;
using System.Threading.Tasks;

namespace Synapse_X
{
                                                                   
    public static class AutoInjectManager
    {
        private static readonly object Sync = new object();
        private static SynapseX form;
        private static ExecutorBackendService subscribedBackend;

        public static string LastError { get; private set; } = "";
        public static event Action<string> Error;

        public static void Initialize(SynapseX owner)
        {
            lock (Sync)
            {
                if (subscribedBackend != null)
                    subscribedBackend.StatusChanged -= BackendStatusChanged;
                subscribedBackend = null;
                form = owner;
            }
        }

        public static void StartAutoInjectTask()
        {
            try
            {
                ExecutorBackendService backend;
                lock (Sync)
                {
                    if (form == null) throw new InvalidOperationException("Auto inject has no form owner.");
                    backend = form.Backend;
                    if (!ReferenceEquals(subscribedBackend, backend))
                    {
                        if (subscribedBackend != null)
                            subscribedBackend.StatusChanged -= BackendStatusChanged;
                        subscribedBackend = backend;
                        backend.StatusChanged += BackendStatusChanged;
                    }
                }
                backend.StartAutoInject();
                LastError = "";
            }
            catch (Exception exception) { ReportError(exception.Message); }
        }

        public static void StopAutoInjectTask() => _ = StopAutoInjectTaskAsync();

        public static async Task StopAutoInjectTaskAsync()
        {
            ExecutorBackendService backend;
            lock (Sync) backend = subscribedBackend;
            if (backend == null) return;
            try { await backend.StopAutoInjectAsync().ConfigureAwait(false); }
            catch (Exception exception) { ReportError(exception.Message); }
        }

        private static void BackendStatusChanged(object sender, BackendStatusEventArgs eventArgs)
        {
            SynapseX owner;
            lock (Sync) owner = form;
            if (owner == null || owner.IsDisposed || !owner.IsHandleCreated) return;
            try
            {
                owner.BeginInvoke(new Action(() =>
                {
                    if (owner.IsDisposed) return;
                    var key = eventArgs.Status.Pid.ToString();
                    if (eventArgs.Status.State == BackendState.Attached)
                    {
                        if (!GlobalVariables.ExecutionPIDS.ContainsKey(key))
                        {
                            var alreadySelected = GlobalVariables.ExecutionPIDS.Values.Any(value => value);
                            GlobalVariables.UpdateExecutionPIDS(key, !alreadySelected);
                        }
                    }
                    else
                        GlobalVariables.RemoveExecutionPID(key);
                }));
            }
            catch (InvalidOperationException) {                            }
        }

        private static void ReportError(string message)
        {
            LastError = message;
            try { Error?.Invoke(message); }
            catch (Exception) {                                            }
        }
    }
}
