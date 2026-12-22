using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.Diagnostics;
using System.Drawing;
using System.Drawing.Imaging;
using System.Linq;
using System.IO;
using System.Net.Http;
using System.Media;
using Newtonsoft.Json.Linq;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;
using System.Threading.Tasks;
using System.Windows.Forms;
using Button = System.Windows.Forms.Button;
using CheckBox = System.Windows.Forms.CheckBox;
using Label = System.Windows.Forms.Label;
using Panel = System.Windows.Forms.Panel;
using Timer = System.Windows.Forms.Timer;

namespace Synapse_X
{
    public partial class ClientManager : Form
    {
        private bool topBarMouseDown;
        private Point offset;
        private Timer fadeInTimer;
        private Dictionary<string, Panel> executionPanels = new Dictionary<string, Panel>();
        private Dictionary<string, CancellationTokenSource> panelCancellationTokens = new Dictionary<string, CancellationTokenSource>();

        public ClientManager()
        {
            InitializeComponent();
            ThemeManager.Instance.ApplyTheme(this);

            string ranString = GenerateRandomString(12);
            this.Text = ranString;
            this.ShowInTaskbar = true;
            this.TopMost = GlobalVariables.TopMostGlobal;
            GlobalVariables.RegisterOnTopMostGlobalChanged(value =>
            {
                if (!IsDisposed) TopMost = value;
            });

            this.Opacity = 0;                            

            synlabel.Text = $"{GlobalVariables.ExploitName} - Client Manager";
                                                     
            fadeInTimer = new Timer();
            fadeInTimer.Interval = 5;                                 
            fadeInTimer.Tick += FadeInTimer_Tick;
            fadeInTimer.Start();

                                                          
            GlobalVariables.ExecutionPIDSChanged += OnExecutionPIDSChanged;

            UpdateExecutionPanels();
        }

        private void OnExecutionPIDSChanged(object sender, EventArgs e)
        {
            if (this.InvokeRequired)
            {
                this.Invoke(new Action(UpdateExecutionPanels));
            }
            else
            {
                UpdateExecutionPanels();
            }
        }

        private string GenerateRandomString(int length)
        {
            const string chars = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";
            Random random = new Random();
            return new string(Enumerable.Repeat(chars, length)
                .Select(s => s[random.Next(s.Length)]).ToArray());
        }

        private void FadeInTimer_Tick(object sender, EventArgs e)
        {
            if (this.Opacity < 1)
            {
                this.Opacity += 0.05;                                    
            }
            else
            {
                fadeInTimer.Stop();                                               
            }
        }

        private void panel1_MouseDown(object sender, MouseEventArgs e)
        {
            if (e.Button == MouseButtons.Left)
            {
                topBarMouseDown = true;
                offset = new Point(e.X, e.Y);
            }
        }

        private void panel1_MouseUp(object sender, MouseEventArgs e)
        {
            topBarMouseDown = false;
        }

        private void panel1_MouseMove(object sender, MouseEventArgs e)
        {
            if (topBarMouseDown)
            {
                Point newLocation = new Point(e.X - offset.X, e.Y - offset.Y);
                this.Location = new Point(this.Left + newLocation.X, this.Top + newLocation.Y);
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

        private new void Close_Click(object sender, EventArgs e)
        {
            this.Close();
        }

        private void panel1_Paint(object sender, PaintEventArgs e)
        {
        }

        private void UpdateExecutionPanels()
        {
                                                                   
            foreach (var pidString in GlobalVariables.ExecutionPIDS.Keys)
            {
                if (!executionPanels.ContainsKey(pidString))
                {
                    AddExecutionPanel(pidString);
                }
            }

                                                          
            var currentPids = executionPanels.Keys.ToList();
            var pidsToRemove = currentPids.Except(GlobalVariables.ExecutionPIDS.Keys).ToList();
            foreach (var pid in pidsToRemove)
            {
                RemoveExecutionPanel(pid);
            }
        }

        private async void AddExecutionPanel(string pid)
        {
            Panel newPanel = CreateExamplePanel(pid);

            
                                     
            if (executionPanels.Count > 0)
            {
                var lastPanel = executionPanels.Values.Last();
                newPanel.Location = new Point(lastPanel.Location.X, lastPanel.Location.Y + lastPanel.Height + 10);
            }
            else
            {
                newPanel.Location = new Point((mainPanel.Width - newPanel.Width) / 2, 10);
            }

            newPanel.Name = $"Panel_{pid}";

            executionPanels.Add(pid, newPanel);
            mainPanel.Controls.Add(newPanel);                                             

            StartStreaming(pid, newPanel);
            await Task.Delay(1);
            ThemeManager.Instance.ApplyTheme(this);
        }

        private void RemoveExecutionPanel(string pid)
        {
            if (executionPanels.TryGetValue(pid, out Panel panel))
            {
                mainPanel.Controls.Remove(panel);
                executionPanels.Remove(pid);

                                                         
                if (panelCancellationTokens.TryGetValue(pid, out var cts))
                {
                    cts.Cancel();
                    panelCancellationTokens.Remove(pid);
                }

                foreach (var picture in panel.Controls.OfType<PictureBox>())
                {
                    picture.Image?.Dispose();
                    picture.Image = null;
                }
                panel.Dispose();

                                              
                int index = 0;
                foreach (var remainingPanel in executionPanels.Values)
                {
                    remainingPanel.Location = new Point((mainPanel.Width - remainingPanel.Width) / 2, 10 + index * (remainingPanel.Height + 10));
                    index++;
                }

                                                                        
                var screenshotPath = GetScreenshotPath(pid);
                if (System.IO.File.Exists(screenshotPath))
                {
                    System.IO.File.Delete(screenshotPath);
                }
            }
        }

        private Panel CreateExamplePanel(string pid)
        {
            var expectedStart = int.TryParse(pid, out var runtimePid)
                ? SynapseX.Instance.Backend.DiscoverRuntimes()
                    .FirstOrDefault(runtime => runtime.Pid == runtimePid)?.StartTimeUtc
                : null;
            Panel panel = new Panel
            {
                Size = new Size(470, 100),                                                         
                BackColor = Color.FromArgb(51, 51, 51)
            };

            PictureBox headshotBox = new PictureBox
            {
                BackColor = Color.FromArgb(61, 61, 61),
                Location = new Point(3, 3),
                Name = "HeadshotBox",
                Size = new Size(32, 32),
                SizeMode = PictureBoxSizeMode.Zoom
            };

            PictureBox screenshotBox = new PictureBox
            {
                BackColor = Color.Transparent,
                Location = new Point(panel.Width - 170, 3),
                Name = "ScreenshotBox",
                Size = new Size(160, 94),
                SizeMode = PictureBoxSizeMode.Zoom
            };

            Button killProcess = new Button
            {
                Anchor = AnchorStyles.Bottom | AnchorStyles.Left,
                BackColor = Color.FromArgb(61, 61, 61),
                FlatStyle = FlatStyle.Flat,
                Font = new Font("Segoe UI", 11F, FontStyle.Regular, GraphicsUnit.Point),
                ForeColor = Color.White,
                Location = new Point(7, 63),
                Name = "KillProcess",
                Size = new Size(65, 34),
                Text = "Kill",
                UseVisualStyleBackColor = false
            };
            killProcess.FlatAppearance.BorderSize = 0;
            killProcess.FlatAppearance.MouseDownBackColor = Color.FromArgb(54, 72, 88);
            killProcess.FlatAppearance.MouseOverBackColor = Color.FromArgb(44, 62, 78);
            killProcess.Click += (sender, e) => KillProcess(pid, expectedStart);
            killProcess.MouseEnter += FlatButton_MouseEnter;
            killProcess.MouseLeave += FlatButton_MouseLeave;

            Label label2 = new Label
            {
                AutoSize = true,
                ForeColor = Color.White,
                Location = new Point(41, 8),
                Name = "label2",
                Size = new Size(44, 15),
                Text = "Synapse X game"
            };

            Label pidLabel = new Label
            {
                AutoSize = true,
                ForeColor = Color.White,
                Location = new Point(41, 25),
                Name = "PIDlabel",
                Size = new Size(64, 15),
                Text = $"PID: {pid}"
            };

            CheckBox enabledCheck = new CheckBox
            {
                AutoSize = true,
                FlatStyle = FlatStyle.Flat,
                ForeColor = Color.White,
                Location = new Point(7, 38),
                Name = "EnabledCheck",
                Size = new Size(65, 19),
                Text = "Enabled",
                UseVisualStyleBackColor = true
            };

                                                                                  
            if (GlobalVariables.ExecutionPIDS.TryGetValue(pid, out var isChecked))
            {
                enabledCheck.Checked = (bool)isChecked;
            }
            else
            {
                enabledCheck.Checked = false;
                MessageBox.Show($"PID {pid} not found in GlobalVariables.ExecutionPIDS");
            }

            enabledCheck.CheckedChanged += (sender, e) =>
            {
                GlobalVariables.ExecutionPIDS[pid] = enabledCheck.Checked;
            };

            panel.Controls.Add(headshotBox);
            panel.Controls.Add(screenshotBox);
            panel.Controls.Add(killProcess);
            panel.Controls.Add(label2);
            panel.Controls.Add(pidLabel);
            panel.Controls.Add(enabledCheck);

            LoadPlayerIdentity(pid, label2, pidLabel, headshotBox);

            return panel;
        }

        // Asks the executor for the attached player's name and id, then shows
        // the username with the Roblox headshot next to it.
        private async void LoadPlayerIdentity(string pid, Label nameLabel, Label pidLabel, PictureBox headshot)
        {
            try
            {
                if (!int.TryParse(pid, out int processId)) return;
                string reply = await SynapseX.Instance.Backend.QuerySourceAsync(processId,
                    "local p = game:GetService(\"Players\").LocalPlayer\n" +
                    "return tostring(p.Name) .. \"|\" .. tostring(p.UserId)").ConfigureAwait(true);
                string[] parts = (reply ?? "").Trim().Trim('"').Split('|');
                if (parts.Length < 2 || string.IsNullOrWhiteSpace(parts[0])) return;
                string username = parts[0];
                if (!long.TryParse(parts[1], out long userId)) return;
                if (nameLabel.IsDisposed) return;
                nameLabel.Text = username;
                if (pidLabel != null && !pidLabel.IsDisposed) pidLabel.Visible = false;

                string imageUrl = await FetchHeadshotUrlAsync(userId).ConfigureAwait(true);
                if (string.IsNullOrEmpty(imageUrl) || headshot.IsDisposed) return;
                using var client = new HttpClient { Timeout = TimeSpan.FromSeconds(15) };
                byte[] bytes = await client.GetByteArrayAsync(imageUrl).ConfigureAwait(true);
                using var stream = new MemoryStream(bytes);
                using var source = new Bitmap(stream);
                if (headshot.IsDisposed) return;
                Image previous = headshot.Image;
                headshot.Image = new Bitmap(source);
                previous?.Dispose();
            }
            catch (Exception)
            {
                // Identity display is best effort; the panel keeps its defaults.
            }
        }

        private static async Task<string> FetchHeadshotUrlAsync(long userId)
        {
            using var client = new HttpClient { Timeout = TimeSpan.FromSeconds(15) };
            client.DefaultRequestHeaders.UserAgent.ParseAdd("SynapseX/1.0");
            string json = await client.GetStringAsync(
                "https://thumbnails.roblox.com/v1/users/avatar-headshot?userIds=" + userId +
                "&size=150x150&format=Png&isCircular=false").ConfigureAwait(true);
            return (string)JObject.Parse(json)["data"]?.FirstOrDefault()?["imageUrl"];
        }

        private void KillProcess(string pid, DateTime? expectedStart)
        {
            try
            {
                int processId = int.Parse(pid);
                var runtime = SynapseX.Instance.Backend.DiscoverRuntimes()
                    .FirstOrDefault(candidate => candidate.Pid == processId);
                if (!expectedStart.HasValue || runtime == null ||
                    runtime.StartTimeUtc != expectedStart.Value)
                {
                    GlobalVariables.RemoveExecutionPID(pid);
                    return;
                }
                using Process process = Process.GetProcessById(processId);
                if (process.StartTime.ToUniversalTime() != expectedStart.Value)
                {
                    GlobalVariables.RemoveExecutionPID(pid);
                    return;
                }
                process.Kill();
                GlobalVariables.RemoveExecutionPID(pid);
            }
            catch (Exception ex)
            {
                MessageBox.Show($"Failed to kill process {pid}: {ex.Message}");
            }
        }

        private void StartStreaming(string pid, Panel panel)
        {
            int processId = int.Parse(pid);
            PictureBox pictureBox = panel.Controls.OfType<PictureBox>()
                .FirstOrDefault(candidate => candidate.Name == "ScreenshotBox");

            if (pictureBox == null)
                return;

            CancellationTokenSource cts = new CancellationTokenSource();
            panelCancellationTokens[pid] = cts;

            Task.Run(() => StreamWindow(processId, pictureBox, cts.Token), cts.Token);
        }

        private async Task StreamWindow(int processId, PictureBox pictureBox, CancellationToken token)
        {
            while (!token.IsCancellationRequested)
            {
                Bitmap screenshot = null;
                try
                {
                    IntPtr hWnd = GetWindowHandleByPID(processId);
                    if (hWnd == IntPtr.Zero || !IsWindow(hWnd))
                    {
                        // No game window: skip the frame instead of capturing the desktop.
                        await Task.Delay(500, token);
                        continue;
                    }

                    screenshot = CaptureWindow(hWnd);
                    if (screenshot == null)
                    {
                        await Task.Delay(250, token);
                        continue;
                    }
                    pictureBox.Invoke((Action)(() =>
                    {
                        var previous = pictureBox.Image;
                        var current = screenshot;
                        screenshot = null;
                        pictureBox.Image = current;
                        ResizePictureBoxToFit(pictureBox, current);
                        previous?.Dispose();
                    }));
                    await Task.Delay(250, token);
                }
                catch (OperationCanceledException) { break; }
                catch (InvalidOperationException) { break; }
                finally { screenshot?.Dispose(); }
            }
        }

        private void ResizePictureBoxToFit(PictureBox pictureBox, Bitmap image)
        {
            int panelWidth = pictureBox.Parent.Width;
            int panelHeight = pictureBox.Parent.Height;

            float aspectRatio = (float)image.Width / image.Height;
            int newWidth, newHeight;

            if (panelWidth / aspectRatio <= panelHeight)
            {
                newWidth = panelWidth;
                newHeight = (int)(panelWidth / aspectRatio);
            }
            else
            {
                newWidth = (int)(panelHeight * aspectRatio);
                newHeight = panelHeight;
            }

            pictureBox.Size = new Size(newWidth, newHeight);
            pictureBox.Location = new Point(pictureBox.Parent.Width - newWidth - 10, 3);                             
        }

        public static Bitmap CaptureWindow(IntPtr hwnd)
        {
            if (hwnd == IntPtr.Zero || IsIconic(hwnd)) return null;

            RECT windowRect;
            if (!GetWindowRect(hwnd, out windowRect) || windowRect.Width <= 0 || windowRect.Height <= 0)
                return null;

            RECT clientRect;
            bool useClientArea = GetClientRect(hwnd, out clientRect) &&
                clientRect.Width > 0 && clientRect.Height > 0;
            int width = useClientArea ? clientRect.Width : windowRect.Width;
            int height = useClientArea ? clientRect.Height : windowRect.Height;

            Bitmap bmp = new Bitmap(width, height, PixelFormat.Format32bppArgb);
            bool captured = false;
            Graphics gfxBmp = null;
            IntPtr hdcBitmap = IntPtr.Zero;
            try
            {
                gfxBmp = Graphics.FromImage(bmp);
                hdcBitmap = gfxBmp.GetHdc();

                uint flags = useClientArea ? PW_CLIENTONLY | PW_RENDERFULLCONTENT : PW_RENDERFULLCONTENT;
                captured = PrintWindow(hwnd, hdcBitmap, flags);

                if (!captured)
                {
                    IntPtr hdcWindow = GetWindowDC(hwnd);
                    if (hdcWindow != IntPtr.Zero)
                    {
                        int sourceX = 0;
                        int sourceY = 0;
                        if (useClientArea)
                        {
                            POINT clientOrigin = new POINT { X = 0, Y = 0 };
                            if (ClientToScreen(hwnd, ref clientOrigin))
                            {
                                sourceX = clientOrigin.X - windowRect.Left;
                                sourceY = clientOrigin.Y - windowRect.Top;
                            }
                        }
                        captured = BitBlt(hdcBitmap, 0, 0, width, height, hdcWindow, sourceX, sourceY, SRCCOPY);
                        ReleaseDC(hwnd, hdcWindow);
                    }
                }
            }
            finally
            {
                if (hdcBitmap != IntPtr.Zero) gfxBmp?.ReleaseHdc(hdcBitmap);
                gfxBmp?.Dispose();
            }

            if (!captured)
            {
                bmp.Dispose();
                return null;
            }
            return bmp;
        }

        private string GetScreenshotPath(string pid)
        {
            return System.IO.Path.Combine(System.IO.Path.GetTempPath(), $"screenshot_{pid}.png");
        }

        [DllImport("user32.dll")]
        public static extern bool GetWindowRect(IntPtr hWnd, out RECT lpRect);

        [DllImport("user32.dll")]
        private static extern bool GetClientRect(IntPtr hWnd, out RECT lpRect);

        [DllImport("user32.dll")]
        private static extern bool ClientToScreen(IntPtr hWnd, ref POINT lpPoint);

        [DllImport("user32.dll")]
        private static extern bool IsIconic(IntPtr hWnd);

        [DllImport("user32.dll")]
        private static extern bool PrintWindow(IntPtr hWnd, IntPtr hdcBlt, uint nFlags);

        [DllImport("user32.dll")]
        private static extern bool IsWindow(IntPtr hWnd);

        [DllImport("user32.dll")]
        private static extern bool IsWindowVisible(IntPtr hWnd);

        [DllImport("user32.dll")]
        private static extern bool EnumWindows(EnumWindowsCallback callback, IntPtr parameter);

        [DllImport("user32.dll")]
        private static extern uint GetWindowThreadProcessId(IntPtr window, out uint processId);

        [DllImport("user32.dll", CharSet = CharSet.Unicode)]
        private static extern int GetClassName(IntPtr window, StringBuilder className, int maxCount);

        [DllImport("user32.dll")]
        public static extern IntPtr GetWindowDC(IntPtr hWnd);

        [DllImport("user32.dll")]
        public static extern bool ReleaseDC(IntPtr hWnd, IntPtr hDC);

        [DllImport("gdi32.dll")]
        public static extern bool BitBlt(IntPtr hdcDest, int nXDest, int nYDest, int nWidth, int nHeight, IntPtr hdcSrc, int nXSrc, int nYSrc, uint dwRop);

        private delegate bool EnumWindowsCallback(IntPtr window, IntPtr parameter);

        private const string GameWindowClass = "ElixirGameWindow";
        private const uint SRCCOPY = 0x00CC0020;
        private const uint PW_CLIENTONLY = 0x00000001;
        private const uint PW_RENDERFULLCONTENT = 0x00000002;

        private IntPtr GetWindowHandleByPID(int pid)
        {
            try
            {
                using var process = Process.GetProcessById(pid);
                if (process.HasExited) return IntPtr.Zero;
                IntPtr gameWindow = FindGameWindow(pid);
                return gameWindow != IntPtr.Zero ? gameWindow : process.MainWindowHandle;
            }
            catch (ArgumentException) { return IntPtr.Zero; }
            catch (InvalidOperationException) { return IntPtr.Zero; }
        }

        // The game runtime can own more than one top-level window; the rendered
        // game is the visible one with the ElixirGameWindow class.
        private static IntPtr FindGameWindow(int pid)
        {
            IntPtr found = IntPtr.Zero;
            EnumWindows((window, _) =>
            {
                GetWindowThreadProcessId(window, out uint windowPid);
                if (windowPid != (uint)pid || !IsWindowVisible(window)) return true;
                var className = new StringBuilder(256);
                if (GetClassName(window, className, className.Capacity) <= 0) return true;
                if (!string.Equals(className.ToString(), GameWindowClass, StringComparison.Ordinal)) return true;
                found = window;
                return false;
            }, IntPtr.Zero);
            return found;
        }

        protected override void OnFormClosed(FormClosedEventArgs e)
        {
            GlobalVariables.ExecutionPIDSChanged -= OnExecutionPIDSChanged;
            fadeInTimer?.Stop();
            fadeInTimer?.Dispose();
            foreach (var token in panelCancellationTokens.Values) token.Cancel();
            panelCancellationTokens.Clear();
            foreach (var panel in executionPanels.Values)
                foreach (var picture in panel.Controls.OfType<PictureBox>())
                {
                    picture.Image?.Dispose();
                    picture.Image = null;
                }
            base.OnFormClosed(e);
        }

        public struct RECT
        {
            public int Left;
            public int Top;
            public int Right;
            public int Bottom;

            public int Width => Right - Left;
            public int Height => Bottom - Top;
        }

        private struct POINT
        {
            public int X;
            public int Y;
        }
    }
}
