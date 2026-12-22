using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.Diagnostics;
using System.Drawing;
using System.IO;
using System.Linq;
using System.Text;
using System.Threading;
using System.Threading.Tasks;
using System.Windows.Forms;
using Microsoft.Web.WebView2.WinForms;
using static System.Windows.Forms.DataFormats;
using Application = System.Windows.Forms.Application;
using Clipboard = System.Windows.Forms.Clipboard;
using MessageBox = System.Windows.Forms.MessageBox;
using Point = System.Drawing.Point;
using Timer = System.Windows.Forms.Timer;

namespace Synapse_X
{
    public partial class Options : Form
    {
        private bool topBarMouseDown;
        private Point offset;
        private Timer fadeInTimer;
        private ClientManager clientFormInstance;

        public Options()
        {
            InitializeComponent();
            ThemeManager.Instance.ApplyTheme(this);
            synlabel.Text = $"{GlobalVariables.ExploitName} - Options";
            string ranString = GenerateRandomString(12);
            this.Text = ranString;
            this.ShowInTaskbar = true;
            this.TopMost = GlobalVariables.TopMostGlobal;

            this.Opacity = 0;                            

                                                     
            fadeInTimer = new Timer();
            fadeInTimer.Interval = 5;                                 
            fadeInTimer.Tick += FadeInTimer_Tick;
            fadeInTimer.Start();

            ClearEditorPrompt.Checked = GlobalVariables.ClearEditorPrompt;
            AutoInject.Checked = GlobalVariables.AutoInject;
            TopMostCheck.Checked = GlobalVariables.TopMostGlobal;
            TabClosingPrompt.Checked = GlobalVariables.TabClosingPrompt;
            UnlockFPS.Checked = GlobalVariables.UnlockFPS;
            ConsoleEnabled.Checked = GlobalVariables.ConsoleEnabled;
            McpEnabled.Checked = GlobalVariables.McpEnabled;

            

            var editorThemes = ThemeManager.Instance.GetEditorThemes();

                                                                                                      
            var validThemes = editorThemes.Where(theme => !string.IsNullOrEmpty(theme.ToString())).ToList();

            if (validThemes.Count > 0)
            {
                PopulateEditorThemes();
            } else
            {
                int index = comboBox1.FindStringExact(GlobalVariables.CurrentEditorTheme);

                if (index != -1)
                {
                    comboBox1.SelectedIndex = index;
                    comboBox1.SelectedItem = GlobalVariables.CurrentEditorTheme;
                }
                else
                {
                    comboBox1.SelectedIndex = 0;
                    comboBox1.SelectedItem = GlobalVariables.CurrentEditorTheme;
                }
            }
        }
        private void PopulateEditorThemes()
        {
                                   
            comboBox1.Items.Clear();

                                                      
            var editorThemes = ThemeManager.Instance.GetEditorThemes();

                                                    
            foreach (var theme in editorThemes)
            {
                comboBox1.Items.Add(theme.ToString());
            }

            int index = comboBox1.FindStringExact(GlobalVariables.CurrentEditorTheme);

            if (index != -1)
            {
                comboBox1.SelectedIndex = index;
            }
            else
            {
                comboBox1.SelectedIndex = 0;
            }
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

        private string GenerateRandomString(int length)
        {
            const string chars = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";
            Random random = new Random();
            return new string(Enumerable.Repeat(chars, length)
                .Select(s => s[random.Next(s.Length)]).ToArray());
        }

        private void ClearEditorPrompt_CheckedChanged(object sender, EventArgs e)
        {
            CheckBox checkBox = sender as CheckBox;
            if (checkBox != null)
            {
                GlobalVariables.ClearEditorPrompt = checkBox.Checked;
            }
        }

        private void TopMost_CheckedChanged(object sender, EventArgs e)
        {
            CheckBox checkBox = sender as CheckBox;
            if (checkBox != null)
            {
                GlobalVariables.TopMostGlobal = checkBox.Checked;
                this.TopMost = GlobalVariables.TopMostGlobal;
            }
        }

        private void TabClosingPrompt_CheckedChanged(object sender, EventArgs e)
        {
            CheckBox checkBox = sender as CheckBox;
            if (checkBox != null)
            {
                GlobalVariables.TabClosingPrompt = checkBox.Checked;
            }
        }

        private void UnlockFPS_CheckedChanged(object sender, EventArgs e)
        {
            CheckBox checkBox = sender as CheckBox;
            if (checkBox != null)
            {
                GlobalVariables.UnlockFPS = checkBox.Checked;
            }
        }

        private void AutoInject_CheckedChanged(object sender, EventArgs e)
        {
            CheckBox checkBox = sender as CheckBox;
            if (checkBox != null)
            {
                GlobalVariables.AutoInject = checkBox.Checked;
            }
        }

        private void ConsoleEnabled_CheckedChanged(object sender, EventArgs e)
        {
            CheckBox checkBox = sender as CheckBox;
            if (checkBox != null)
            {
                GlobalVariables.ConsoleEnabled = checkBox.Checked;
            }
        }

        private void McpEnabled_CheckedChanged(object sender, EventArgs e)
        {
            if (sender is CheckBox checkBox)
            {
                GlobalVariables.McpEnabled = checkBox.Checked;
            }
        }

        internal void SyncConsoleEnabled(bool enabled)
        {
            if (IsDisposed || ConsoleEnabled.Checked == enabled) return;
            ConsoleEnabled.Checked = enabled;
        }

        private void Form4_Load(object sender, EventArgs e)
        {
            CustomComboBoxHelper.ApplyCustomDrawing(comboBox1);
        }

        private void label1_Click(object sender, EventArgs e)
        {

        }

        private void comboBox1_SelectedIndexChanged(object sender, EventArgs e)
        {
                                                              
            string selectedTheme = comboBox1.SelectedItem.ToString();
            GlobalVariables.CurrentEditorTheme = selectedTheme;
                                                                       
            Manina.Windows.Forms.TabControl tabControl = SynapseX.Instance.MainTabControl;

                                                             
            foreach (var tabPage in tabControl.Tabs)
            {
                                                               
                foreach (Control tabPageControl in tabPage.Controls)
                {
                    if (tabPageControl is Microsoft.Web.WebView2.WinForms.WebView2 webView2)
                    {
                                                              
                        string script = $"SetTheme('{selectedTheme}');";
                        webView2.ExecuteScriptAsync(script);
                    }
                }
            }

        }

        private void Minimize_Click(object sender, EventArgs e)
        {
            this.WindowState = FormWindowState.Minimized;
        }

        private void Reset_Click(object sender, EventArgs e)
        {
                                    
            DialogResult result = MessageBox.Show("Are you sure you want to reset the settings? This will delete the settings.txt file and restart the program.", "Confirm Reset", MessageBoxButtons.YesNo, MessageBoxIcon.Warning);

                                      
            if (result == DialogResult.Yes)
            {
                string filePath = UserDataPaths.Settings;

                                           
                if (File.Exists(filePath))
                {
                    try
                    {
                        GlobalVariables.noSave = true;
                                          
                        File.Delete(filePath);

                                                  
                        Application.Restart();
                    }
                    catch (Exception ex)
                    {
                                                                     
                        MessageBox.Show($"Failed to delete settings.txt: {ex.Message}", "Error", MessageBoxButtons.OK, MessageBoxIcon.Error);
                    }
                }
                else
                {
                    GlobalVariables.noSave = true;
                                              
                    Application.Restart();
                }
            }
        }

        private void ClientManager_Click(object sender, EventArgs e)
        {
            SynapseX.Instance.RefreshAttachedClients();
            if (clientFormInstance == null || clientFormInstance.IsDisposed)
            {
                                                                           
                clientFormInstance = new ClientManager();


                                   
                clientFormInstance.Show();
            }
            else
            {
                                                       
                clientFormInstance.WindowState = FormWindowState.Normal;
                clientFormInstance.BringToFront();
            }
        }

        private void AutoExecFolder_Click(object sender, EventArgs e)
        {
            OpenFolder(UserDataPaths.AutoExec);
        }

        private void WorkspaceFolder_Click(object sender, EventArgs e)
        {
             // The workspace sits beside autoexec under the Synapse X folder, as
            // its own directory; the executor resolves the same path.
            var local = Environment.GetEnvironmentVariable("LOCALAPPDATA");
            var root = string.IsNullOrEmpty(local) ? Path.GetTempPath() : local;
            OpenFolder(Path.GetFullPath(Path.Combine(root, "Synapse X", "workspace")));
        }

        private void OpenFolder(string path)
        {
            try
            {
                Directory.CreateDirectory(path);
                Process.Start(new ProcessStartInfo(path) { UseShellExecute = true });
            }
            catch (Exception ex)
            {
                MessageBox.Show(this, $"Could not open the folder: {ex.Message}",
                    "Synapse X", MessageBoxButtons.OK, MessageBoxIcon.Error);
            }
        }
    }
}
