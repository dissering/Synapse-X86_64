using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.IO;
using System.Linq;
using System.Text;
using System.Windows.Forms;

namespace Synapse_X
{
    public enum ScriptErrorKind
    {
        Syntax,
        Runtime,
        Timeout,
        Environment,
        Internal
    }

    public sealed class ScriptErrorInfo
    {
        public int Pid { get; set; }
        public ulong Id { get; set; }
        public ScriptErrorKind Kind { get; set; }
        public string Source { get; set; } = "Synapse X User Script";
        public string Message { get; set; } = "";
        public string Traceback { get; set; } = "";
        public DateTime TimestampUtc { get; set; } = DateTime.UtcNow;

        public static string KindLabel(ScriptErrorKind kind)
        {
            switch (kind)
            {
                case ScriptErrorKind.Syntax: return "Syntax Error";
                case ScriptErrorKind.Runtime: return "Runtime Error";
                case ScriptErrorKind.Timeout: return "Execution Timed Out";
                case ScriptErrorKind.Environment: return "Environment Error";
                default: return "Internal Executor Error";
            }
        }

        public string FormatReport()
        {
            var builder = new StringBuilder();
            builder.Append('[').Append(TimestampUtc.ToString("yyyy-MM-dd HH:mm:ss")).Append(" UTC] ")
                .Append("PID ").Append(Pid).Append(" - ").Append(KindLabel(Kind));
            if (!string.IsNullOrWhiteSpace(Source)) builder.Append(" (").Append(Source.Trim()).Append(')');
            builder.AppendLine();
            builder.Append("  ").AppendLine(Message ?? "");
            if (!string.IsNullOrWhiteSpace(Traceback) &&
                !string.Equals(Traceback.Trim(), (Message ?? "").Trim(), StringComparison.Ordinal))
            {
                foreach (var line in Traceback.Replace("\r\n", "\n").Split('\n'))
                {
                    builder.Append("    ").AppendLine(line);
                }
            }
            return builder.ToString();
        }

        public static ScriptErrorInfo FromExecutionFailure(int pid, string output, string fallbackMessage)
        {
            string text = (output ?? "").Replace("\r\n", "\n").Trim();
            if (text.StartsWith("[Synapse X]", StringComparison.Ordinal))
            {
                var parsed = ParseReport(pid, text);
                if (parsed != null) return parsed;
            }
            return new ScriptErrorInfo
            {
                Pid = pid,
                Kind = string.IsNullOrWhiteSpace(text) ? ScriptErrorKind.Internal : ScriptErrorKind.Runtime,
                Message = string.IsNullOrWhiteSpace(text) ? (fallbackMessage ?? "Execution failed.") : text,
                Traceback = ""
            };
        }

        public static ScriptErrorInfo FromException(int pid, Exception exception)
        {
            return new ScriptErrorInfo
            {
                Pid = pid,
                Kind = ScriptErrorKind.Internal,
                Source = "Synapse X UI",
                Message = exception?.Message ?? "Unknown UI error.",
                Traceback = exception?.ToString() ?? ""
            };
        }

        private static ScriptErrorInfo ParseReport(int pid, string text)
        {
            string[] lines = text.Split('\n');
            var info = new ScriptErrorInfo { Pid = pid };
            bool sawHeader = false;
            var message = new List<string>();
            var traceback = new List<string>();
            bool inMessage = false;
            bool inTraceback = false;
            for (int index = 0; index < lines.Length; index++)
            {
                string line = lines[index];
                if (index == 0 && line.StartsWith("[Synapse X]", StringComparison.Ordinal))
                {
                    sawHeader = true;
                    continue;
                }
                if (line.StartsWith("Kind:", StringComparison.Ordinal))
                {
                    info.Kind = ParseKind(line.Substring("Kind:".Length).Trim());
                    continue;
                }
                if (line.StartsWith("Source:", StringComparison.Ordinal))
                {
                    info.Source = line.Substring("Source:".Length).Trim();
                    continue;
                }
                if (line.StartsWith("Message:", StringComparison.Ordinal))
                {
                    inMessage = true;
                    inTraceback = false;
                    message.Add(line.Substring("Message:".Length).TrimStart());
                    continue;
                }
                if (line == "Traceback:")
                {
                    inMessage = false;
                    inTraceback = true;
                    continue;
                }
                if (inMessage) message.Add(line);
                else if (inTraceback) traceback.Add(line);
            }
            if (!sawHeader) return null;
            info.Message = string.Join("\n", message).Trim();
            if (info.Message.Length == 0) info.Message = "Script failed without an error message.";
            info.Traceback = string.Join("\n", traceback).Trim();
            return info;
        }

        private static ScriptErrorKind ParseKind(string label)
        {
            switch ((label ?? "").Trim().ToLowerInvariant())
            {
                case "syntax": return ScriptErrorKind.Syntax;
                case "runtime": return ScriptErrorKind.Runtime;
                case "timeout": return ScriptErrorKind.Timeout;
                case "environment": return ScriptErrorKind.Environment;
                default: return ScriptErrorKind.Internal;
            }
        }
    }

    internal static class ScriptErrorLog
    {
        private const long MaxLogBytes = 2 * 1024 * 1024;
        private static readonly object Sync = new object();

        internal static string LogPath => Path.Combine(UserDataPaths.Root, "errors.log");

        internal static void Write(IEnumerable<ScriptErrorInfo> errors)
        {
            var list = errors?.Where(error => error != null).ToList();
            if (list == null || list.Count == 0) return;
            lock (Sync)
            {
                try
                {
                    UserDataPaths.Initialize();
                    string path = LogPath;
                    if (File.Exists(path) && new FileInfo(path).Length > MaxLogBytes)
                    {
                        string oldPath = path + ".old";
                        if (File.Exists(oldPath)) File.Delete(oldPath);
                        File.Move(path, oldPath);
                    }
                    var builder = new StringBuilder();
                    foreach (var error in list)
                    {
                        string report = error.FormatReport();
                        builder.AppendLine(report);
                        Trace.TraceError("{0}", report);
                    }
                    File.AppendAllText(path, builder.ToString(), new UTF8Encoding(false));
                }
                catch (Exception ex)
                {
                    // The console append path must still run when the forensic
                    // log cannot be written, so never let this escape.
                    Trace.TraceWarning("Script error log could not be written: {0}", ex.Message);
                }
            }
        }
    }

    internal sealed class ScriptErrorConsole : Form
    {
        private const int MaxDisplayedCharacters = 400000;
        private readonly TextBox output;

        internal ScriptErrorConsole()
        {
            Text = "Synapse X - Script Errors";
            StartPosition = FormStartPosition.CenterParent;
            Size = new Size(820, 440);
            MinimumSize = new Size(520, 280);
            BackColor = Color.FromArgb(30, 30, 30);
            ForeColor = Color.Gainsboro;
            Font = new Font("Segoe UI", 9F);

            output = new TextBox
            {
                Multiline = true,
                ReadOnly = true,
                ScrollBars = ScrollBars.Both,
                WordWrap = false,
                Dock = DockStyle.Fill,
                BackColor = Color.FromArgb(20, 20, 20),
                ForeColor = Color.FromArgb(230, 230, 230),
                BorderStyle = BorderStyle.FixedSingle,
                Font = new Font("Consolas", 9F)
            };

            var buttons = new FlowLayoutPanel
            {
                Dock = DockStyle.Bottom,
                FlowDirection = FlowDirection.RightToLeft,
                Height = 40,
                Padding = new Padding(8, 6, 8, 6),
                BackColor = Color.FromArgb(40, 40, 40)
            };
            var closeButton = new Button { Text = "Close", Width = 84, Height = 26, FlatStyle = FlatStyle.Flat };
            var clearButton = new Button { Text = "Clear", Width = 84, Height = 26, FlatStyle = FlatStyle.Flat };
            var copyButton = new Button { Text = "Copy All", Width = 92, Height = 26, FlatStyle = FlatStyle.Flat };
            closeButton.Click += (_, _) => Hide();
            clearButton.Click += (_, _) => ClearReports();
            copyButton.Click += (_, _) => CopyReports();
            buttons.Controls.Add(closeButton);
            buttons.Controls.Add(clearButton);
            buttons.Controls.Add(copyButton);

            Controls.Add(output);
            Controls.Add(buttons);
        }

        protected override void OnFormClosing(FormClosingEventArgs e)
        {
            if (e.CloseReason == CloseReason.UserClosing)
            {
                e.Cancel = true;
                Hide();
                return;
            }
            base.OnFormClosing(e);
        }

        internal void AppendReports(IEnumerable<ScriptErrorInfo> errors)
        {
            var list = errors?.Where(error => error != null).ToList();
            if (list == null || list.Count == 0) return;
            var addition = new StringBuilder();
            foreach (var error in list) addition.AppendLine(error.FormatReport());
            AppendText(addition.ToString());
        }

        private void AppendText(string text)
        {
            if (string.IsNullOrEmpty(text) || output == null || output.IsDisposed) return;
            if (output.TextLength + text.Length > MaxDisplayedCharacters)
            {
                int keep = Math.Max(MaxDisplayedCharacters / 2, MaxDisplayedCharacters - text.Length);
                if (output.TextLength > keep)
                {
                    output.Select(output.TextLength - keep, keep);
                    output.SelectedText = "";
                }
            }
            output.AppendText(text);
            if (!output.IsDisposed)
            {
                output.SelectionStart = output.TextLength;
                output.ScrollToCaret();
            }
        }

        private void ClearReports()
        {
            output.Clear();
        }

        private void CopyReports()
        {
            if (string.IsNullOrEmpty(output.Text)) return;
            try { Clipboard.SetText(output.Text); }
            catch (System.Runtime.InteropServices.ExternalException ex)
            {
                Trace.TraceWarning("Script errors could not be copied: {0}", ex.Message);
            }
        }
    }
}
