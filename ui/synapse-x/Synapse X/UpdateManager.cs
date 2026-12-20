using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Net.Http;
using System.Text;
using System.Threading;
using System.Threading.Tasks;
using System.Windows.Forms;
using Newtonsoft.Json.Linq;

namespace Synapse_X
{
    internal static class UpdateManager
    {
        internal const string CurrentVersion = "v0.1.0";
        private const string ReleasesApiUrl = "https://api.github.com/repos/dissering/Synapse-X86_64/releases/latest";
        private static readonly string[] TovekAssetNames = { "web-server.exe", "luau-lifter.exe", "LICENSE.txt" };
        private static int checking;

        internal static async Task CheckForUpdatesAsync(IWin32Window owner)
        {
            if (Interlocked.Exchange(ref checking, 1) != 0) return;
            try
            {
                using (var client = new HttpClient { Timeout = TimeSpan.FromMinutes(10) })
                {
                    client.DefaultRequestHeaders.UserAgent.ParseAdd("SynapseX-Updater/1.0");
                    JObject release;
                    using (var apiTimeout = new CancellationTokenSource(TimeSpan.FromSeconds(15)))
                    using (var response = await client.GetAsync(ReleasesApiUrl, HttpCompletionOption.ResponseHeadersRead, apiTimeout.Token).ConfigureAwait(true))
                    {
                        if (!response.IsSuccessStatusCode) return;
                        string body = await response.Content.ReadAsStringAsync().ConfigureAwait(true);
                        release = JObject.Parse(body);
                    }

                    string latestTag = (string)release["tag_name"];
                    if (string.IsNullOrWhiteSpace(latestTag) || !IsNewerVersion(CurrentVersion, latestTag)) return;

                    string releaseUrl = (string)release["html_url"];
                    DialogResult answer = MessageBox.Show(owner,
                        "A new version of Synapse X is available.\n\n" +
                        "Installed: " + CurrentVersion + "\n" +
                        "Latest: " + latestTag + "\n\n" +
                        "Download and install the update now?",
                        "Synapse X Update", MessageBoxButtons.YesNo, MessageBoxIcon.Information);
                    if (answer != DialogResult.Yes) return;

                    JArray assets = release["assets"] as JArray;
                    JObject exeAsset = FindAsset(assets, "Synapse X.exe");
                    if (exeAsset == null)
                    {
                        exeAsset = assets?.FirstOrDefault(asset =>
                        {
                            string name = (string)asset["name"];
                            return !string.IsNullOrWhiteSpace(name)
                                && name.EndsWith(".exe", StringComparison.OrdinalIgnoreCase)
                                && name.IndexOf("Synapse", StringComparison.OrdinalIgnoreCase) >= 0;
                        }) as JObject;
                    }
                    if (exeAsset == null)
                    {
                        MessageBox.Show(owner,
                            "The latest release does not include the Synapse X executable." +
                            (string.IsNullOrWhiteSpace(releaseUrl) ? "" : "\n\n" + releaseUrl),
                            "Synapse X Update", MessageBoxButtons.OK, MessageBoxIcon.Warning);
                        return;
                    }

                    string workingDirectory = Path.Combine(Path.GetTempPath(), "SynapseXUpdate-" + Guid.NewGuid().ToString("N"));
                    string payloadDirectory = Path.Combine(workingDirectory, "payload");
                    string tovekDirectory = Path.Combine(payloadDirectory, "tovek");
                    Directory.CreateDirectory(tovekDirectory);
                    try
                    {
                        await DownloadAssetAsync(client, exeAsset, Path.Combine(payloadDirectory, "Synapse X.exe")).ConfigureAwait(true);
                        foreach (string tovekName in TovekAssetNames)
                        {
                            JObject tovekAsset = FindAsset(assets, tovekName);
                            if (tovekAsset != null)
                            {
                                await DownloadAssetAsync(client, tovekAsset, Path.Combine(tovekDirectory, tovekName)).ConfigureAwait(true);
                            }
                        }
                    }
                    catch (Exception error)
                    {
                        try { Directory.Delete(workingDirectory, true); } catch { }
                        MessageBox.Show(owner, "Could not download the update: " + error.Message,
                            "Synapse X Update", MessageBoxButtons.OK, MessageBoxIcon.Error);
                        return;
                    }

                    string targetPath = Environment.ProcessPath;
                    if (string.IsNullOrWhiteSpace(targetPath) || !File.Exists(targetPath))
                    {
                        targetPath = Application.ExecutablePath;
                    }
                    if (string.IsNullOrWhiteSpace(targetPath) || !File.Exists(targetPath))
                    {
                        try { Directory.Delete(workingDirectory, true); } catch { }
                        MessageBox.Show(owner, "Could not locate the running Synapse X executable.",
                            "Synapse X Update", MessageBoxButtons.OK, MessageBoxIcon.Error);
                        return;
                    }

                    string scriptPath = Path.Combine(workingDirectory, "apply-update.ps1");
                    File.WriteAllText(scriptPath, UpdateScript, new UTF8Encoding(false));
                    var startInfo = new ProcessStartInfo
                    {
                        FileName = "powershell.exe",
                        UseShellExecute = false,
                        CreateNoWindow = true,
                        WindowStyle = ProcessWindowStyle.Hidden,
                    };
                    startInfo.ArgumentList.Add("-NoProfile");
                    startInfo.ArgumentList.Add("-ExecutionPolicy");
                    startInfo.ArgumentList.Add("Bypass");
                    startInfo.ArgumentList.Add("-WindowStyle");
                    startInfo.ArgumentList.Add("Hidden");
                    startInfo.ArgumentList.Add("-File");
                    startInfo.ArgumentList.Add(scriptPath);
                    startInfo.ArgumentList.Add(Process.GetCurrentProcess().Id.ToString());
                    startInfo.ArgumentList.Add(targetPath);
                    startInfo.ArgumentList.Add(payloadDirectory);
                    try
                    {
                        Process.Start(startInfo);
                    }
                    catch (Exception error)
                    {
                        try { Directory.Delete(workingDirectory, true); } catch { }
                        MessageBox.Show(owner, "Could not start the updater: " + error.Message,
                            "Synapse X Update", MessageBoxButtons.OK, MessageBoxIcon.Error);
                        return;
                    }

                    MessageBox.Show(owner,
                        "The update has been downloaded. Synapse X will restart to finish installing it.",
                        "Synapse X Update", MessageBoxButtons.OK, MessageBoxIcon.Information);
                    if (owner is Form form) form.Close();
                    else Application.Exit();
                }
            }
            catch
            {
                // Update checks are best-effort; offline or rate-limited starts continue normally.
            }
            finally
            {
                Interlocked.Exchange(ref checking, 0);
            }
        }

        private static JObject FindAsset(JArray assets, string name)
        {
            if (assets == null) return null;
            foreach (JToken token in assets)
            {
                if (token is JObject asset && string.Equals((string)asset["name"], name, StringComparison.OrdinalIgnoreCase))
                {
                    return asset;
                }
            }
            return null;
        }

        private static async Task DownloadAssetAsync(HttpClient client, JObject asset, string destination)
        {
            string url = (string)asset["browser_download_url"];
            if (string.IsNullOrWhiteSpace(url)) throw new InvalidOperationException("Release asset URL is missing.");
            using (var timeout = new CancellationTokenSource(TimeSpan.FromMinutes(10)))
            using (var response = await client.GetAsync(url, HttpCompletionOption.ResponseHeadersRead, timeout.Token).ConfigureAwait(true))
            {
                response.EnsureSuccessStatusCode();
                using (var input = await response.Content.ReadAsStreamAsync(timeout.Token).ConfigureAwait(true))
                using (var output = new FileStream(destination, FileMode.Create, FileAccess.Write, FileShare.None, 81920, useAsync: true))
                {
                    await input.CopyToAsync(output, timeout.Token).ConfigureAwait(true);
                }
            }
            if (!File.Exists(destination) || new FileInfo(destination).Length == 0)
            {
                throw new IOException("Downloaded update file is empty.");
            }
        }

        private static bool IsNewerVersion(string current, string latest)
        {
            Version currentVersion = ParseVersion(current);
            Version latestVersion = ParseVersion(latest);
            if (currentVersion != null && latestVersion != null) return latestVersion > currentVersion;
            return !string.Equals(NormalizeTag(current), NormalizeTag(latest), StringComparison.OrdinalIgnoreCase);
        }

        private static string NormalizeTag(string value)
        {
            if (string.IsNullOrWhiteSpace(value)) return "";
            string text = value.Trim();
            if (text.StartsWith("v", StringComparison.OrdinalIgnoreCase)) text = text.Substring(1);
            return text;
        }

        private static Version ParseVersion(string value)
        {
            string text = NormalizeTag(value);
            int suffix = text.IndexOfAny(new[] { '-', '+' });
            if (suffix >= 0) text = text.Substring(0, suffix);
            return Version.TryParse(text, out Version version) ? version : null;
        }

        private const string UpdateScript = @"param(
    [int]$TargetPid,
    [string]$TargetPath,
    [string]$PayloadPath
)
$ErrorActionPreference = 'SilentlyContinue'
Wait-Process -Id $TargetPid -Timeout 30 -ErrorAction SilentlyContinue
Start-Sleep -Milliseconds 500
$newExe = Join-Path $PayloadPath 'Synapse X.exe'
if (Test-Path -LiteralPath $newExe) {
    Copy-Item -LiteralPath $newExe -Destination $TargetPath -Force
}
$newTovek = Join-Path $PayloadPath 'tovek'
if (Test-Path -LiteralPath $newTovek) {
    $targetDirectory = Split-Path -Parent $TargetPath
    $tovekDirectory = Join-Path $targetDirectory 'tovek'
    New-Item -ItemType Directory -Path $tovekDirectory -Force | Out-Null
    Copy-Item -Path (Join-Path $newTovek '*') -Destination $tovekDirectory -Recurse -Force
}
if (Test-Path -LiteralPath $TargetPath) {
    Start-Process -FilePath $TargetPath
}
Start-Sleep -Seconds 2
Remove-Item -LiteralPath $PayloadPath -Recurse -Force -ErrorAction SilentlyContinue
Remove-Item -LiteralPath $PSCommandPath -Force -ErrorAction SilentlyContinue
";
    }
}
