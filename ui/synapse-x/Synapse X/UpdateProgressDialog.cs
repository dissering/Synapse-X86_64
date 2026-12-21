using System;
using System.Drawing;
using System.Windows.Forms;

namespace Synapse_X
{
    // Compact progress window shown while an update downloads. It mirrors the
    // main UI palette and switches from a marquee bar to a percentage bar once
    // the asset size is known.
    internal sealed class UpdateProgressDialog : Form
    {
        private static readonly Color ShellColor = Color.FromArgb(51, 51, 51);
        private static readonly Color PanelColor = Color.FromArgb(30, 30, 30);
        private static readonly Color TextColor = Color.FromArgb(230, 230, 230);
        private static readonly Color HintColor = Color.FromArgb(146, 146, 146);

        private readonly Label statusLabel;
        private readonly Label detailLabel;
        private readonly ProgressBar progressBar;
        private readonly System.Threading.CancellationTokenSource cancellation = new System.Threading.CancellationTokenSource();

        internal System.Threading.CancellationToken Token => cancellation.Token;

        internal UpdateProgressDialog()
        {
            Name = "UpdateProgress";
            Text = "Synapse X Update";
            FormBorderStyle = FormBorderStyle.FixedDialog;
            StartPosition = FormStartPosition.CenterParent;
            MaximizeBox = false;
            MinimizeBox = false;
            ShowInTaskbar = false;
            ClientSize = new Size(430, 132);
            BackColor = ShellColor;
            ForeColor = TextColor;
            Font = new Font("Segoe UI", 9F);

            var panel = new Panel
            {
                Location = new Point(12, 12),
                Size = new Size(ClientSize.Width - 24, ClientSize.Height - 24),
                BackColor = PanelColor,
            };

            statusLabel = new Label
            {
                Location = new Point(14, 12),
                Size = new Size(panel.Width - 28, 20),
                Text = "Downloading Synapse X update...",
                ForeColor = TextColor,
                Font = new Font("Segoe UI Semibold", 9.5F, FontStyle.Bold),
                BackColor = Color.Transparent,
            };

            detailLabel = new Label
            {
                Location = new Point(14, 34),
                Size = new Size(panel.Width - 28, 18),
                Text = "Contacting release server",
                ForeColor = HintColor,
                BackColor = Color.Transparent,
            };

            progressBar = new ProgressBar
            {
                Location = new Point(14, 58),
                Size = new Size(panel.Width - 28, 20),
                Style = ProgressBarStyle.Marquee,
                MarqueeAnimationSpeed = 30,
                Maximum = 100,
            };

            var cancelButton = new Button
            {
                Text = "Cancel",
                Location = new Point(panel.Width - 14 - 84, 88),
                Size = new Size(84, 26),
                FlatStyle = FlatStyle.Flat,
                BackColor = Color.FromArgb(61, 61, 61),
                ForeColor = Color.White,
                UseVisualStyleBackColor = false,
            };
            cancelButton.FlatAppearance.BorderSize = 0;
            cancelButton.Click += (_, _) =>
            {
                cancellation.Cancel();
                Close();
            };

            panel.Controls.Add(statusLabel);
            panel.Controls.Add(detailLabel);
            panel.Controls.Add(progressBar);
            panel.Controls.Add(cancelButton);
            Controls.Add(panel);
        }

        internal void Report(long received, long total)
        {
            if (IsDisposed) return;
            if (InvokeRequired)
            {
                try { BeginInvoke(new Action<long, long>(Report), received, total); }
                catch (ObjectDisposedException) { }
                catch (InvalidOperationException) { }
                return;
            }
            if (total > 0)
            {
                if (progressBar.Style != ProgressBarStyle.Continuous)
                    progressBar.Style = ProgressBarStyle.Continuous;
                int percent = (int)Math.Max(0, Math.Min(100, received * 100 / total));
                progressBar.Value = percent;
                detailLabel.Text = string.Format("{0:0.0} MB of {1:0.0} MB ({2}%)",
                    received / 1048576.0, total / 1048576.0, percent);
            }
            else
            {
                detailLabel.Text = string.Format("{0:0.0} MB downloaded", received / 1048576.0);
            }
        }

        protected override void Dispose(bool disposing)
        {
            if (disposing)
            {
                cancellation.Cancel();
                cancellation.Dispose();
            }
            base.Dispose(disposing);
        }

        internal void Fail(string message)
        {
            if (IsDisposed) return;
            statusLabel.Text = "Update failed";
            detailLabel.Text = message ?? "The update could not be installed.";
            progressBar.Style = ProgressBarStyle.Continuous;
            progressBar.Value = 0;
        }
    }
}
