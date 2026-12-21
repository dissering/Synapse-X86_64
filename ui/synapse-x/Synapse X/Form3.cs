using System;
using System.Drawing;
using System.IO;
using System.Linq;
using System.Net.Http;
using System.Threading.Tasks;
using System.Windows.Forms;
using CancellationToken = System.Threading.CancellationToken;
using CancellationTokenSource = System.Threading.CancellationTokenSource;

namespace Synapse_X
{
    public partial class ScriptHub : Form
    {
        public string Key { get; private set; }
        private bool topBarMouseDown;
        private Point offset;
        private Timer fadeInTimer;
        private readonly string scriptHubPath = UserDataPaths.ScriptHub;
        private readonly ScriptbloxClient scriptblox = new ScriptbloxClient();
        private readonly HttpClient imageClient = new HttpClient
        {
            Timeout = TimeSpan.FromSeconds(15)
        };
        private ComboBox sourceSelector;
        private TextBox searchBox;
        private Button searchButton;
        private Button previousButton;
        private Button nextButton;
        private Label pageLabel;
        private Label attributionLabel;
        private CancellationTokenSource catalogCancellation;
        private CancellationTokenSource selectionCancellation;
        private ScriptbloxPage currentPage;
        private string currentQuery = "";
        private bool executing;
        private bool IsOnline => sourceSelector?.SelectedIndex == 0;

        public ScriptHub()
        {
            InitializeComponent();
            ThemeManager.Instance.ApplyTheme(this);
            TopMost = GlobalVariables.TopMostGlobal;
            GlobalVariables.RegisterOnTopMostGlobalChanged(value =>
            {
                if (!IsDisposed) TopMost = value;
            });
            synlabel.Text = $"{GlobalVariables.ExploitName} - Script Hub";
            string ranString = GenerateRandomString(12);
            this.Text = ranString;
            this.ShowInTaskbar = true;
            this.TopMost = GlobalVariables.TopMostGlobal;
            this.Opacity = 0;                            

                                                     
            fadeInTimer = new Timer();
            fadeInTimer.Interval = 5;                                 
            fadeInTimer.Tick += FadeInTimer_Tick;
            fadeInTimer.Start();

                                                 
            ScriptHubBox.DrawMode = DrawMode.OwnerDrawFixed;
            ScriptHubBox.ItemHeight = 18;                                          
            ScriptHubBox.DrawItem += Scriptbox_DrawItem;

            ScriptHubBox.SelectedIndexChanged += ScriptHubBox_SelectedIndexChanged;
            CreateSearchControls();
            Shown += async (_, __) => await LoadOnlinePageAsync(1);
            FormClosed += (_, __) => ReleaseResources();
        }

        private void CreateSearchControls()
        {
            ScriptHubBox.Location = new Point(12, 73);
            ScriptHubBox.Size = new Size(133, 239);
            DisplayBox.Location = new Point(151, 73);
            DisplayBox.Size = new Size(301, 150);

            sourceSelector = new ComboBox
            {
                Name = "ScriptSourceSelector",
                Location = new Point(12, 40),
                Size = new Size(133, 25),
                DropDownStyle = ComboBoxStyle.DropDownList,
                FlatStyle = FlatStyle.Flat,
                BackColor = ScriptHubBox.BackColor,
                ForeColor = ScriptHubBox.ForeColor
            };
            sourceSelector.Items.AddRange(new object[] { "ScriptBlox", "Local" });
            sourceSelector.SelectedIndex = 0;
            sourceSelector.SelectedIndexChanged += async (_, __) =>
            {
                CancelPendingRequests();
                currentQuery = "";
                searchBox.Clear();
                currentPage = null;
                attributionLabel.Visible = IsOnline;
                previousButton.Visible = IsOnline;
                nextButton.Visible = IsOnline;
                pageLabel.Visible = IsOnline;
                searchButton.Text = IsOnline ? "Search" : "Filter";
                searchButton.Enabled = true;
                if (IsOnline) await LoadOnlinePageAsync(1);
                else ShowLocalItems();
            };

            searchBox = new TextBox
            {
                Name = "ScriptSearchBox",
                Location = new Point(151, 40),
                Size = new Size(221, 25),
                PlaceholderText = "Search scripts",
                BorderStyle = BorderStyle.FixedSingle,
                BackColor = ScriptHubBox.BackColor,
                ForeColor = ScriptHubBox.ForeColor
            };
            searchBox.KeyDown += async (_, e) =>
            {
                if (e.KeyCode != Keys.Enter) return;
                e.SuppressKeyPress = true;
                await SearchOrFilterAsync();
            };
            searchButton = MakeSmallButton("Search", new Point(378, 39), new Size(74, 27));
            searchButton.Click += async (_, __) => await SearchOrFilterAsync();
            previousButton = MakeSmallButton("<", new Point(12, 317), new Size(28, 25));
            previousButton.Enabled = false;
            previousButton.Click += async (_, __) =>
            {
                if (currentPage != null && currentPage.Page > 1)
                    await LoadOnlinePageAsync(currentPage.Page - 1);
            };
            nextButton = MakeSmallButton(">", new Point(117, 317), new Size(28, 25));
            nextButton.Enabled = false;
            nextButton.Click += async (_, __) =>
            {
                if (currentPage?.NextPage is int page)
                    await LoadOnlinePageAsync(page);
            };
            pageLabel = new Label
            {
                Name = "ScriptPageLabel",
                Location = new Point(42, 319),
                Size = new Size(73, 20),
                TextAlign = ContentAlignment.MiddleCenter,
                Text = "1 / 1",
                ForeColor = ScriptHubBox.ForeColor
            };
            attributionLabel = new Label
            {
                Name = "ScriptbloxAttribution",
                Location = new Point(12, 349),
                Size = new Size(133, 25),
                Text = ScriptbloxClient.Attribution,
                TextAlign = ContentAlignment.MiddleCenter,
                Font = new Font("Segoe UI", 7F),
                ForeColor = Color.LightGray
            };
            Controls.AddRange(new Control[] { sourceSelector, searchBox, searchButton,
                previousButton, nextButton, pageLabel, attributionLabel });
            sourceSelector.BringToFront();
            searchBox.BringToFront();
            searchButton.BringToFront();
        }

        private Button MakeSmallButton(string text, Point location, Size size)
        {
            return new Button
            {
                Text = text,
                Location = location,
                Size = size,
                FlatStyle = FlatStyle.Flat,
                BackColor = Execute.BackColor,
                ForeColor = Execute.ForeColor,
                Font = Execute.Font
            };
        }

        private async Task SearchOrFilterAsync()
        {
            currentQuery = searchBox.Text.Trim();
            if (IsOnline) await LoadOnlinePageAsync(1);
            else ShowLocalItems();
        }

        private void Scriptbox_DrawItem(object sender, DrawItemEventArgs e)
        {
            if (e.Index < 0) return;

                              
            if ((e.State & DrawItemState.Selected) == DrawItemState.Selected)
            {
                e.Graphics.FillRectangle(new SolidBrush(Execute.FlatAppearance.MouseDownBackColor), e.Bounds);
            }
            else
            {
                e.Graphics.FillRectangle(new SolidBrush(ThemeManager.Instance.GetThemeColor("ScriptHub.ListBox.BackColor")), e.Bounds);
            }

                              
            Font font = new Font(e.Font.FontFamily, 9, e.Font.Style);

                        
            e.Graphics.DrawString(ScriptHubBox.Items[e.Index].ToString(), font, new SolidBrush(ThemeManager.Instance.GetThemeColor("ScriptHub.ListBox.ForeColor")), e.Bounds, StringFormat.GenericDefault);

                                            
            if ((e.State & DrawItemState.Selected) == DrawItemState.Selected)
            {
                using (Pen pen = new Pen(Color.Gray))
                {
                    e.Graphics.DrawRectangle(pen, e.Bounds.Left, e.Bounds.Top, e.Bounds.Width - 1, e.Bounds.Height - 1);
                }
            }

                                             
            e.DrawFocusRectangle();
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

        private void button1_Click(object sender, EventArgs e)
        {
            this.WindowState = FormWindowState.Minimized;
        }

        private void CloseBtn_Click(object sender, EventArgs e)
        {
            this.DialogResult = DialogResult.Cancel;
            this.Close();
        }

        private void CancelPendingRequests()
        {
            catalogCancellation?.Cancel();
            selectionCancellation?.Cancel();
        }

        private void ReleaseResources()
        {
            CancelPendingRequests();
            fadeInTimer?.Stop();
            fadeInTimer?.Dispose();
            scriptblox.Dispose();
            imageClient.Dispose();
            ReplaceImage(null);
        }

        private void ReplaceImage(Image replacement)
        {
            Image previous = DisplayBox.Image;
            DisplayBox.Image = replacement;
            previous?.Dispose();
        }

        private void ShowLocalItems()
        {
            ScriptHubBox.Items.Clear();
            ReplaceImage(null);
            Description.Clear();
            previousButton.Enabled = nextButton.Enabled = false;
            pageLabel.Text = "";
            if (!Directory.Exists(scriptHubPath))
            {
                Description.Text = "No local scripts in lib/scripthub.";
                return;
            }
            try
            {
                foreach (string directory in Directory.GetDirectories(scriptHubPath)
                    .OrderBy(Path.GetFileName, StringComparer.OrdinalIgnoreCase))
                {
                    string name = Path.GetFileName(directory);
                    if (name.IndexOf(currentQuery, StringComparison.OrdinalIgnoreCase) >= 0)
                        ScriptHubBox.Items.Add(name);
                }
                if (ScriptHubBox.Items.Count == 0)
                    Description.Text = "No matching local scripts.";
                else ScriptHubBox.SelectedIndex = 0;
            }
            catch (Exception exception)
            {
                Description.Text = "Could not read local scripts: " + exception.Message;
            }
        }

        private async Task LoadOnlinePageAsync(int page)
        {
            if (!IsOnline || IsDisposed) return;
            catalogCancellation?.Cancel();
            var cancellation = new CancellationTokenSource();
            catalogCancellation = cancellation;
            CancellationToken token = cancellation.Token;
            ScriptHubBox.Items.Clear();
            ReplaceImage(null);
            Description.Text = "Loading ScriptBlox scripts…";
            searchButton.Enabled = previousButton.Enabled = nextButton.Enabled = false;
            pageLabel.Text = page.ToString() + " / …";
            try
            {
                ScriptbloxPage result = string.IsNullOrEmpty(currentQuery)
                    ? await scriptblox.BrowseAsync(page, cancellationToken: token)
                    : await scriptblox.SearchAsync(currentQuery, page,
                        cancellationToken: token);
                if (token.IsCancellationRequested || !IsOnline || IsDisposed) return;
                currentPage = result;
                foreach (ScriptbloxScript script in result.Scripts)
                    ScriptHubBox.Items.Add(script);
                pageLabel.Text = result.Page + " / " + Math.Max(1, result.TotalPages);
                previousButton.Enabled = result.Page > 1;
                nextButton.Enabled = result.NextPage.HasValue;
                if (ScriptHubBox.Items.Count > 0) ScriptHubBox.SelectedIndex = 0;
                else Description.Text = "No ScriptBlox scripts found.";
            }
            catch (OperationCanceledException) { }
            catch (Exception exception)
            {
                if (!token.IsCancellationRequested && !IsDisposed)
                    Description.Text = "Could not load ScriptBlox scripts: " +
                        exception.Message;
            }
            finally
            {
                if (catalogCancellation == cancellation)
                {
                    catalogCancellation = null;
                    if (!IsDisposed) searchButton.Enabled = true;
                }
                cancellation.Dispose();
            }
        }

        private async void ScriptHubBox_SelectedIndexChanged(object sender, EventArgs e)
        {
            selectionCancellation?.Cancel();
            if (ScriptHubBox.SelectedItem is ScriptbloxScript script && IsOnline)
            {
                var cancellation = new CancellationTokenSource();
                selectionCancellation = cancellation;
                try { await ShowOnlineSelectionAsync(script, cancellation.Token); }
                finally
                {
                    if (selectionCancellation == cancellation)
                        selectionCancellation = null;
                    cancellation.Dispose();
                }
            }
            else if (ScriptHubBox.SelectedItem is string name && !IsOnline)
            {
                ShowLocalSelection(name);
            }
        }

        private async Task ShowOnlineSelectionAsync(ScriptbloxScript selected,
            CancellationToken token)
        {
            ReplaceImage(null);
            Description.Text = Describe(selected);
            Task imageTask = LoadImageAsync(selected.ImageUri, selected, token);
            try
            {
                ScriptbloxScript detail = await scriptblox.GetScriptAsync(selected.Id, token);
                if (token.IsCancellationRequested || IsDisposed ||
                    ScriptHubBox.SelectedItem != selected) return;
                Description.Text = Describe(detail);
                if (selected.ImageUri == null && detail.ImageUri != null)
                    await LoadImageAsync(detail.ImageUri, selected, token);
            }
            catch (OperationCanceledException) { }
            catch (Exception exception)
            {
                if (!token.IsCancellationRequested && !IsDisposed &&
                    ScriptHubBox.SelectedItem == selected)
                    Description.Text = Describe(selected) + Environment.NewLine +
                        "Details unavailable: " + exception.Message;
            }
            await imageTask;
        }

        private static string Describe(ScriptbloxScript script)
        {
            string details = script.Title + Environment.NewLine +
                script.GameName + "  •  " + script.Views + " views" + Environment.NewLine +
                (script.IsVerified ? "Verified" : "Unverified") +
                (script.RequiresKey ? "  •  Key required" : "") +
                (script.IsPatched ? "  •  Patched" : "");
            if (!string.IsNullOrWhiteSpace(script.Features))
                details += Environment.NewLine + Environment.NewLine + script.Features;
            return details;
        }

        private async Task LoadImageAsync(Uri uri, ScriptbloxScript selected,
            CancellationToken token)
        {
            if (uri == null || uri.Scheme != Uri.UriSchemeHttps) return;
            try
            {
                using HttpResponseMessage response = await imageClient.GetAsync(uri,
                    HttpCompletionOption.ResponseHeadersRead, token);
                response.EnsureSuccessStatusCode();
                const int imageLimit = 4 * 1024 * 1024;
                if (response.Content.Headers.ContentLength > imageLimit) return;
                using Stream incoming = await response.Content.ReadAsStreamAsync(token);
                using var imageBytes = new MemoryStream();
                byte[] chunk = new byte[16 * 1024];
                int count;
                while ((count = await incoming.ReadAsync(chunk, 0, chunk.Length,
                    token)) > 0)
                {
                    if (imageBytes.Length + count > imageLimit) return;
                    imageBytes.Write(chunk, 0, count);
                }
                imageBytes.Position = 0;
                using Image decoded = Image.FromStream(imageBytes);
                if ((long)decoded.Width * decoded.Height > 20_000_000) return;
                Image copy = new Bitmap(decoded);
                if (token.IsCancellationRequested || IsDisposed ||
                    ScriptHubBox.SelectedItem != selected)
                    copy.Dispose();
                else ReplaceImage(copy);
            }
            catch (OperationCanceledException) { }
            catch (Exception) {                                                     }
        }

        private void ShowLocalSelection(string name)
        {
            ReplaceImage(null);
            Description.Clear();
            string directory = Path.Combine(scriptHubPath, name);
            try
            {
                string imagePath = Path.Combine(directory, "image.png");
                if (File.Exists(imagePath))
                {
                    using var stream = File.OpenRead(imagePath);
                    using Image decoded = Image.FromStream(stream);
                    ReplaceImage(new Bitmap(decoded));
                }
                string descriptionPath = Path.Combine(directory, "description.txt");
                Description.Text = File.Exists(descriptionPath)
                    ? File.ReadAllText(descriptionPath) : name;
            }
            catch (Exception exception)
            {
                Description.Text = "Could not display local script: " + exception.Message;
            }
        }

        private async void Execute_Click(object sender, EventArgs e)
        {
            if (executing) return;
            object selected = ScriptHubBox.SelectedItem;
            if (selected == null)
            {
                MessageBox.Show("Select a script first.", "Script Hub",
                    MessageBoxButtons.OK, MessageBoxIcon.Information);
                return;
            }
            executing = true;
            Execute.Enabled = false;
            try
            {
                string source;
                if (selected is ScriptbloxScript online)
                {
                    source = await scriptblox.GetRawScriptAsync(online.Id);
                }
                else
                {
                    string path = Path.Combine(scriptHubPath, selected.ToString(), "main.lua");
                    if (!File.Exists(path))
                        throw new FileNotFoundException("Local script has no main.lua file.", path);
                    source = await File.ReadAllTextAsync(path);
                }
                if (string.IsNullOrWhiteSpace(source))
                    throw new InvalidDataException("The selected script is empty.");
                await SynapseX.Instance.ExecuteSourceForSelectedClientsAsync(source);
            }
            catch (Exception exception)
            {
                MessageBox.Show(exception.Message, "Script Hub",
                    MessageBoxButtons.OK, MessageBoxIcon.Error);
            }
            finally
            {
                executing = false;
                if (!IsDisposed) Execute.Enabled = true;
            }
        }

    }
}
