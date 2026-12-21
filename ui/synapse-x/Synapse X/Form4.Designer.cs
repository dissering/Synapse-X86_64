namespace Synapse_X
{
    partial class Options
    {
                     
                                       
                      
        private System.ComponentModel.IContainer components = null;

                     
                                              
                      
                                                                                                           
        protected override void Dispose(bool disposing)
        {
            if (disposing && (components != null))
            {
                components.Dispose();
            }
            base.Dispose(disposing);
        }

        #region Windows Form Designer generated code

                     
                                                                
                                                             
                      
        private void InitializeComponent()
        {
            System.ComponentModel.ComponentResourceManager resources = new System.ComponentModel.ComponentResourceManager(typeof(Options));
            this.TopBar = new System.Windows.Forms.Panel();
            this.Minimize = new System.Windows.Forms.Button();
            this.Close = new System.Windows.Forms.Button();
            this.synlabel = new System.Windows.Forms.Label();
            this.Logo = new System.Windows.Forms.PictureBox();
            this.TabClosingPrompt = new System.Windows.Forms.CheckBox();
            this.ClearEditorPrompt = new System.Windows.Forms.CheckBox();
            this.TopMostCheck = new System.Windows.Forms.CheckBox();
            this.UnlockFPS = new System.Windows.Forms.CheckBox();
            this.AutoInject = new System.Windows.Forms.CheckBox();
            this.ConsoleEnabled = new System.Windows.Forms.CheckBox();
            this.McpEnabled = new System.Windows.Forms.CheckBox();
            this.comboBox1 = new System.Windows.Forms.ComboBox();
            this.label1 = new System.Windows.Forms.Label();
            this.ClientManager = new System.Windows.Forms.Button();
            this.AutoExecFolder = new System.Windows.Forms.Button();
            this.WorkspaceFolder = new System.Windows.Forms.Button();
            this.Reset = new System.Windows.Forms.Button();
            this.mainPanel = new System.Windows.Forms.Panel();
            this.TopBar.SuspendLayout();
            ((System.ComponentModel.ISupportInitialize)(this.Logo)).BeginInit();
            this.mainPanel.SuspendLayout();
            this.SuspendLayout();
               
                     
               
            this.TopBar.BackColor = System.Drawing.Color.FromArgb(((int)(((byte)(61)))), ((int)(((byte)(61)))), ((int)(((byte)(61)))));
            this.TopBar.Controls.Add(this.Minimize);
            this.TopBar.Controls.Add(this.Close);
            this.TopBar.Controls.Add(this.synlabel);
            this.TopBar.Controls.Add(this.Logo);
            this.TopBar.Dock = System.Windows.Forms.DockStyle.Top;
            this.TopBar.Location = new System.Drawing.Point(0, 0);
            this.TopBar.Name = "TopBar";
            this.TopBar.Size = new System.Drawing.Size(330, 31);
            this.TopBar.TabIndex = 2;
            this.TopBar.MouseDown += new System.Windows.Forms.MouseEventHandler(this.panel1_MouseDown);
            this.TopBar.MouseMove += new System.Windows.Forms.MouseEventHandler(this.panel1_MouseMove);
            this.TopBar.MouseUp += new System.Windows.Forms.MouseEventHandler(this.panel1_MouseUp);
               
                       
               
            this.Minimize.Anchor = ((System.Windows.Forms.AnchorStyles)((System.Windows.Forms.AnchorStyles.Top | System.Windows.Forms.AnchorStyles.Right)));
            this.Minimize.BackColor = System.Drawing.Color.FromArgb(((int)(((byte)(61)))), ((int)(((byte)(61)))), ((int)(((byte)(61)))));
            this.Minimize.FlatAppearance.BorderSize = 0;
            this.Minimize.FlatAppearance.MouseDownBackColor = System.Drawing.Color.FromArgb(((int)(((byte)(54)))), ((int)(((byte)(72)))), ((int)(((byte)(88)))));
            this.Minimize.FlatAppearance.MouseOverBackColor = System.Drawing.Color.FromArgb(((int)(((byte)(44)))), ((int)(((byte)(62)))), ((int)(((byte)(78)))));
            this.Minimize.FlatStyle = System.Windows.Forms.FlatStyle.Flat;
            this.Minimize.Font = new System.Drawing.Font("Segoe UI", 8.25F, System.Drawing.FontStyle.Regular, System.Drawing.GraphicsUnit.Point);
            this.Minimize.ForeColor = System.Drawing.Color.White;
            this.Minimize.Location = new System.Drawing.Point(284, 0);
            this.Minimize.Name = "Minimize";
            this.Minimize.Size = new System.Drawing.Size(20, 23);
            this.Minimize.TabIndex = 4;
            this.Minimize.Text = "_";
            this.Minimize.UseVisualStyleBackColor = false;
            this.Minimize.Click += new System.EventHandler(this.Minimize_Click);
            this.Minimize.MouseEnter += new System.EventHandler(this.FlatButton_MouseEnter);
            this.Minimize.MouseLeave += new System.EventHandler(this.FlatButton_MouseLeave);
               
                    
               
            this.Close.Anchor = ((System.Windows.Forms.AnchorStyles)((System.Windows.Forms.AnchorStyles.Top | System.Windows.Forms.AnchorStyles.Right)));
            this.Close.BackColor = System.Drawing.Color.FromArgb(((int)(((byte)(61)))), ((int)(((byte)(61)))), ((int)(((byte)(61)))));
            this.Close.FlatAppearance.BorderSize = 0;
            this.Close.FlatAppearance.MouseDownBackColor = System.Drawing.Color.FromArgb(((int)(((byte)(54)))), ((int)(((byte)(72)))), ((int)(((byte)(88)))));
            this.Close.FlatAppearance.MouseOverBackColor = System.Drawing.Color.FromArgb(((int)(((byte)(44)))), ((int)(((byte)(62)))), ((int)(((byte)(78)))));
            this.Close.FlatStyle = System.Windows.Forms.FlatStyle.Flat;
            this.Close.Font = new System.Drawing.Font("Segoe UI", 8.25F, System.Drawing.FontStyle.Regular, System.Drawing.GraphicsUnit.Point);
            this.Close.ForeColor = System.Drawing.Color.White;
            this.Close.Location = new System.Drawing.Point(310, 0);
            this.Close.Name = "Close";
            this.Close.Size = new System.Drawing.Size(20, 23);
            this.Close.TabIndex = 3;
            this.Close.Text = "X";
            this.Close.UseVisualStyleBackColor = false;
            this.Close.Click += new System.EventHandler(this.CloseBtn_Click);
            this.Close.MouseEnter += new System.EventHandler(this.FlatButton_MouseEnter);
            this.Close.MouseLeave += new System.EventHandler(this.FlatButton_MouseLeave);
               
                       
               
            this.synlabel.Anchor = ((System.Windows.Forms.AnchorStyles)(((System.Windows.Forms.AnchorStyles.Top | System.Windows.Forms.AnchorStyles.Left) 
            | System.Windows.Forms.AnchorStyles.Right)));
            this.synlabel.BackColor = System.Drawing.Color.Transparent;
            this.synlabel.Font = new System.Drawing.Font("Segoe UI Semibold", 9.5F, System.Drawing.FontStyle.Bold, System.Drawing.GraphicsUnit.Point);
            this.synlabel.ForeColor = System.Drawing.Color.White;
            this.synlabel.Location = new System.Drawing.Point(51, 0);
            this.synlabel.Name = "synlabel";
            this.synlabel.Size = new System.Drawing.Size(227, 31);
            this.synlabel.TabIndex = 1;
            this.synlabel.Text = "Synapse X - Options";
            this.synlabel.TextAlign = System.Drawing.ContentAlignment.MiddleCenter;
            this.synlabel.MouseDown += new System.Windows.Forms.MouseEventHandler(this.panel1_MouseDown);
            this.synlabel.MouseMove += new System.Windows.Forms.MouseEventHandler(this.panel1_MouseMove);
            this.synlabel.MouseUp += new System.Windows.Forms.MouseEventHandler(this.panel1_MouseUp);
               
                   
               
            this.Logo.BackgroundImage = global::Synapse_X.Properties.Resources.syn2_JoE_icon;
            this.Logo.BackgroundImageLayout = System.Windows.Forms.ImageLayout.Stretch;
            this.Logo.Location = new System.Drawing.Point(4, 4);
            this.Logo.Name = "Logo";
            this.Logo.Size = new System.Drawing.Size(23, 23);
            this.Logo.TabIndex = 0;
            this.Logo.TabStop = false;
               
                               
               
            this.TabClosingPrompt.AutoSize = true;
            this.TabClosingPrompt.FlatStyle = System.Windows.Forms.FlatStyle.Flat;
            this.TabClosingPrompt.Font = new System.Drawing.Font("Calibri", 12F, System.Drawing.FontStyle.Bold, System.Drawing.GraphicsUnit.Point);
            this.TabClosingPrompt.ForeColor = System.Drawing.Color.White;
            this.TabClosingPrompt.Location = new System.Drawing.Point(17, 109);
            this.TabClosingPrompt.Name = "TabClosingPrompt";
            this.TabClosingPrompt.Size = new System.Drawing.Size(265, 23);
            this.TabClosingPrompt.TabIndex = 3;
            this.TabClosingPrompt.Text = "                           Tab Closing Prompt";
            this.TabClosingPrompt.UseVisualStyleBackColor = true;
            this.TabClosingPrompt.CheckedChanged += new System.EventHandler(this.TabClosingPrompt_CheckedChanged);
               
                                
               
            this.ClearEditorPrompt.AutoSize = true;
            this.ClearEditorPrompt.FlatStyle = System.Windows.Forms.FlatStyle.Flat;
            this.ClearEditorPrompt.Font = new System.Drawing.Font("Calibri", 12F, System.Drawing.FontStyle.Bold, System.Drawing.GraphicsUnit.Point);
            this.ClearEditorPrompt.ForeColor = System.Drawing.Color.White;
            this.ClearEditorPrompt.Location = new System.Drawing.Point(17, 76);
            this.ClearEditorPrompt.Name = "ClearEditorPrompt";
            this.ClearEditorPrompt.Size = new System.Drawing.Size(265, 23);
            this.ClearEditorPrompt.TabIndex = 3;
            this.ClearEditorPrompt.Text = "                          Clear Editor Prompt";
            this.ClearEditorPrompt.UseVisualStyleBackColor = true;
            this.ClearEditorPrompt.CheckedChanged += new System.EventHandler(this.ClearEditorPrompt_CheckedChanged);
               
                           
               
            this.TopMostCheck.AutoSize = true;
            this.TopMostCheck.FlatStyle = System.Windows.Forms.FlatStyle.Flat;
            this.TopMostCheck.Font = new System.Drawing.Font("Calibri", 12F, System.Drawing.FontStyle.Bold, System.Drawing.GraphicsUnit.Point);
            this.TopMostCheck.ForeColor = System.Drawing.Color.White;
            this.TopMostCheck.Location = new System.Drawing.Point(17, 142);
            this.TopMostCheck.Name = "TopMostCheck";
            this.TopMostCheck.Size = new System.Drawing.Size(265, 23);
            this.TopMostCheck.TabIndex = 3;
            this.TopMostCheck.Text = "                                            Top Most";
            this.TopMostCheck.UseVisualStyleBackColor = true;
            this.TopMostCheck.CheckedChanged += new System.EventHandler(this.TopMost_CheckedChanged);
               
                        
               
            this.UnlockFPS.AutoSize = true;
            this.UnlockFPS.FlatStyle = System.Windows.Forms.FlatStyle.Flat;
            this.UnlockFPS.Font = new System.Drawing.Font("Calibri", 12F, System.Drawing.FontStyle.Bold, System.Drawing.GraphicsUnit.Point);
            this.UnlockFPS.ForeColor = System.Drawing.Color.White;
            this.UnlockFPS.Location = new System.Drawing.Point(17, 45);
            this.UnlockFPS.Name = "UnlockFPS";
            this.UnlockFPS.Size = new System.Drawing.Size(264, 23);
            this.UnlockFPS.TabIndex = 3;
            this.UnlockFPS.Text = "                                         Unlock FPS";
            this.UnlockFPS.UseVisualStyleBackColor = true;
            this.UnlockFPS.CheckedChanged += new System.EventHandler(this.UnlockFPS_CheckedChanged);
               
                         
               
            this.AutoInject.AutoSize = true;
            this.AutoInject.FlatStyle = System.Windows.Forms.FlatStyle.Flat;
            this.AutoInject.Font = new System.Drawing.Font("Calibri", 12F, System.Drawing.FontStyle.Bold, System.Drawing.GraphicsUnit.Point);
            this.AutoInject.ForeColor = System.Drawing.Color.White;
            this.AutoInject.Location = new System.Drawing.Point(17, 12);
            this.AutoInject.Name = "AutoInject";
            this.AutoInject.Size = new System.Drawing.Size(265, 23);
            this.AutoInject.TabIndex = 3;
            this.AutoInject.Text = "                                         Auto Inject";
            this.AutoInject.UseVisualStyleBackColor = true;
            this.AutoInject.CheckedChanged += new System.EventHandler(this.AutoInject_CheckedChanged);

            this.ConsoleEnabled.AutoSize = true;
            this.ConsoleEnabled.FlatStyle = System.Windows.Forms.FlatStyle.Flat;
            this.ConsoleEnabled.Font = new System.Drawing.Font("Calibri", 12F, System.Drawing.FontStyle.Bold, System.Drawing.GraphicsUnit.Point);
            this.ConsoleEnabled.ForeColor = System.Drawing.Color.White;
            this.ConsoleEnabled.Location = new System.Drawing.Point(17, 175);
            this.ConsoleEnabled.Name = "ConsoleEnabled";
            this.ConsoleEnabled.Size = new System.Drawing.Size(265, 23);
            this.ConsoleEnabled.TabIndex = 3;
            this.ConsoleEnabled.Text = "                                         Show Console";
            this.ConsoleEnabled.UseVisualStyleBackColor = true;
            this.ConsoleEnabled.CheckedChanged += new System.EventHandler(this.ConsoleEnabled_CheckedChanged);

            this.McpEnabled.AutoSize = true;
            this.McpEnabled.FlatStyle = System.Windows.Forms.FlatStyle.Flat;
            this.McpEnabled.Font = new System.Drawing.Font("Calibri", 12F, System.Drawing.FontStyle.Bold, System.Drawing.GraphicsUnit.Point);
            this.McpEnabled.ForeColor = System.Drawing.Color.White;
            this.McpEnabled.Location = new System.Drawing.Point(17, 205);
            this.McpEnabled.Name = "McpEnabled";
            this.McpEnabled.Size = new System.Drawing.Size(265, 23);
            this.McpEnabled.TabIndex = 4;
            this.McpEnabled.Text = "                                         Enable Synapse MCP";
            this.McpEnabled.UseVisualStyleBackColor = true;
            this.McpEnabled.CheckedChanged += new System.EventHandler(this.McpEnabled_CheckedChanged);
               
                        
               
            this.comboBox1.BackColor = System.Drawing.Color.FromArgb(((int)(((byte)(61)))), ((int)(((byte)(61)))), ((int)(((byte)(61)))));
            this.comboBox1.DrawMode = System.Windows.Forms.DrawMode.OwnerDrawFixed;
            this.comboBox1.FlatStyle = System.Windows.Forms.FlatStyle.Flat;
            this.comboBox1.FormattingEnabled = true;
            this.comboBox1.Items.AddRange(new object[] {
            "tomorrow_night_eighties",
            "tomorrow_night",
            "tomorrow_night_blue",
            "tomorrow_night_bright",
            "chrome",
            "clouds",
            "crimson_editor",
            "dawn",
            "dreamweaver",
            "eclipse",
            "github",
            "iplastic",
            "katzenmilch",
            "kuroir",
            "solarized_light",
            "sqlserver",
            "textmate",
            "tomorrow",
            "xcode",
            "ambiance",
            "chaos",
            "clouds_midnight",
            "cobalt",
            "dracula",
            "gob",
            "gruvbox",
            "idle_fingers",
            "kr_theme",
            "merbivore",
            "merbivore_soft",
            "mono_industrial",
            "monokai",
            "pastel_on_dark",
            "solarized_dark",
            "terminal",
            "twilight"});
            this.comboBox1.Location = new System.Drawing.Point(17, 279);
            this.comboBox1.Name = "comboBox1";
            this.comboBox1.Size = new System.Drawing.Size(273, 24);
            this.comboBox1.TabIndex = 4;
            this.comboBox1.SelectedIndexChanged += new System.EventHandler(this.comboBox1_SelectedIndexChanged);
               
                     
               
            this.label1.AutoSize = true;
            this.label1.Font = new System.Drawing.Font("Segoe UI Semibold", 9F, System.Drawing.FontStyle.Bold, System.Drawing.GraphicsUnit.Point);
            this.label1.ForeColor = System.Drawing.Color.White;
            this.label1.Location = new System.Drawing.Point(116, 261);
            this.label1.Name = "label1";
            this.label1.Size = new System.Drawing.Size(78, 15);
            this.label1.TabIndex = 5;
            this.label1.Text = "Editor Theme";
            this.label1.Click += new System.EventHandler(this.label1_Click);
               
                            
               
            this.ClientManager.Anchor = ((System.Windows.Forms.AnchorStyles)((System.Windows.Forms.AnchorStyles.Bottom | System.Windows.Forms.AnchorStyles.Left)));
            this.ClientManager.BackColor = System.Drawing.Color.FromArgb(((int)(((byte)(61)))), ((int)(((byte)(61)))), ((int)(((byte)(61)))));
            this.ClientManager.FlatAppearance.BorderSize = 0;
            this.ClientManager.FlatAppearance.MouseDownBackColor = System.Drawing.Color.FromArgb(((int)(((byte)(54)))), ((int)(((byte)(72)))), ((int)(((byte)(88)))));
            this.ClientManager.FlatAppearance.MouseOverBackColor = System.Drawing.Color.FromArgb(((int)(((byte)(44)))), ((int)(((byte)(61)))), ((int)(((byte)(80)))));
            this.ClientManager.FlatStyle = System.Windows.Forms.FlatStyle.Flat;
            this.ClientManager.Font = new System.Drawing.Font("Segoe UI", 8F, System.Drawing.FontStyle.Regular, System.Drawing.GraphicsUnit.Point);
            this.ClientManager.ForeColor = System.Drawing.Color.White;
            this.ClientManager.Location = new System.Drawing.Point(50, 220);
            this.ClientManager.Name = "ClientManager";
            this.ClientManager.Size = new System.Drawing.Size(205, 26);
            this.ClientManager.TabIndex = 9;
            this.ClientManager.Text = "Client Manager";
            this.ClientManager.UseVisualStyleBackColor = false;
            this.ClientManager.Click += new System.EventHandler(this.ClientManager_Click);
            this.ClientManager.MouseEnter += new System.EventHandler(this.FlatButton_MouseEnter);
            this.ClientManager.MouseLeave += new System.EventHandler(this.FlatButton_MouseLeave);
               
                             
               
            this.AutoExecFolder.Anchor = ((System.Windows.Forms.AnchorStyles)((System.Windows.Forms.AnchorStyles.Bottom | System.Windows.Forms.AnchorStyles.Left)));
            this.AutoExecFolder.BackColor = System.Drawing.Color.FromArgb(((int)(((byte)(61)))), ((int)(((byte)(61)))), ((int)(((byte)(61)))));
            this.AutoExecFolder.FlatAppearance.BorderSize = 0;
            this.AutoExecFolder.FlatAppearance.MouseDownBackColor = System.Drawing.Color.FromArgb(((int)(((byte)(54)))), ((int)(((byte)(72)))), ((int)(((byte)(88)))));
            this.AutoExecFolder.FlatAppearance.MouseOverBackColor = System.Drawing.Color.FromArgb(((int)(((byte)(44)))), ((int)(((byte)(61)))), ((int)(((byte)(80)))));
            this.AutoExecFolder.FlatStyle = System.Windows.Forms.FlatStyle.Flat;
            this.AutoExecFolder.Font = new System.Drawing.Font("Segoe UI", 8F, System.Drawing.FontStyle.Regular, System.Drawing.GraphicsUnit.Point);
            this.AutoExecFolder.ForeColor = System.Drawing.Color.White;
            this.AutoExecFolder.Location = new System.Drawing.Point(17, 311);
            this.AutoExecFolder.Name = "AutoExecFolder";
            this.AutoExecFolder.Size = new System.Drawing.Size(132, 26);
            this.AutoExecFolder.TabIndex = 10;
            this.AutoExecFolder.Text = "Auto Exec";
            this.AutoExecFolder.UseVisualStyleBackColor = false;
            this.AutoExecFolder.Click += new System.EventHandler(this.AutoExecFolder_Click);
            this.AutoExecFolder.MouseEnter += new System.EventHandler(this.FlatButton_MouseEnter);
            this.AutoExecFolder.MouseLeave += new System.EventHandler(this.FlatButton_MouseLeave);
               
                              
               
            this.WorkspaceFolder.Anchor = ((System.Windows.Forms.AnchorStyles)((System.Windows.Forms.AnchorStyles.Bottom | System.Windows.Forms.AnchorStyles.Left)));
            this.WorkspaceFolder.BackColor = System.Drawing.Color.FromArgb(((int)(((byte)(61)))), ((int)(((byte)(61)))), ((int)(((byte)(61)))));
            this.WorkspaceFolder.FlatAppearance.BorderSize = 0;
            this.WorkspaceFolder.FlatAppearance.MouseDownBackColor = System.Drawing.Color.FromArgb(((int)(((byte)(54)))), ((int)(((byte)(72)))), ((int)(((byte)(88)))));
            this.WorkspaceFolder.FlatAppearance.MouseOverBackColor = System.Drawing.Color.FromArgb(((int)(((byte)(44)))), ((int)(((byte)(61)))), ((int)(((byte)(80)))));
            this.WorkspaceFolder.FlatStyle = System.Windows.Forms.FlatStyle.Flat;
            this.WorkspaceFolder.Font = new System.Drawing.Font("Segoe UI", 8F, System.Drawing.FontStyle.Regular, System.Drawing.GraphicsUnit.Point);
            this.WorkspaceFolder.ForeColor = System.Drawing.Color.White;
            this.WorkspaceFolder.Location = new System.Drawing.Point(158, 311);
            this.WorkspaceFolder.Name = "WorkspaceFolder";
            this.WorkspaceFolder.Size = new System.Drawing.Size(132, 26);
            this.WorkspaceFolder.TabIndex = 11;
            this.WorkspaceFolder.Text = "Workspace";
            this.WorkspaceFolder.UseVisualStyleBackColor = false;
            this.WorkspaceFolder.Click += new System.EventHandler(this.WorkspaceFolder_Click);
            this.WorkspaceFolder.MouseEnter += new System.EventHandler(this.FlatButton_MouseEnter);
            this.WorkspaceFolder.MouseLeave += new System.EventHandler(this.FlatButton_MouseLeave);
               
                    
               
            this.Reset.Anchor = ((System.Windows.Forms.AnchorStyles)((System.Windows.Forms.AnchorStyles.Bottom | System.Windows.Forms.AnchorStyles.Left)));
            this.Reset.BackColor = System.Drawing.Color.FromArgb(((int)(((byte)(61)))), ((int)(((byte)(61)))), ((int)(((byte)(61)))));
            this.Reset.FlatAppearance.BorderSize = 0;
            this.Reset.FlatAppearance.MouseDownBackColor = System.Drawing.Color.FromArgb(((int)(((byte)(54)))), ((int)(((byte)(72)))), ((int)(((byte)(88)))));
            this.Reset.FlatAppearance.MouseOverBackColor = System.Drawing.Color.FromArgb(((int)(((byte)(44)))), ((int)(((byte)(61)))), ((int)(((byte)(80)))));
            this.Reset.FlatStyle = System.Windows.Forms.FlatStyle.Flat;
            this.Reset.Font = new System.Drawing.Font("Segoe UI", 8F, System.Drawing.FontStyle.Regular, System.Drawing.GraphicsUnit.Point);
            this.Reset.ForeColor = System.Drawing.Color.White;
            this.Reset.Location = new System.Drawing.Point(50, 341);
            this.Reset.Name = "Reset";
            this.Reset.Size = new System.Drawing.Size(205, 26);
            this.Reset.TabIndex = 12;
            this.Reset.Text = "Reset Settings";
            this.Reset.UseVisualStyleBackColor = false;
            this.Reset.Click += new System.EventHandler(this.Reset_Click);
            this.Reset.MouseEnter += new System.EventHandler(this.FlatButton_MouseEnter);
            this.Reset.MouseLeave += new System.EventHandler(this.FlatButton_MouseLeave);
               
                        
               
            this.mainPanel.BackColor = System.Drawing.Color.FromArgb(((int)(((byte)(30)))), ((int)(((byte)(30)))), ((int)(((byte)(30)))));
            this.mainPanel.Controls.Add(this.Reset);
            this.mainPanel.Controls.Add(this.WorkspaceFolder);
            this.mainPanel.Controls.Add(this.AutoExecFolder);
            this.mainPanel.Controls.Add(this.ClientManager);
            this.mainPanel.Controls.Add(this.label1);
            this.mainPanel.Controls.Add(this.comboBox1);
            this.mainPanel.Controls.Add(this.AutoInject);
            this.mainPanel.Controls.Add(this.ConsoleEnabled);
            this.mainPanel.Controls.Add(this.McpEnabled);
            this.mainPanel.Controls.Add(this.UnlockFPS);
            this.mainPanel.Controls.Add(this.TopMostCheck);
            this.mainPanel.Controls.Add(this.ClearEditorPrompt);
            this.mainPanel.Controls.Add(this.TabClosingPrompt);
            this.mainPanel.Location = new System.Drawing.Point(12, 37);
            this.mainPanel.Name = "mainPanel";
            this.mainPanel.Size = new System.Drawing.Size(306, 381);
            this.mainPanel.TabIndex = 4;
               
                      
               
            this.AutoScaleDimensions = new System.Drawing.SizeF(7F, 15F);
            this.AutoScaleMode = System.Windows.Forms.AutoScaleMode.Font;
            this.BackColor = System.Drawing.Color.FromArgb(((int)(((byte)(51)))), ((int)(((byte)(51)))), ((int)(((byte)(51)))));
            this.ClientSize = new System.Drawing.Size(330, 430);
            this.Controls.Add(this.mainPanel);
            this.Controls.Add(this.TopBar);
            this.FormBorderStyle = System.Windows.Forms.FormBorderStyle.None;
            this.Icon = ((System.Drawing.Icon)(resources.GetObject("$this.Icon")));
            this.Name = "Options";
            this.StartPosition = System.Windows.Forms.FormStartPosition.CenterScreen;
            this.Text = "Synapse X - Options";
            this.Load += new System.EventHandler(this.Form4_Load);
            this.TopBar.ResumeLayout(false);
            ((System.ComponentModel.ISupportInitialize)(this.Logo)).EndInit();
            this.mainPanel.ResumeLayout(false);
            this.mainPanel.PerformLayout();
            this.ResumeLayout(false);

        }

        #endregion

        private System.Windows.Forms.Panel TopBar;
        private System.Windows.Forms.Button Minimize;
        private System.Windows.Forms.Button Close;
        private System.Windows.Forms.Label synlabel;
        private System.Windows.Forms.PictureBox Logo;
        private System.Windows.Forms.CheckBox TabClosingPrompt;
        private System.Windows.Forms.CheckBox ClearEditorPrompt;
        private System.Windows.Forms.CheckBox McpEnabled;
        private System.Windows.Forms.CheckBox TopMostCheck;
        private System.Windows.Forms.CheckBox UnlockFPS;
        private System.Windows.Forms.CheckBox AutoInject;
        private System.Windows.Forms.CheckBox ConsoleEnabled;
        private System.Windows.Forms.ComboBox comboBox1;
        private System.Windows.Forms.Label label1;
        private System.Windows.Forms.Button ClientManager;
        private System.Windows.Forms.Button AutoExecFolder;
        private System.Windows.Forms.Button WorkspaceFolder;
        private System.Windows.Forms.Button Reset;
        private System.Windows.Forms.Panel mainPanel;
    }
}
