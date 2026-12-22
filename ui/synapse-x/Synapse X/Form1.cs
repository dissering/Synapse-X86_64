using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.Diagnostics;
using System.Drawing;
using System.IO;
using System.Linq;
using System.Net.Http;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Text;
using System.Text.RegularExpressions;
using System.Threading;
using System.Threading.Tasks;
using System.Windows.Forms;
using Manina.Windows.Forms;
using Microsoft.Web.WebView2.Core;
using Newtonsoft.Json;
using Newtonsoft.Json.Linq;
using Brush = System.Drawing.Brush;
using Color = System.Drawing.Color;
using Formatting = Newtonsoft.Json.Formatting;
using Pen = System.Drawing.Pen;


namespace Synapse_X
{
    public partial class SynapseX : Form
    {
        private bool topBarMouseDown;
        private Point offset;
        private Tab addTabButton;
        private Microsoft.Web.WebView2.WinForms.WebView2 currentWebView2;

        private System.Windows.Forms.Timer fadeInTimer;
        private ContextMenuStrip scriptContextMenu;
        private FileSystemWatcher fileSystemWatcher;
        private System.Windows.Forms.Timer scriptRefreshTimer;
        private ToolStripMenuItem executeScriptMenuItem;
        private ToolStripMenuItem loadScriptMenuItem;
        private ToolStripMenuItem renameScriptMenuItem;
        private ToolStripMenuItem deleteScriptMenuItem;
        private ScriptHub scriptHubFormInstance;
        private Options optionsFormInstance;

        private const int HTLEFT = 10;
        private const int HTRIGHT = 11;
        private const int HTTOP = 12;
        private const int HTTOPLEFT = 13;
        private const int HTTOPRIGHT = 14;
        private const int HTBOTTOM = 15;
        private const int HTBOTTOMLEFT = 16;
        private const int HTBOTTOMRIGHT = 17;
        private const int BorderWidth = 10;

        private string webView2FolderPath;
        private string tabsFolderPath;
        private ContextMenuStrip tabContextMenu;


        private const string currentVersion = UpdateManager.CurrentVersion;

        private static string DecodeEditorValue(string json)
        {
            if (string.IsNullOrWhiteSpace(json) || json == "null") return string.Empty;
            return JsonConvert.DeserializeObject<string>(json) ?? string.Empty;
        }

        private static SynapseX _instance;

        public string FinishedExpTop = "";

        public static SynapseX Instance
        {
            get
            {
                if (_instance == null)
                {
                    _instance = new SynapseX();
                }
                return _instance;
            }
        }

        public Manina.Windows.Forms.TabControl MainTabControl
        {
            get { return tabControl1; }                                                              
        }

        public SynapseX()
        {
            UserDataPaths.Initialize();
                                                                         
            AutoInjectManager.Initialize(this);
            InitializeComponent();
            tabControl1.Renderer = new TabStripRenderer(tabControl1);
            InitializeScriptContextMenu();
            SetupWebView2Environment();
            InitializeTabContextMenu();                                   
         
            ThemeManager.Instance.ApplyTheme(this);

            if (GlobalVariables.ShowVersion == true)
            {
                FinishedExpTop = $"{GlobalVariables.ExploitName} - {currentVersion}";
            }
            else
            {
                FinishedExpTop = $"{GlobalVariables.ExploitName}";
            }
            
            synlabel.Text = FinishedExpTop;
            string ranString = GenerateRandomString(12);
            this.Text = ranString;


            this.FormBorderStyle = FormBorderStyle.None;
            this.StartPosition = FormStartPosition.CenterScreen;
            this.MinimumSize = new Size(853, 381);                                            
            this.Size = new Size(853, 381);                        

            _instance = this;

                                     
            tabControl1.Padding = new Padding(22, 4, 22, 4);
                                                                 
            tabControl1.Dock = DockStyle.Fill;
            tabControl1.ShowCloseTabButtons = true;
            tabControl1.CloseTabButtonClick += tabControl1_CloseTabButtonClick;
            tabControl1.TabClick += tabControl1_TabClick;
            tabControl1.LayoutTabs += TabControl1_LayoutTabs;
            tabControl1.PageChanged += tabControl1_PageChanged;
            tabControl1.ForeColor = ThemeManager.Instance.GetThemeColor("SynapseX.TabControl.ForeColor");                               
            tabControl1.MouseUp += TabControl1_MouseUp;                                              

            this.Opacity = 0;                            

                                                     
            fadeInTimer = new System.Windows.Forms.Timer();
            fadeInTimer.Interval = 5;                                 
            fadeInTimer.Tick += FadeInTimer_Tick;
            fadeInTimer.Start();

                                               
            string scriptsPath = UserDataPaths.Scripts;
            if (!Directory.Exists(scriptsPath))
            {
                Directory.CreateDirectory(scriptsPath);
            }

            string scripthubPath = UserDataPaths.ScriptHub;
            if (!Directory.Exists(scripthubPath))
            {
                Directory.CreateDirectory(scripthubPath);
            }

                                            
            tabsFolderPath = UserDataPaths.Tabs;
            if (!Directory.Exists(tabsFolderPath))
            {
                Directory.CreateDirectory(tabsFolderPath);
            }

                                           
            LoadScriptsIntoScriptbox(scriptsPath);

                                                           
            InitializeFileSystemWatcher(scriptsPath);

                                                 
            Scriptbox.DrawMode = DrawMode.OwnerDrawFixed;
            Scriptbox.ItemHeight = 15;                                          
            Scriptbox.DrawItem += Scriptbox_DrawItem;
            this.FormClosing += SynapseX_FormClosing;
            GlobalVariables.ExecutionPIDSChanged += OnExecutionPIDSChangedHandler;
            GlobalVariables.RegisterOnTopMostGlobalChanged(UpdateTopMost);
            GlobalVariables.RegisterOnConsoleEnabledChanged(ApplyConsoleEnabled);
            this.Shown += async (sender, args) => await UpdateManager.CheckForUpdatesAsync(this);





        }

  
        private void UpdateTopMost(bool topMost)
        {
            this.TopMost = topMost;
            if (executionConsole != null && !executionConsole.IsDisposed)
                executionConsole.TopMost = topMost;
        }

        private void OnExecutionPIDSChangedHandler(object sender, EventArgs e)
        {
            UpdateAttachButtonState();
        }

        private void UpdateAttachButtonState()
        {
            if (IsDisposed || !IsHandleCreated) return;
            if (InvokeRequired)
            {
                BeginInvoke(new Action(UpdateAttachButtonState));
                return;
            }
            Attach.Text = GlobalVariables.ExecutionPIDS.Count > 0 ? "Attached" : "Attach";
        }

        private async void SynapseX_FormClosing(object sender, FormClosingEventArgs e)
        {
            if (!e.Cancel)
            {
                closing = true;
                StopClientRefresh();
                DisposeExecutionConsole();
                GlobalVariables.ExecutionPIDSChanged -= OnExecutionPIDSChangedHandler;
                fileSystemWatcher?.Dispose();
                fileSystemWatcher = null;
                scriptRefreshTimer?.Stop();
                scriptRefreshTimer?.Dispose();
                scriptRefreshTimer = null;
                                           
                e.Cancel = true;
           
                                               
                await SaveAllTabsAsync();

                if (GlobalVariables.noSave == false)
                {
                    await GlobalVariables.SaveSettingsAsync();
                }

                if (backend != null)
                {
                    await backend.DisposeAsync();
                    backend = null;
                }


                                               
                e.Cancel = false;
                this.FormClosing -= SynapseX_FormClosing;                                               
                this.Close();
            }
        }

        private async Task SaveAllTabsAsync()
        {
            foreach (Tab tab in tabControl1.Tabs)
            {
                if (tab != null && tab.Text != "+")
                {
                    Microsoft.Web.WebView2.WinForms.WebView2 webView = tab.Controls.OfType<Microsoft.Web.WebView2.WinForms.WebView2>().FirstOrDefault();
                    if (webView != null && webView.CoreWebView2 != null)
                    {
                        string script = "GetText();";
                        string result = await webView.CoreWebView2.ExecuteScriptAsync(script);
                        if (!string.IsNullOrEmpty(result) && result != "null")
                        {
                            string unescapedString = DecodeEditorValue(result);
                            if (!string.IsNullOrWhiteSpace(unescapedString))
                            {
                                SaveTabContent(tab.Text, unescapedString, tab.Text);
                            }
                        }
                    }
                }
            }
        }


        private async void ClearTabsMenuItem_Click(object sender, EventArgs e)
        {
            await Task.Delay(1);                      
            if (GlobalVariables.TabClosingPrompt)
            {
                var result = MessageBox.Show($"Are you sure you want to close all tabs?", "Confirm", MessageBoxButtons.YesNo, MessageBoxIcon.Exclamation);
                if (result == DialogResult.Yes)
                {
                    ClearAllTabs();
                    await AddNewTab("Script 1");
                }
            }
            else
            {
                ClearAllTabs();
                await AddNewTab("Script 1");
            }
        }

        private async void ClearAllTabs()
        {
                                                         
            var tabsToRemove = tabControl1.Tabs.Where(tab => tab.Text != "+").ToList();

                                        
            foreach (var tab in tabsToRemove)
            {
                try
                {
                    tabControl1.Tabs.Remove(tab);
                }
                catch (ArgumentOutOfRangeException)
                {
                                                    
                }
            }
            await Task.Delay(1);                      
                                  
            var tabFiles = Directory.GetFiles(tabsFolderPath, "*.json");
            foreach (var tabFile in tabFiles)
            {
                File.Delete(tabFile);
            }
        }

        private async void RenameTabMenuItem_Click(object sender, EventArgs e)
        {
            Tab selectedTab = tabControl1.SelectedTab;
            if (selectedTab != null && selectedTab.Text != "+")
            {
                this.TopMost = false;
                string currentName = selectedTab.Text;
                string newName = Microsoft.VisualBasic.Interaction.InputBox("Enter new name for the tab (max 20 characters):", "Rename Tab", currentName);

                if (!string.IsNullOrEmpty(newName) && newName.Length <= 20 && newName != currentName)
                {
                    this.TopMost = GlobalVariables.TopMostGlobal;
                                                    
                    if (tabControl1.Tabs.Any(tab => tab.Text == newName))
                    {
                        MessageBox.Show("A tab with this name already exists. Please choose a different name.", "Rename Tab", MessageBoxButtons.OK, MessageBoxIcon.Warning);
                    }
                    else
                    {
                                              
                        selectedTab.Text = newName;

                                                                            
                        string oldFileName = Path.Combine(tabsFolderPath, $"{currentName}.json");
                        string newFileName = Path.Combine(tabsFolderPath, $"{newName}.json");

                        if (File.Exists(oldFileName))
                        {
                            File.Move(oldFileName, newFileName);
                        }

                                                                 
                        string content = await GetTabContentAsync(selectedTab);
                        var tabData = new TabData { Name = newName, Content = content, FileName = newName };
                        SaveTabContent(newName, tabData.Content, newName);

                                                          
                        tabControl1.Tabs.Remove(selectedTab);
                        tabControl1.Tabs.Insert(0, selectedTab);
                        tabControl1.SelectedTab = selectedTab;
                    }
                }
                else if (newName.Length > 20)
                {
                    MessageBox.Show("The new tab name exceeds the 20-character limit. Please choose a shorter name.", "Rename Tab", MessageBoxButtons.OK, MessageBoxIcon.Warning);
                }
            }
        }

        private async Task<string> GetTabContentAsync(Tab tab)
        {
            Microsoft.Web.WebView2.WinForms.WebView2 webView = tab.Controls.OfType<Microsoft.Web.WebView2.WinForms.WebView2>().FirstOrDefault();
            if (webView != null && webView.CoreWebView2 != null)
            {
                string script = "GetText();";
                string result = await webView.CoreWebView2.ExecuteScriptAsync(script);
                if (!string.IsNullOrEmpty(result) && result != "null")
                {
                    return DecodeEditorValue(result);
                }
            }
            return string.Empty;
        }

        private void TabControl1_MouseUp(object sender, MouseEventArgs e)
        {
            if (e.Button == MouseButtons.Right)
            {
                for (int i = 0; i < tabControl1.Tabs.Count; i++)
                {
                    var tab = tabControl1.Tabs[i];
                    Rectangle r = tabControl1.GetTabBounds(tab);
                    if (r.Contains(e.Location))
                    {
                        tabControl1.SelectedIndex = i;
                        tabContextMenu.Show(tabControl1, e.Location);
                        break;
                    }
                }
            }
        }

        private async void SaveTabMenuItem_Click(object sender, EventArgs e)
        {
            Tab selectedTab = tabControl1.SelectedTab;
            if (selectedTab != null && selectedTab.Text != "+")
            {
                Microsoft.Web.WebView2.WinForms.WebView2 webView = selectedTab.Controls.OfType<Microsoft.Web.WebView2.WinForms.WebView2>().FirstOrDefault();
                if (webView != null && webView.CoreWebView2 != null)
                {
                    string script = "GetText();";
                    string result = await webView.CoreWebView2.ExecuteScriptAsync(script);
                    if (!string.IsNullOrEmpty(result) && result != "null")
                    {
                        string unescapedString = DecodeEditorValue(result);
                        if (!string.IsNullOrWhiteSpace(unescapedString))
                        {
                            SaveTabContent(selectedTab.Text, unescapedString, selectedTab.Text);
                            MessageBox.Show("Tab content saved successfully!", "Save Tab", MessageBoxButtons.OK, MessageBoxIcon.Information);
                        }
                    }
                }
            }
        }

        protected override void WndProc(ref Message m)
        {
            const int WM_NCHITTEST = 0x84;
            const int HTCLIENT = 1;
            const int HTCAPTION = 2;

            if (m.Msg == WM_NCHITTEST)
            {
                base.WndProc(ref m);

                                                            
                if (this.WindowState == FormWindowState.Maximized)
                {
                    return;
                }

                if ((int)m.Result == HTCLIENT)
                {
                    Point screenPoint = new Point(m.LParam.ToInt32());
                    Point clientPoint = this.PointToClient(screenPoint);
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



        private void Scriptbox_DrawItem(object sender, DrawItemEventArgs e)
        {
            if (e.Index < 0) return;

                              
            if ((e.State & DrawItemState.Selected) == DrawItemState.Selected)
            {
                e.Graphics.FillRectangle(new SolidBrush(Execute.FlatAppearance.MouseDownBackColor), e.Bounds);
            }
            else
            {
                e.Graphics.FillRectangle(new SolidBrush(Scriptbox.BackColor), e.Bounds);
            }

                              
            Font font = new Font(e.Font.FontFamily, 9, e.Font.Style);
            
                        

            System.Drawing.StringFormat StringFormat = new System.Drawing.StringFormat();
            Brush newbrush = new SolidBrush(Scriptbox.ForeColor);
            e.Graphics.DrawString(Scriptbox.Items[e.Index].ToString(), font, newbrush, e.Bounds, StringFormat.GenericDefault);

                                            
            if ((e.State & DrawItemState.Selected) == DrawItemState.Selected)
            {
                using (Pen pen = new Pen(Color.Gray))
                {
                    e.Graphics.DrawRectangle(pen, e.Bounds.Left, e.Bounds.Top, e.Bounds.Width - 1, e.Bounds.Height - 1);
                }
            }

                                             
            e.DrawFocusRectangle();
        }

        private void InitializeScriptContextMenu()
        {
            scriptContextMenu = new ContextMenuStrip();
            executeScriptMenuItem = new ToolStripMenuItem("Execute", null, ExecuteMenuItem_Click);
            loadScriptMenuItem = new ToolStripMenuItem("Load Into Editor", null, LoadEditorMenuItem_Click);
            renameScriptMenuItem = new ToolStripMenuItem("Rename", null, RenameScriptMenuItem_Click);
            deleteScriptMenuItem = new ToolStripMenuItem("Delete", null, DeleteScriptMenuItem_Click);
            scriptContextMenu.Items.Add(executeScriptMenuItem);
            scriptContextMenu.Items.Add(loadScriptMenuItem);
            scriptContextMenu.Items.Add(new ToolStripSeparator());
            scriptContextMenu.Items.Add(new ToolStripMenuItem("New Script", null, NewScriptMenuItem_Click));
            scriptContextMenu.Items.Add(renameScriptMenuItem);
            scriptContextMenu.Items.Add(deleteScriptMenuItem);
            scriptContextMenu.Items.Add(new ToolStripSeparator());
            scriptContextMenu.Items.Add(new ToolStripMenuItem("Open Scripts Folder", null, OpenScriptsFolderMenuItem_Click));
            scriptContextMenu.Items.Add(new ToolStripMenuItem("Refresh", null, RefreshScriptsMenuItem_Click));
            scriptContextMenu.Opening += (sender, args) =>
            {
                var selected = TryGetSelectedScriptPath(out _);
                executeScriptMenuItem.Enabled = selected;
                loadScriptMenuItem.Enabled = selected;
                renameScriptMenuItem.Enabled = selected;
                deleteScriptMenuItem.Enabled = selected;
            };

            Scriptbox.ContextMenuStrip = scriptContextMenu;
            Scriptbox.MouseDown += Scriptbox_MouseDown;
            Scriptbox.MouseDoubleClick += Scriptbox_MouseDoubleClick;
        }

        private void Scriptbox_MouseDoubleClick(object sender, MouseEventArgs e)
        {
            if (e.Button != MouseButtons.Left) return;
            int index = Scriptbox.IndexFromPoint(e.Location);
            if (index == ListBox.NoMatches) return;
            Scriptbox.SelectedIndex = index;
            if (!TryGetSelectedScriptPath(out var filePath)) return;
            try
            {
                string fileContent = File.ReadAllText(filePath);
                string tabName = Path.GetFileNameWithoutExtension(filePath);
                _ = AddNewTab(tabName, fileContent);
            }
            catch (Exception ex) when (ex is IOException || ex is UnauthorizedAccessException)
            { ShowScriptFileError("Open", ex); }
        }

        private void Scriptbox_MouseDown(object sender, MouseEventArgs e)
        {
            if (e.Button == MouseButtons.Right)
            {
                int index = Scriptbox.IndexFromPoint(e.Location);
                if (index != ListBox.NoMatches)
                    Scriptbox.SelectedIndex = index;
                else
                    Scriptbox.ClearSelected();
            }
        }

        private async void ExecuteMenuItem_Click(object sender, EventArgs e)
        {
            if (!TryGetSelectedScriptPath(out var filePath)) return;
            try
            {
                string fileContent = File.ReadAllText(filePath);
                await ExecuteSourceForSelectedClientsAsync(fileContent);
            }
            catch (Exception ex) when (ex is IOException || ex is UnauthorizedAccessException)
            { ShowScriptFileError("Execute", ex); }
        }

        private async void ExecuteForSelectedClients(string source) =>
            await ExecuteSourceForSelectedClientsAsync(source);

        private async void LoadEditorMenuItem_Click(object sender, EventArgs e)
        {
            if (!TryGetSelectedScriptPath(out var filePath)) return;
            if (currentWebView2?.CoreWebView2 == null)
            {
                MessageBox.Show("Open an editor tab first.", "Synapse X", MessageBoxButtons.OK, MessageBoxIcon.Information);
                return;
            }
            try
            {
                var tabData = File.ReadAllText(filePath);
                string script = $"SetText({JsonConvert.SerializeObject(tabData)});";
                await currentWebView2.CoreWebView2.ExecuteScriptAsync(script);
            }
            catch (Exception ex) when (ex is IOException || ex is UnauthorizedAccessException || ex is InvalidOperationException)
            { ShowScriptFileError("Load", ex); }
        }

        private static bool IsSupportedScriptName(string name) =>
            !string.IsNullOrWhiteSpace(name) && name == Path.GetFileName(name) &&
            name.IndexOfAny(Path.GetInvalidFileNameChars()) < 0 &&
            (name.EndsWith(".lua", StringComparison.OrdinalIgnoreCase) ||
             name.EndsWith(".luau", StringComparison.OrdinalIgnoreCase) ||
             name.EndsWith(".txt", StringComparison.OrdinalIgnoreCase));

        private static bool TryScriptPath(string name, out string path)
        {
            path = null;
            if (!IsSupportedScriptName(name)) return false;
            try
            {
                var root = Path.GetFullPath(UserDataPaths.Scripts).TrimEnd(Path.DirectorySeparatorChar) + Path.DirectorySeparatorChar;
                var candidate = Path.GetFullPath(Path.Combine(root, name));
                if (!candidate.StartsWith(root, StringComparison.OrdinalIgnoreCase)) return false;
                path = candidate;
                return true;
            }
            catch (Exception ex) when (ex is ArgumentException || ex is NotSupportedException ||
                                       ex is PathTooLongException)
            { return false; }
        }

        private bool TryGetSelectedScriptPath(out string path)
        {
            path = null;
            if (Scriptbox.SelectedItem is not string name || !TryScriptPath(name, out var candidate) ||
                !File.Exists(candidate)) return false;
            try
            {
                if ((File.GetAttributes(candidate) & FileAttributes.ReparsePoint) != 0) return false;
            }
            catch (Exception ex) when (ex is IOException || ex is UnauthorizedAccessException)
            { return false; }
            path = candidate;
            return true;
        }

        private static void ShowScriptFileError(string action, Exception error) =>
            MessageBox.Show($"Could not {action.ToLowerInvariant()} the script: {error.Message}",
                "Synapse X", MessageBoxButtons.OK, MessageBoxIcon.Error);

        private void NewScriptMenuItem_Click(object sender, EventArgs e)
        {
            var suggested = "New Script.lua";
            for (var number = 2; TryScriptPath(suggested, out var existing) && File.Exists(existing); number++)
                suggested = $"New Script {number}.lua";
            var name = Microsoft.VisualBasic.Interaction.InputBox("Name the new script:", "New Script", suggested).Trim();
            if (name.Length == 0) return;
            if (name.IndexOfAny(Path.GetInvalidFileNameChars()) >= 0) name = string.Empty;
            if (name.Length != 0 && Path.GetExtension(name).Length == 0) name += ".lua";
            if (!TryScriptPath(name, out var path))
            {
                MessageBox.Show("Use a file name ending in .lua, .luau, or .txt.", "New Script",
                    MessageBoxButtons.OK, MessageBoxIcon.Warning);
                return;
            }
            try
            {
                Directory.CreateDirectory(UserDataPaths.Scripts);
                using (new FileStream(path, FileMode.CreateNew, FileAccess.Write, FileShare.None)) { }
                LoadScriptsIntoScriptbox(UserDataPaths.Scripts, name);
                _ = AddNewTab(Path.GetFileNameWithoutExtension(name), string.Empty);
            }
            catch (Exception ex) when (ex is IOException || ex is UnauthorizedAccessException)
            { ShowScriptFileError("Create", ex); }
        }

        private void RenameScriptMenuItem_Click(object sender, EventArgs e)
        {
            if (!TryGetSelectedScriptPath(out var oldPath)) return;
            var oldName = Path.GetFileName(oldPath);
            var name = Microsoft.VisualBasic.Interaction.InputBox("New file name:", "Rename Script", oldName).Trim();
            if (name.Length == 0) return;
            if (name.IndexOfAny(Path.GetInvalidFileNameChars()) >= 0) name = string.Empty;
            if (name.Length != 0 && Path.GetExtension(name).Length == 0) name += Path.GetExtension(oldName);
            if (!TryScriptPath(name, out var newPath))
            {
                MessageBox.Show("Use a file name ending in .lua, .luau, or .txt.", "Rename Script",
                    MessageBoxButtons.OK, MessageBoxIcon.Warning);
                return;
            }
            if (string.Equals(oldPath, newPath, StringComparison.OrdinalIgnoreCase)) return;
            try
            {
                File.Move(oldPath, newPath);
                LoadScriptsIntoScriptbox(UserDataPaths.Scripts, name);
            }
            catch (Exception ex) when (ex is IOException || ex is UnauthorizedAccessException)
            { ShowScriptFileError("Rename", ex); }
        }

        private void DeleteScriptMenuItem_Click(object sender, EventArgs e)
        {
            if (!TryGetSelectedScriptPath(out var path)) return;
            if (MessageBox.Show($"Move {Path.GetFileName(path)} to the Recycle Bin?", "Delete Script",
                    MessageBoxButtons.YesNo, MessageBoxIcon.Warning) != DialogResult.Yes) return;
            try
            {
                Microsoft.VisualBasic.FileIO.FileSystem.DeleteFile(path,
                    Microsoft.VisualBasic.FileIO.UIOption.OnlyErrorDialogs,
                    Microsoft.VisualBasic.FileIO.RecycleOption.SendToRecycleBin);
                LoadScriptsIntoScriptbox(UserDataPaths.Scripts);
            }
            catch (Exception ex) when (ex is IOException || ex is UnauthorizedAccessException)
            { ShowScriptFileError("Delete", ex); }
        }

        private void OpenScriptsFolderMenuItem_Click(object sender, EventArgs e)
        {
            try
            {
                Directory.CreateDirectory(UserDataPaths.Scripts);
                Process.Start(new ProcessStartInfo(UserDataPaths.Scripts) { UseShellExecute = true });
            }
            catch (Exception ex) when (ex is IOException || ex is UnauthorizedAccessException || ex is System.ComponentModel.Win32Exception)
            { ShowScriptFileError("Open", ex); }
        }

        private void RefreshScriptsMenuItem_Click(object sender, EventArgs e) =>
            LoadScriptsIntoScriptbox(UserDataPaths.Scripts);

        private void LoadScriptsIntoScriptbox(string scriptsPath, string selectName = null)
        {
            try
            {
                Directory.CreateDirectory(scriptsPath);
                var selected = selectName ?? Scriptbox.SelectedItem as string;
                var names = Directory.EnumerateFiles(scriptsPath)
                    .Select(Path.GetFileName)
                    .Where(IsSupportedScriptName)
                    .OrderBy(name => name, StringComparer.OrdinalIgnoreCase)
                    .ToArray();
                Scriptbox.BeginUpdate();
                try
                {
                    Scriptbox.Items.Clear();
                    Scriptbox.Items.AddRange(names);
                    if (selected != null)
                    {
                        var match = names.FirstOrDefault(name => string.Equals(name, selected,
                            StringComparison.OrdinalIgnoreCase));
                        if (match != null) Scriptbox.SelectedItem = match;
                    }
                }
                finally { Scriptbox.EndUpdate(); }
            }
            catch (Exception ex) when (ex is IOException || ex is UnauthorizedAccessException)
            {                                                                        }
        }

        private void InitializeFileSystemWatcher(string scriptsPath)
        {
            scriptRefreshTimer = new System.Windows.Forms.Timer { Interval = 150 };
            scriptRefreshTimer.Tick += (sender, args) =>
            {
                scriptRefreshTimer?.Stop();
                LoadScriptsIntoScriptbox(UserDataPaths.Scripts);
            };
            fileSystemWatcher = new FileSystemWatcher
            {
                Path = scriptsPath,
                Filter = "*.*",
                NotifyFilter = NotifyFilters.FileName | NotifyFilters.LastWrite
            };

            fileSystemWatcher.Created += OnScriptsFolderChanged;
            fileSystemWatcher.Deleted += OnScriptsFolderChanged;
            fileSystemWatcher.Renamed += OnScriptsFolderChanged;
            fileSystemWatcher.Changed += OnScriptsFolderChanged;
            fileSystemWatcher.Error += (sender, args) => ScheduleScriptListRefresh();

            fileSystemWatcher.EnableRaisingEvents = true;
        }

        private void OnScriptsFolderChanged(object sender, FileSystemEventArgs e)
        {
            ScheduleScriptListRefresh();
        }

        private void ScheduleScriptListRefresh()
        {
            if (IsDisposed || Disposing || !IsHandleCreated) return;
            try
            {
                BeginInvoke(new MethodInvoker(() =>
                {
                    if (IsDisposed || scriptRefreshTimer == null) return;
                    scriptRefreshTimer.Stop();
                    scriptRefreshTimer.Start();
                }));
            }
            catch (ObjectDisposedException) {                          }
            catch (InvalidOperationException) {                          }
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

        protected override void OnHandleCreated(EventArgs e)
        {
            base.OnHandleCreated(e);
            SetTopMost(this.Handle);
        }

        private async void SynapseX_Load(object sender, EventArgs e)
        {
            await GlobalVariables.LoadSettingsAsync();
            // The setter only fires on a change, so a persisted "true" would
            // otherwise never create the console window at startup.
            ApplyConsoleEnabled(GlobalVariables.ConsoleEnabled);

                                                              
            if (GlobalVariables.AutoInject)
            {
                AutoInjectManager.StartAutoInjectTask();
            }

                                                
            tabControl1.Tabs.Clear();


                                                
            AddNewTabButton();
            await LoadSavedTabs();

            StartClientRefresh();
            UpdateAttachButtonState();

            await Task.Delay(1);                                                  
            this.BringToFront();
            this.TopMost = GlobalVariables.TopMostGlobal;
            this.ShowInTaskbar = true;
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

        private string GenerateRandomString(int length)
        {
            const string chars = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";
            Random random = new Random();
            return new string(Enumerable.Repeat(chars, length)
                .Select(s => s[random.Next(s.Length)]).ToArray());
        }

        private void CloseButton_Click(object sender, EventArgs e)
        {
            var result = MessageBox.Show($"Are you sure you want to close {GlobalVariables.ExploitName}?", "Confirm Exit", MessageBoxButtons.YesNo, MessageBoxIcon.Exclamation);
            if (result == DialogResult.Yes)
            {
                Application.Exit();
            }
        }

        private void MaximizeButton_Click(object sender, EventArgs e)
        {
            if (this.WindowState == FormWindowState.Normal)
            {
                this.WindowState = FormWindowState.Maximized;
            }
            else
            {
                this.WindowState = FormWindowState.Normal;
            }
        }

        private void MinimizeButton_Click(object sender, EventArgs e)
        {
            this.WindowState = FormWindowState.Minimized;
        }

        private void SetupWebView2Environment()
        {
                                                                            
            webView2FolderPath = UserDataPaths.WebView2;
        }

        private async Task AddNewTab(string tabName = null, string tabContent = null, string fileName = null)
        {
            await Task.Delay(1);                      
            int scriptNumber = Math.Max(0, tabControl1.Tabs.Count - 1);
            string baseTabText = tabName ?? $"Script {scriptNumber + 1}";
            string tabText = baseTabText;
            int count = 1;

                                            
            while (tabControl1.Tabs.Any(tab => tab.Text == tabText))
            {
                tabText = $"{baseTabText} ({count})";
                count++;
            }

            Color currentColor = tabControl1.BackColor;

                                                                                                     
            int newRed = Math.Min(currentColor.R + 68, 255);
            int newGreen = Math.Min(currentColor.G + 68, 255);
            int newBlue = Math.Min(currentColor.B + 68, 255);

                                                             
            Color newColor = Color.FromArgb(newRed, newGreen, newBlue);

            Tab newTab = new Tab
            {
                Text = tabText,
                BackColor = newColor,
                ForeColor = ThemeManager.Instance.GetThemeColor("SynapseX.TabControl.ForeColor")                               
            };

                                                  
            Microsoft.Web.WebView2.WinForms.WebView2 webView = new Microsoft.Web.WebView2.WinForms.WebView2
            {
                Dock = DockStyle.Fill
            };
            newTab.Controls.Add(webView);

            int insertIndex = addTabButton != null && tabControl1.Tabs.Contains(addTabButton)
                ? tabControl1.Tabs.IndexOf(addTabButton)
                : tabControl1.Tabs.Count;
            tabControl1.Tabs.Insert(insertIndex, newTab);
            tabControl1.SelectedTab = newTab;

            PositionAddTabButton();
            currentWebView2 = webView;

            var environment = await CoreWebView2Environment.CreateAsync(null, webView2FolderPath);
            await webView.EnsureCoreWebView2Async(environment);
            string ThemeFolder = UserDataPaths.Theme;
            string editorFilePath = Path.Combine(ThemeFolder, "editor.html");
            if (File.Exists(editorFilePath))
            {
                                                          
                GlobalVariables.CurrentEditorHTML = "file:///" + editorFilePath.Replace("\\", "/");
                                                                                              
                webView.CoreWebView2.Navigate(GlobalVariables.CurrentEditorHTML);
            }
            else
            {
                                                                              
                GlobalVariables.CurrentEditorHTML = GetEmbeddedHtmlContent("Synapse_X.Resources.editor.html");
                                                                                              
                webView.NavigateToString(GlobalVariables.CurrentEditorHTML);
            }

            webView.NavigationCompleted += async (sender, args) =>
            {
                if (webView.CoreWebView2 != null)
                {

                                                       
                    if (tabContent != null)
                    {
                        string scriptSetText = $"SetText(`{EscapeJavaScriptString(tabContent)}`);";
                        await webView.CoreWebView2.ExecuteScriptAsync(scriptSetText);
                    }
                }
                string scriptSetTheme = $"SetTheme('{GlobalVariables.CurrentEditorTheme}');";
                await webView.CoreWebView2.ExecuteScriptAsync(scriptSetTheme);
            };
            
                                                                  
        }


        private string GetEmbeddedHtmlContent(string resourceName)
        {
            var assembly = Assembly.GetExecutingAssembly();
            using (Stream stream = assembly.GetManifestResourceStream(resourceName))
            {
                if (stream == null)
                {
                    throw new InvalidOperationException("Resource not found: " + resourceName);
                }

                using (StreamReader reader = new StreamReader(stream))
                {
                    string html = reader.ReadToEnd();
                    html = EmbedJavaScriptContent(html);
                    return html;
                }
            }
        }

        private string EmbedJavaScriptContent(string html)
        {
            html = html.Replace("src=\"ace.js\"", $"src=\"data:text/javascript;base64,{GetEmbeddedResourceBase64("Synapse_X.Resources.ace.js")}\"");
            html = html.Replace("src=\"ext-language_tools.js\"", $"src=\"data:text/javascript;base64,{GetEmbeddedResourceBase64("Synapse_X.Resources.ext-language_tools.js")}\"");
            html = html.Replace("src=\"mode-lua.js\"", $"src=\"data:text/javascript;base64,{GetEmbeddedResourceBase64("Synapse_X.Resources.mode-lua.js")}\"");
            return html;
        }

        private string GetEmbeddedResourceBase64(string resourceName)
        {
            var assembly = Assembly.GetExecutingAssembly();
            using (Stream stream = assembly.GetManifestResourceStream(resourceName))
            {
                if (stream == null)
                {
                    throw new InvalidOperationException("Resource not found: " + resourceName);
                }

                using (MemoryStream ms = new MemoryStream())
                {
                    stream.CopyTo(ms);
                    return Convert.ToBase64String(ms.ToArray());
                }
            }
        }


        private void AddNewTabButton()
        {
            Color currentColor = tabControl1.BackColor;

                                                                                                     
            int newRed = Math.Min(currentColor.R + 8, 255);
            int newGreen = Math.Min(currentColor.G + 8, 255);
            int newBlue = Math.Min(currentColor.B + 8, 255);

                                                             
            Color newColor = Color.FromArgb(newRed, newGreen, newBlue);

            addTabButton = new Tab
            {
                Text = "+",
                BackColor = newColor,

                ForeColor = ThemeManager.Instance.GetThemeColor("SynapseX.TabControl.ForeColor"),                                      
                Width = tabControl1.TabSize.Height,                                        
                Height = tabControl1.TabSize.Height
            };
            tabControl1.Tabs.Add(addTabButton);
        }

        private void tabControl1_CloseTabButtonClick(object sender, CancelTabEventArgs e)
        {
            if (e.Tab.Text == "+")
            {
                // The new-tab button has nothing to close; never surface a prompt for it.
                e.Cancel = true;
                return;
            }
            if (tabControl1.Tabs.Count > 2)
            {
                if (GlobalVariables.TabClosingPrompt)
                {
                    var result = MessageBox.Show($"Are you sure you want to close {e.Tab.Text}?", "Confirm", MessageBoxButtons.YesNo, MessageBoxIcon.Exclamation);
                    if (result == DialogResult.Yes)
                    {
                                                                  
                        DeleteTabFile(e.Tab.Text);                                      
                        e.Cancel = true;
                        tabControl1.Tabs.Remove(e.Tab);
                        PositionAddTabButton();
                    }
                    else
                    {
                        e.Cancel = true;
                    }
                }
                else
                {
                                                              
                    DeleteTabFile(e.Tab.Text);                                      
                    e.Cancel = true;
                    tabControl1.Tabs.Remove(e.Tab);
                    PositionAddTabButton();
                }
            }
            else
            {
                MessageBox.Show("You cannot delete the last tab!", "Error");
                e.Cancel = true;                                                                
            }
        }

        private void DeleteTabFile(string tabName)
        {
            var tabFiles = Directory.GetFiles(tabsFolderPath, "*.json");
            foreach (var tabFile in tabFiles)
            {
                var tabData = JsonConvert.DeserializeObject<TabData>(File.ReadAllText(tabFile));
                if (tabData.Name == tabName)
                {
                    File.Delete(tabFile);
                    break;
                }
            }
        }

        private void tabControl1_TabClick(object sender, TabMouseEventArgs e)
        {
            if (e.Tab.Text == "+")
            {
                _ = AddNewTab();
            }
        }

        private void PositionAddTabButton()
        {
                                                               
            if (tabControl1.Tabs.Contains(addTabButton))
            {
                tabControl1.Tabs.Remove(addTabButton);
                tabControl1.Tabs.Add(addTabButton);
            }
        }

        private async void tabControl1_PageChanged(object sender, PageChangedEventArgs e)
        {
                                                                                           
            if (e.OldPage != null && e.OldPage.Text == "+")
            {
                await Task.Delay(1);                      
                var lastTab = tabControl1.Tabs[tabControl1.Tabs.Count - 2];
                tabControl1.SelectedTab = lastTab;
            }

                                                                    
            if (tabControl1.SelectedTab != null)
            {
                currentWebView2 = tabControl1.SelectedTab.Controls.OfType<Microsoft.Web.WebView2.WinForms.WebView2>().FirstOrDefault();
            }
        }

        private async Task LoadSavedTabs()
        {
            var tabFiles = Directory.GetFiles(tabsFolderPath, "*.json");
            int loaded = 0;
            foreach (var tabFile in tabFiles)
            {
                try
                {
                    var tabData = JsonConvert.DeserializeObject<TabData>(File.ReadAllText(tabFile));
                    if (tabData == null) continue;
                    await AddNewTab(tabData.Name, tabData.Content);
                    loaded++;
                }
                catch (Exception ex) when (ex is IOException || ex is UnauthorizedAccessException ||
                                           ex is Newtonsoft.Json.JsonException || ex is ArgumentException)
                {
                    // One damaged saved tab must not leave the editor with no tab.
                }
            }
            if (loaded == 0)
            {
                await AddNewTab("Script 1");
            }
        }

        private async void SaveTabContent(string tabName, string content, string fileName)
        {
            if (string.IsNullOrWhiteSpace(content)) return;                         

            var tabData = new TabData { Name = tabName, Content = content, FileName = fileName };
            var json = JsonConvert.SerializeObject(tabData, Formatting.Indented);
            File.WriteAllText(Path.Combine(tabsFolderPath, $"{fileName}.json"), json);
        }

        private void InitializeTabContextMenu()
        {
            tabContextMenu = new ContextMenuStrip();

                                 
            ToolStripMenuItem saveTabMenuItem = new ToolStripMenuItem("Save Tab");
            saveTabMenuItem.Click += SaveTabMenuItem_Click;
            tabContextMenu.Items.Add(saveTabMenuItem);

                                   
            ToolStripMenuItem renameTabMenuItem = new ToolStripMenuItem("Rename Tab");
            renameTabMenuItem.Click += RenameTabMenuItem_Click;
            tabContextMenu.Items.Add(renameTabMenuItem);

                                   
            ToolStripMenuItem clearTabsMenuItem = new ToolStripMenuItem("Clear Tabs");
            clearTabsMenuItem.Click += ClearTabsMenuItem_Click;
            tabContextMenu.Items.Add(clearTabsMenuItem);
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

        private void TabControl1_LayoutTabs(object sender, LayoutTabsEventArgs e)
        {
                                                      
        }

        private async void Execute_Click(object sender, EventArgs e)
        {
            if (currentWebView2 != null && currentWebView2.CoreWebView2 != null)
            {
                try
                {
                                                                    
                    string script = "GetText();";

                                         
                    string result = await currentWebView2.CoreWebView2.ExecuteScriptAsync(script);

                    if (!string.IsNullOrEmpty(result) && result != "null")
                    {
                        await ExecuteSourceForSelectedClientsAsync(DecodeEditorValue(result));
                    }
                    else
                    {
                        MessageBox.Show("Element not found or script returned null.");
                    }
                }
                catch (Exception ex)
                {
                    MessageBox.Show("Error executing script: " + ex.Message);
                }
            }
        }

        private async void Clear_Click(object sender, EventArgs e)
        {
            if (currentWebView2 != null && currentWebView2.CoreWebView2 != null)
            {
                try
                {
                    if (GlobalVariables.ClearEditorPrompt)
                    {
                        var result = MessageBox.Show($"Are you sure you want to clear this editor?", "Confirm", MessageBoxButtons.YesNo, MessageBoxIcon.Exclamation);
                        if (result == DialogResult.Yes)
                        {
                                                                            
                            string script = "ClearText();";

                                                 
                            await currentWebView2.CoreWebView2.ExecuteScriptAsync(script);
                        }
                    }
                    else
                    {
                                                                        
                        string script = "ClearText();";

                                             
                        await currentWebView2.CoreWebView2.ExecuteScriptAsync(script);
                    }
                }
                catch (Exception ex)
                {
                    MessageBox.Show("Error clearing editor: " + ex.Message);
                }
            }
        }

        private async void Attach_Click(object sender, EventArgs e)
        {
            try
            {
                var runtimes = Backend.DiscoverRuntimes();
                if (runtimes.Count == 0)
                {
                    MessageBox.Show("Open the Synapse X game first.", "Synapse X",
                                    MessageBoxButtons.OK, MessageBoxIcon.Information);
                    return;
                }
                await AttachPidsAsync(runtimes.Select(runtime => runtime.Pid).ToArray(), false);
            }
            catch (Exception ex)
            {
                MessageBox.Show(ex.Message, "Synapse X", MessageBoxButtons.OK,
                                MessageBoxIcon.Error);
            }
        }

        public async void Inject(string path, bool autoInject, int[] processIds)
        {
            try { await AttachPidsAsync(processIds, autoInject); }
            catch (Exception ex)
            {
                if (!autoInject)
                    MessageBox.Show(ex.Message, "Synapse X", MessageBoxButtons.OK,
                                    MessageBoxIcon.Error);
            }
        }
        private void SetTopMost(IntPtr handle)
        {
            SetWindowPos(handle, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE);
        }

  
        [DllImport("user32.dll")]
        private static extern bool SetWindowPos(IntPtr hWnd, IntPtr hWndInsertAfter, int X, int Y, int cx, int cy, uint uFlags);

        private static readonly IntPtr HWND_TOPMOST = new IntPtr(-1);
        private const uint SWP_NOMOVE = 0x0002;
        private const uint SWP_NOSIZE = 0x0001;

        private async void OpenFile_Click(object sender, EventArgs e)
        {
                                                                                       
            OpenFileDialog openFileDialog = new OpenFileDialog
            {
                Filter = "Text Files (*.txt)|*.txt|Lua Files (*.lua)|*.lua|Luau Files (*.luau)|*.luau|All Files (*.*)|*.*",
                Title = "Open Script File"
            };

            if (openFileDialog.ShowDialog() == DialogResult.OK)
            {
                                                         
                string filePath = openFileDialog.FileName;
                string fileContent = File.ReadAllText(filePath);

                                                                       
                if (currentWebView2 != null && currentWebView2.CoreWebView2 != null)
                {
                    try
                    {
                        string script = $"SetText(`{EscapeJavaScriptString(fileContent)}`);";
                        await currentWebView2.CoreWebView2.ExecuteScriptAsync(script);
                    }
                    catch (Exception ex)
                    {
                        MessageBox.Show("Error executing script: " + ex.Message);
                    }
                }
                else
                {
                    MessageBox.Show("No active web view found to set the text.");
                }
            }
        }

                                                                                        
        private string EscapeJavaScriptString(string value)
        {
            return value.Replace("\\", "\\\\").Replace("`", "\\`").Replace("$", "\\$");
        }

        private async void SaveFile_Click(object sender, EventArgs e)
        {
            if (currentWebView2 != null && currentWebView2.CoreWebView2 != null)
            {
                try
                {
                                                                    
                    string script = "GetText();";

                                         
                    string result = await currentWebView2.CoreWebView2.ExecuteScriptAsync(script);

                                                   
                                                                  

                                                                                   
                    if (!string.IsNullOrEmpty(result) && result != "null")
                    {

                        result = DecodeEditorValue(result);

                    }
                    else
                    {
                        MessageBox.Show("Element not found or script returned null.");
                    }


                    using (SaveFileDialog saveFileDialog = new SaveFileDialog())
                    {
                                                                          
                        saveFileDialog.InitialDirectory = UserDataPaths.Scripts;
                        saveFileDialog.Filter = "Lua Files (*.lua)|*.lua|Text Files (*.txt)|*.txt|Luau Files (*.luau)|*.luau|All Files (*.*)|*.*";
                        saveFileDialog.DefaultExt = "lua";
                        saveFileDialog.AddExtension = true;

                                                                                
                        if (!Directory.Exists(saveFileDialog.InitialDirectory))
                        {
                            Directory.CreateDirectory(saveFileDialog.InitialDirectory);
                        }

                                                             
                        if (saveFileDialog.ShowDialog() == DialogResult.OK)
                        {
                                                                         
                            File.WriteAllText(saveFileDialog.FileName, result);
                            MessageBox.Show("File saved successfully!", "Success", MessageBoxButtons.OK, MessageBoxIcon.Information);
                        }
                    }
                }
                catch (Exception ex)
                {
                    MessageBox.Show("Error executing script: " + ex.Message);
                }
            }
        }

        private void ScriptHub_Click(object sender, EventArgs e)
        {
            if (scriptHubFormInstance == null || scriptHubFormInstance.IsDisposed)
            {
                                                                           
                scriptHubFormInstance = new ScriptHub();

                                   
                scriptHubFormInstance.Show();
            }
            else
            {
                                                       
                scriptHubFormInstance.WindowState = FormWindowState.Normal;
                scriptHubFormInstance.BringToFront();
            }
        }
                                 
        private class TabData
        {
            public string Name { get; set; }
            public string Content { get; set; }
            public string FileName { get; set; }
        }

        // The library paints a close glyph on every tab when ShowCloseTabButtons
        // is on. "+" is the new-tab button, so it gets none.
        private sealed class TabStripRenderer : Manina.Windows.Forms.TabControl.TabControlRenderer
        {
            internal TabStripRenderer(Manina.Windows.Forms.TabControl control) : base(control)
            {
            }

            public override void DrawCloseButton(Graphics graphics, DrawTabParams param)
            {
                if (param.Tab != null && param.Tab.Text == "+") return;
                base.DrawCloseButton(graphics, param);
            }
        }

        private void Options_Click(object sender, EventArgs e)
        {
            if (optionsFormInstance == null || optionsFormInstance.IsDisposed)
            {
                                                                           
                optionsFormInstance = new Options();


                                   
                optionsFormInstance.Show();
            }
            else
            {
                                                       
                optionsFormInstance.WindowState = FormWindowState.Normal;
                optionsFormInstance.BringToFront();
            }
        }

        private void ExecuteFile_Click(object sender, EventArgs e)
        {
                                                                                       
            OpenFileDialog openFileDialog = new OpenFileDialog
            {
                Filter = "Text Files (*.txt)|*.txt|Lua Files (*.lua)|*.lua|Luau Files (*.luau)|*.luau|All Files (*.*)|*.*",
                Title = "Execute Script File"
            };

            if (openFileDialog.ShowDialog() == DialogResult.OK)
            {
                                                         
                string filePath = openFileDialog.FileName;
                string fileContent = File.ReadAllText(filePath);
                ExecuteForSelectedClients(fileContent);
            }
        }

        private void AddToExecutionPIDS(int processId)
        {
            if (!GlobalVariables.ExecutionPIDS.ContainsKey(processId.ToString()))
            {
                bool anySelected = GlobalVariables.ExecutionPIDS.Values.Any(value => (bool)value);
                GlobalVariables.ExecutionPIDS[processId.ToString()] = !anySelected;
            }
        }

        private void RemoveFromExecutionPIDS(int processId)
        {
            if (GlobalVariables.ExecutionPIDS.ContainsKey(processId.ToString()))
            {
                GlobalVariables.ExecutionPIDS.Remove(processId.ToString());
            }
        }

    }
}
