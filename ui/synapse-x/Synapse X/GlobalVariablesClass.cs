using System;
using System.IO;
using System.Threading.Tasks;

namespace Synapse_X
{
    public static class GlobalVariables
    {
        private static bool topMostGlobal = true;
        private static Action<bool> onTopMostGlobalChanged;
        private static bool consoleEnabled = true;
        private static bool mcpEnabled = true;
        private static Action<bool> onConsoleEnabledChanged;

        public static string CurrentEditorHTML { get; set; } = "";
        public static bool noSave { get; set; } = false;
        public static bool injecting { get; set; } = false;
        public static bool isDone { get; set; } = false;
        private static bool autoInject;
        public static bool TabClosingPrompt { get; set; } = true;
        public static bool ClearEditorPrompt { get; set; } = true;
        public static bool UnlockFPS { get; set; } = false;
        public static string CurrentEditorTheme { get; set; } = "tomorrow_night_eighties";
        public static string CurrentKey { get; set; } = "";
        public static string ExploitName { get; set; } = "Synapse X";
        public static bool ShowVersion { get; set; } = false;

        private static ObservableDictionary<string, bool> executionPIDS = new ObservableDictionary<string, bool>();
        public static event EventHandler ExecutionPIDSChanged
        {
            add => executionPIDS.DictionaryChanged += value;
            remove => executionPIDS.DictionaryChanged -= value;
        }

        public static ObservableDictionary<string, bool> ExecutionPIDS
        {
            get => executionPIDS;
        }

        public static void UpdateExecutionPIDS(string key, bool value)
        {
            executionPIDS[key] = value;
        }

        public static void RemoveExecutionPID(string key)
        {
            executionPIDS.Remove(key);
        }

        public static bool AutoInject
        {
            get => autoInject;
            set
            {
                if (autoInject != value)
                {
                    autoInject = value;
                    if (autoInject)
                    {
                        AutoInjectManager.StartAutoInjectTask();
                    }
                    else
                    {
                        AutoInjectManager.StopAutoInjectTask();
                    }
                }
            }
        }

        public static bool TopMostGlobal
        {
            get => topMostGlobal;
            set
            {
                if (topMostGlobal != value)
                {
                    topMostGlobal = value;
                    onTopMostGlobalChanged?.Invoke(value);
                }
            }
        }

        public static void RegisterOnTopMostGlobalChanged(Action<bool> callback)
        {
            onTopMostGlobalChanged += callback;
        }

        public static bool ConsoleEnabled
        {
            get => consoleEnabled;
            set
            {
                if (consoleEnabled != value)
                {
                    consoleEnabled = value;
                    onConsoleEnabledChanged?.Invoke(value);
                }
            }
        }

        public static void RegisterOnConsoleEnabledChanged(Action<bool> callback)
        {
            onConsoleEnabledChanged += callback;
        }

        public static bool McpEnabled
        {
            get => mcpEnabled;
            set => mcpEnabled = value;
        }

        private static readonly string SettingsFilePath = UserDataPaths.Settings;

        static GlobalVariables()
        {
            UserDataPaths.Initialize();
            var libDirectory = Path.GetDirectoryName(SettingsFilePath);
            if (!Directory.Exists(libDirectory))
            {
                Directory.CreateDirectory(libDirectory);
            }
        }

        public static async Task SaveSettingsAsync()
        {
            var settings = new Settings
            {
                injecting = injecting,
                isDone = isDone,
                AutoInject = AutoInject,
                TabClosingPrompt = TabClosingPrompt,
                ClearEditorPrompt = ClearEditorPrompt,
                TopMostGlobal = TopMostGlobal,
                UnlockFPS = UnlockFPS,
                CurrentEditorTheme = CurrentEditorTheme,
                CurrentKey = CurrentKey,
                ConsoleEnabled = ConsoleEnabled,
                McpEnabled = McpEnabled
            };

            using (var stream = new FileStream(SettingsFilePath, FileMode.Create, FileAccess.Write, FileShare.None, 4096, useAsync: true))
            using (var writer = new StreamWriter(stream))
            {
                await writer.WriteLineAsync(settings.AutoInject.ToString());
                await writer.WriteLineAsync(settings.TabClosingPrompt.ToString());
                await writer.WriteLineAsync(settings.ClearEditorPrompt.ToString());
                await writer.WriteLineAsync(settings.TopMostGlobal.ToString());
                await writer.WriteLineAsync(settings.UnlockFPS.ToString());
                await writer.WriteLineAsync(settings.CurrentEditorTheme);
                await writer.WriteLineAsync(settings.CurrentKey);
                await writer.WriteLineAsync(settings.ConsoleEnabled.ToString());
                await writer.WriteLineAsync(settings.McpEnabled.ToString());
            }
        }

        public static async Task LoadSettingsAsync()
        {
            if (File.Exists(SettingsFilePath))
            {
                using (var stream = new FileStream(SettingsFilePath, FileMode.Open, FileAccess.Read, FileShare.Read, 4096, useAsync: true))
                using (var reader = new StreamReader(stream))
                {
                    bool.TryParse(await reader.ReadLineAsync(), out bool autoInjectValue);
                    bool.TryParse(await reader.ReadLineAsync(), out bool tabClosingPromptValue);
                    bool.TryParse(await reader.ReadLineAsync(), out bool clearEditorPromptValue);
                    bool.TryParse(await reader.ReadLineAsync(), out bool topMostGlobalValue);
                    bool.TryParse(await reader.ReadLineAsync(), out bool unlockFPSValue);
                    string currentEditorThemeValue = await reader.ReadLineAsync();
                    string CurrentKeyValue = await reader.ReadLineAsync();
                    string consoleEnabledLine = await reader.ReadLineAsync();
                    bool consoleEnabledValue = true;
                    if (!string.IsNullOrWhiteSpace(consoleEnabledLine))
                        bool.TryParse(consoleEnabledLine, out consoleEnabledValue);
                    string mcpEnabledLine = await reader.ReadLineAsync();
                    bool mcpEnabledValue = true;
                    if (!string.IsNullOrWhiteSpace(mcpEnabledLine))
                        bool.TryParse(mcpEnabledLine, out mcpEnabledValue);

                    AutoInject = autoInjectValue;
                    TabClosingPrompt = tabClosingPromptValue;
                    ClearEditorPrompt = clearEditorPromptValue;
                    TopMostGlobal = topMostGlobalValue;
                    UnlockFPS = unlockFPSValue;
                    CurrentEditorTheme = currentEditorThemeValue;
                    CurrentKey = CurrentKeyValue;
                    ConsoleEnabled = consoleEnabledValue;
                    McpEnabled = mcpEnabledValue;
                }
            }
        }

        private class Settings
        {
            public bool injecting { get; set; }
            public bool isDone { get; set; }
            public bool AutoInject { get; set; }
            public bool TabClosingPrompt { get; set; }
            public bool ClearEditorPrompt { get; set; }
            public bool TopMostGlobal { get; set; }
            public bool UnlockFPS { get; set; }
            public string CurrentEditorTheme { get; set; }
            public string CurrentKey { get; set; }
            public bool ConsoleEnabled { get; set; }
            public bool McpEnabled { get; set; }
        }
    }
}
