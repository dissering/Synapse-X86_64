using System;
using System.IO;

namespace Synapse_X
{
    internal static class UserDataPaths
    {
        private static readonly object InitializationLock = new object();
        private static bool initialized;
        private static readonly string RootPath = Path.Combine(
            Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "Synapse X");

        internal static string Root => RootPath;
        internal static string AutoExec => Path.Combine(RootPath, "autoexec");
        internal static string Scripts => Path.Combine(RootPath, "scripts");
        internal static string Workspace => Path.Combine(RootPath, "workspace");
        internal static string Theme => Path.Combine(RootPath, "theme");
        internal static string Tabs => Path.Combine(RootPath, "lib", "tabs");
        internal static string ScriptHub => Path.Combine(RootPath, "lib", "scripthub");
        internal static string Settings => Path.Combine(RootPath, "lib", "settings.txt");
        internal static string WebView2 => Path.Combine(RootPath, "lib", "WebView2Files");

        internal static void Initialize()
        {
            lock (InitializationLock)
            {
                if (initialized) return;
                Directory.CreateDirectory(RootPath);
                var migrationMarker = Path.Combine(RootPath, ".legacy-data-migrated");
                if (!File.Exists(migrationMarker))
                {
                    var legacy = AppContext.BaseDirectory;
                                                                                     
                                                                              
                    CopyMissing(Path.Combine(legacy, "scripts"), Scripts);
                    CopyMissing(Path.Combine(legacy, "theme"), Theme);
                    CopyMissing(Path.Combine(legacy, "lib", "tabs"), Tabs);
                    CopyMissing(Path.Combine(legacy, "lib", "scripthub"), ScriptHub);
                    CopyMissingFile(Path.Combine(legacy, "lib", "settings.txt"), Settings);
                    File.WriteAllText(migrationMarker, "1");
                }

                                                                               
                                                                                
                                                                                     
                var autoExecMarker = Path.Combine(RootPath, ".legacy-autoexec-migrated");
                if (!File.Exists(autoExecMarker))
                {
                    var roaming = Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData);
                    if (!string.IsNullOrWhiteSpace(roaming))
                        CopyMissingScripts(Path.Combine(roaming, "Syn X", "autoexec"), AutoExec);
                    File.WriteAllText(autoExecMarker, "1");
                }

                Directory.CreateDirectory(AutoExec);
                Directory.CreateDirectory(Scripts);
                Directory.CreateDirectory(Theme);
                Directory.CreateDirectory(Tabs);
                Directory.CreateDirectory(ScriptHub);
                Directory.CreateDirectory(Path.GetDirectoryName(Settings));
                Directory.CreateDirectory(WebView2);
                initialized = true;
            }
        }

        private static void CopyMissing(string source, string destination)
        {
            if (!Directory.Exists(source)) return;
            if (string.Equals(Path.GetFullPath(source).TrimEnd(Path.DirectorySeparatorChar),
                Path.GetFullPath(destination).TrimEnd(Path.DirectorySeparatorChar),
                StringComparison.OrdinalIgnoreCase)) return;
            Directory.CreateDirectory(destination);
            try
            {
                foreach (var path in Directory.EnumerateFileSystemEntries(source))
                {
                    try
                    {
                        var attributes = File.GetAttributes(path);
                        if ((attributes & FileAttributes.ReparsePoint) != 0) continue;
                        var target = Path.Combine(destination, Path.GetFileName(path));
                        if ((attributes & FileAttributes.Directory) != 0)
                            CopyMissing(path, target);
                        else
                            CopyMissingFile(path, target);
                    }
                    catch (IOException) {                                            }
                    catch (UnauthorizedAccessException) {                                            }
                }
            }
            catch (IOException) {                                             }
            catch (UnauthorizedAccessException) {                                             }
        }

        private static void CopyMissingFile(string source, string destination)
        {
            if (!File.Exists(source) || File.Exists(destination)) return;
            if (string.Equals(Path.GetFullPath(source), Path.GetFullPath(destination),
                StringComparison.OrdinalIgnoreCase)) return;
            Directory.CreateDirectory(Path.GetDirectoryName(destination));
            try { File.Copy(source, destination, overwrite: false); }
            catch (IOException) when (File.Exists(destination)) {                             }
            catch (IOException) {                                            }
            catch (UnauthorizedAccessException) {                                            }
        }

        private static void CopyMissingScripts(string source, string destination)
        {
            if (!Directory.Exists(source)) return;
            Directory.CreateDirectory(destination);
            try
            {
                foreach (var path in Directory.EnumerateFiles(source, "*", SearchOption.TopDirectoryOnly))
                {
                    try
                    {
                        if ((File.GetAttributes(path) & FileAttributes.ReparsePoint) != 0) continue;
                        var extension = Path.GetExtension(path);
                        if (!string.Equals(extension, ".lua", StringComparison.OrdinalIgnoreCase) &&
                            !string.Equals(extension, ".luau", StringComparison.OrdinalIgnoreCase)) continue;
                        CopyMissingFile(path, Path.Combine(destination, Path.GetFileName(path)));
                    }
                    catch (IOException) {                                              }
                    catch (UnauthorizedAccessException) {                                               }
                }
            }
            catch (IOException) {                                  }
            catch (UnauthorizedAccessException) {                                  }
        }
    }
}
