using System;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Threading;
using System.Windows.Forms;
using Timer = System.Windows.Forms.Timer;

namespace Synapse_X
{
    // The OS progress bar is painted by the system theme, so on a dark shell it
    // always comes out light. This control draws the same information itself.
    internal sealed class DarkProgressBar : Control
    {
        private static readonly Color TrackColor = Color.FromArgb(20, 20, 20);
        private static readonly Color FillColor = Color.FromArgb(86, 130, 168);
        private static readonly Color BorderColor = Color.FromArgb(61, 61, 61);

        private readonly Timer marqueeTimer;
        private int marqueeOffset;
        private int value;
        private int maximum = 100;
        private bool marquee = true;

        internal DarkProgressBar()
        {
            SetStyle(ControlStyles.AllPaintingInWmPaint | ControlStyles.OptimizedDoubleBuffer |
                     ControlStyles.UserPaint | ControlStyles.ResizeRedraw, true);
            BackColor = TrackColor;
            marqueeTimer = new Timer { Interval = 30 };
            marqueeTimer.Tick += (sender, args) =>
            {
                marqueeOffset += 4;
                Invalidate();
            };
            marqueeTimer.Start();
        }

        internal bool Marquee
        {
            get { return marquee; }
            set
            {
                if (marquee == value) return;
                marquee = value;
                if (value) marqueeTimer.Start();
                else marqueeTimer.Stop();
                Invalidate();
            }
        }

        internal int Maximum
        {
            get { return maximum; }
            set
            {
                maximum = Math.Max(1, value);
                if (this.value > maximum) this.value = maximum;
                Invalidate();
            }
        }

        internal int Value
        {
            get { return value; }
            set
            {
                int clamped = Math.Max(0, Math.Min(value, maximum));
                if (clamped == this.value) return;
                this.value = clamped;
                Invalidate();
            }
        }

        private int SegmentWidth
        {
            get { return Math.Max(24, Width / 4); }
        }

        protected override void OnPaint(PaintEventArgs e)
        {
            Graphics graphics = e.Graphics;
            var frame = new Rectangle(0, 0, Width - 1, Height - 1);
            using (var brush = new SolidBrush(TrackColor))
                graphics.FillRectangle(brush, frame);
            using (var pen = new Pen(BorderColor))
                graphics.DrawRectangle(pen, frame);

            var inner = new Rectangle(2, 2, Width - 4, Height - 4);
            if (inner.Width <= 0 || inner.Height <= 0) return;

            if (marquee)
            {
                int segment = SegmentWidth;
                int span = inner.Width + segment;
                int x = inner.X + (marqueeOffset % Math.Max(1, span)) - segment;
                GraphicsState state = graphics.Save();
                graphics.SetClip(inner);
                using (var brush = new SolidBrush(FillColor))
                    graphics.FillRectangle(brush, new Rectangle(x, inner.Y, segment, inner.Height));
                graphics.Restore(state);
            }
            else
            {
                int filled = (int)((long)inner.Width * value / maximum);
                if (filled > 0)
                    using (var brush = new SolidBrush(FillColor))
                        graphics.FillRectangle(brush, new Rectangle(inner.X, inner.Y, filled, inner.Height));
            }
        }

        protected override void Dispose(bool disposing)
        {
            if (disposing)
            {
                marqueeTimer.Stop();
                marqueeTimer.Dispose();
            }
            base.Dispose(disposing);
        }
    }

    // Compact progress window shown while an update downloads. Chrome and
    // palette match ExecutionConsoleForm; the bar switches from marquee to a
    // percentage once the asset size is known.
    internal sealed class UpdateProgressDialog : Form
    {
        private const int BorderWidth = 6;

        private const int HTLEFT = 10;
        private const int HTRIGHT = 11;
        private const int HTTOP = 12;
        private const int HTTOPLEFT = 13;
        private const int HTTOPRIGHT = 14;
        private const int HTBOTTOM = 15;
        private const int HTBOTTOMLEFT = 16;
        private const int HTBOTTOMRIGHT = 17;

        private static readonly Color ShellColor = Color.FromArgb(51, 51, 51);
        private static readonly Color TopBarColor = Color.FromArgb(61, 61, 61);
        private static readonly Color PanelColor = Color.FromArgb(30, 30, 30);
        private static readonly Color TextColor = Color.FromArgb(230, 230, 230);
        private static readonly Color HintColor = Color.FromArgb(146, 146, 146);
        private static readonly Color ButtonHoverColor = Color.FromArgb(44, 61, 80);
        private static readonly Color ButtonClickColor = Color.FromArgb(54, 72, 88);

        private readonly Label statusLabel;
        private readonly Label detailLabel;
        private readonly DarkProgressBar progressBar;
        private readonly CancellationTokenSource cancellation = new CancellationTokenSource();
        private bool topBarMouseDown;
        private Point dragOffset;

        internal CancellationToken Token => cancellation.Token;

        internal UpdateProgressDialog()
        {
            Name = "UpdateProgress";
            Text = "Synapse X Update";
            FormBorderStyle = FormBorderStyle.None;
            StartPosition = FormStartPosition.CenterParent;
            MaximizeBox = false;
            MinimizeBox = false;
            ShowInTaskbar = false;
            ClientSize = new Size(430, 180);
            MinimumSize = new Size(360, 160);
            BackColor = ShellColor;
            ForeColor = TextColor;
            Font = new Font("Segoe UI", 9F);
            AutoScaleDimensions = new SizeF(7F, 15F);
            AutoScaleMode = AutoScaleMode.Font;
            try
            {
                var icon = System.Drawing.Icon.ExtractAssociatedIcon(Application.ExecutablePath);
                if (icon != null) Icon = icon;
            }
            catch (Exception) { }

            var topBar = new Panel
            {
                Name = "TopBar",
                Dock = DockStyle.Top,
                Size = new Size(ClientSize.Width, 31),
                BackColor = TopBarColor
            };

            var logo = new PictureBox
            {
                Name = "Logo",
                Location = new Point(4, 4),
                Size = new Size(23, 23),
                BackColor = Color.Transparent,
                BackgroundImage = global::Synapse_X.Properties.Resources.syn2_JoE_icon,
                BackgroundImageLayout = ImageLayout.Stretch,
                TabStop = false
            };

            var titleLabel = new Label
            {
                Name = "synlabel",
                Text = "Synapse X - Update",
                Anchor = AnchorStyles.Top | AnchorStyles.Left | AnchorStyles.Right,
                Location = new Point(33, 0),
                Size = new Size(ClientSize.Width - 66, 31),
                BackColor = Color.Transparent,
                Font = new Font("Segoe UI Semibold", 9.5F, FontStyle.Bold, GraphicsUnit.Point),
                ForeColor = Color.White,
                TextAlign = ContentAlignment.MiddleCenter
            };

            topBar.MouseDown += TopBar_MouseDown;
            topBar.MouseMove += TopBar_MouseMove;
            topBar.MouseUp += TopBar_MouseUp;
            titleLabel.MouseDown += TopBar_MouseDown;
            titleLabel.MouseMove += TopBar_MouseMove;
            titleLabel.MouseUp += TopBar_MouseUp;

            var closeButton = new Button
            {
                Text = "X",
                Location = new Point(ClientSize.Width - 20, 0),
                Size = new Size(20, 23),
                Anchor = AnchorStyles.Top | AnchorStyles.Right,
                BackColor = Color.Transparent,
                ForeColor = Color.White,
                FlatStyle = FlatStyle.Flat,
                UseVisualStyleBackColor = false,
                Font = new Font("Segoe UI", 8.25F, FontStyle.Regular, GraphicsUnit.Point)
            };
            closeButton.FlatAppearance.BorderSize = 0;
            closeButton.FlatAppearance.MouseOverBackColor = ButtonHoverColor;
            closeButton.FlatAppearance.MouseDownBackColor = ButtonClickColor;
            closeButton.MouseEnter += FlatButton_MouseEnter;
            closeButton.MouseLeave += FlatButton_MouseLeave;
            closeButton.Click += (_, _) =>
            {
                cancellation.Cancel();
                Close();
            };

            topBar.Controls.Add(closeButton);
            topBar.Controls.Add(titleLabel);
            topBar.Controls.Add(logo);

            var mainPanel = new Panel
            {
                Name = "mainPanel",
                Location = new Point(12, 37),
                Size = new Size(ClientSize.Width - 24, ClientSize.Height - 49),
                BackColor = PanelColor,
                Anchor = AnchorStyles.Top | AnchorStyles.Bottom | AnchorStyles.Left | AnchorStyles.Right
            };

            statusLabel = new Label
            {
                Location = new Point(14, 12),
                Size = new Size(mainPanel.Width - 28, 20),
                Anchor = AnchorStyles.Top | AnchorStyles.Left | AnchorStyles.Right,
                Text = "Downloading Synapse X update...",
                ForeColor = TextColor,
                Font = new Font("Segoe UI Semibold", 9.5F, FontStyle.Bold),
                BackColor = Color.Transparent
            };

            detailLabel = new Label
            {
                Location = new Point(14, 34),
                Size = new Size(mainPanel.Width - 28, 18),
                Anchor = AnchorStyles.Top | AnchorStyles.Left | AnchorStyles.Right,
                Text = "Contacting release server",
                ForeColor = HintColor,
                BackColor = Color.Transparent
            };

            progressBar = new DarkProgressBar
            {
                Location = new Point(14, 58),
                Size = new Size(mainPanel.Width - 28, 20),
                Anchor = AnchorStyles.Top | AnchorStyles.Left | AnchorStyles.Right,
                Maximum = 100
            };

            var cancelButton = new Button
            {
                Text = "Cancel",
                Location = new Point(mainPanel.Width - 14 - 100, 90),
                Size = new Size(100, 35),
                Anchor = AnchorStyles.Bottom | AnchorStyles.Right,
                FlatStyle = FlatStyle.Flat,
                BackColor = TopBarColor,
                ForeColor = Color.White,
                UseVisualStyleBackColor = false,
                Font = new Font("Segoe UI", 11F, FontStyle.Regular, GraphicsUnit.Point)
            };
            cancelButton.FlatAppearance.BorderSize = 0;
            cancelButton.FlatAppearance.MouseOverBackColor = ButtonHoverColor;
            cancelButton.FlatAppearance.MouseDownBackColor = ButtonClickColor;
            cancelButton.MouseEnter += FlatButton_MouseEnter;
            cancelButton.MouseLeave += FlatButton_MouseLeave;
            cancelButton.Click += (_, _) =>
            {
                cancellation.Cancel();
                Close();
            };

            mainPanel.Controls.Add(statusLabel);
            mainPanel.Controls.Add(detailLabel);
            mainPanel.Controls.Add(progressBar);
            mainPanel.Controls.Add(cancelButton);
            Controls.Add(mainPanel);
            Controls.Add(topBar);
        }

        private void TopBar_MouseDown(object sender, MouseEventArgs e)
        {
            if (e.Button == MouseButtons.Left)
            {
                topBarMouseDown = true;
                dragOffset = new Point(e.X, e.Y);
            }
        }

        private void TopBar_MouseUp(object sender, MouseEventArgs e)
        {
            topBarMouseDown = false;
        }

        private void TopBar_MouseMove(object sender, MouseEventArgs e)
        {
            if (topBarMouseDown)
            {
                Point newLocation = new Point(e.X - dragOffset.X, e.Y - dragOffset.Y);
                Location = new Point(Left + newLocation.X, Top + newLocation.Y);
            }
        }

        private void FlatButton_MouseEnter(object sender, EventArgs e)
        {
            if (sender is Button button)
            {
                button.FlatAppearance.BorderSize = 1;
                button.FlatAppearance.BorderColor = Color.Gray;
            }
        }

        private void FlatButton_MouseLeave(object sender, EventArgs e)
        {
            if (sender is Button button)
            {
                button.FlatAppearance.BorderSize = 0;
            }
        }

        protected override void WndProc(ref Message m)
        {
            const int WM_NCHITTEST = 0x84;
            const int HTCLIENT = 1;

            if (m.Msg == WM_NCHITTEST)
            {
                base.WndProc(ref m);
                if (WindowState == FormWindowState.Maximized) return;
                if ((int)m.Result == HTCLIENT)
                {
                    Point screenPoint = new Point(m.LParam.ToInt32());
                    Point clientPoint = PointToClient(screenPoint);
                    if (clientPoint.Y <= BorderWidth)
                    {
                        if (clientPoint.X <= BorderWidth)
                            m.Result = (IntPtr)HTTOPLEFT;
                        else if (clientPoint.X < (Size.Width - BorderWidth))
                            m.Result = (IntPtr)HTTOP;
                        else
                            m.Result = (IntPtr)HTTOPRIGHT;
                    }
                    else if (clientPoint.Y <= (Size.Height - BorderWidth))
                    {
                        if (clientPoint.X <= BorderWidth)
                            m.Result = (IntPtr)HTLEFT;
                        else if (clientPoint.X > (Size.Width - BorderWidth))
                            m.Result = (IntPtr)HTRIGHT;
                    }
                    else
                    {
                        if (clientPoint.X <= BorderWidth)
                            m.Result = (IntPtr)HTBOTTOMLEFT;
                        else if (clientPoint.X < (Size.Width - BorderWidth))
                            m.Result = (IntPtr)HTBOTTOM;
                        else
                            m.Result = (IntPtr)HTBOTTOMRIGHT;
                    }
                }
                return;
            }
            base.WndProc(ref m);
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
                progressBar.Marquee = false;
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

        internal void Fail(string message)
        {
            if (IsDisposed) return;
            statusLabel.Text = "Update failed";
            detailLabel.Text = message ?? "The update could not be installed.";
            progressBar.Marquee = false;
            progressBar.Value = 0;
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
    }
}
