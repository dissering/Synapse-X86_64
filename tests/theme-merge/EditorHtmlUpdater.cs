// Kept from the retired WinForms UI so the theme merge regression test still
// exercises the shipped ui-tauri/public/editor/editor.html template.
using System;
using System.IO;
using System.Reflection;
using System.Text;
using System.Text.RegularExpressions;

namespace Synapse_X
{
    internal static class EditorHtmlUpdater
    {
        internal const string EmbeddedResourceName = "Synapse_X.Resources.editor.html";

        private const string ApiBlockPattern =
            @"// BEGIN SYNAPSE API COMPLETIONS\r?\n.*?// END SYNAPSE API COMPLETIONS";
        private const string EngineBlockPattern =
            @"// BEGIN SYNAPSE COMPLETION ENGINE\r?\n.*?// END SYNAPSE COMPLETION ENGINE";
        private const string LegacyApiPattern =
            @"(?ms)^[ \t]*var luaUFunctions = \[.*?^[ \t]*\];";
        private const string LegacyCompleterPattern =
            @"(?ms)^[ \t]*// Custom completer.*?^[ \t]*editor\.completers = \[customCompleter\];";

        internal static string LoadEmbeddedTemplate()
        {
            using Stream stream = Assembly.GetExecutingAssembly().GetManifestResourceStream(EmbeddedResourceName);
            if (stream == null)
            {
                throw new InvalidOperationException("Embedded editor template is missing: " + EmbeddedResourceName);
            }
            using StreamReader reader = new StreamReader(stream, Encoding.UTF8, true);
            return reader.ReadToEnd();
        }

        internal static string Merge(string customHtml, string templateHtml)
        {
            if (string.IsNullOrEmpty(customHtml) || string.IsNullOrEmpty(templateHtml))
            {
                throw new ArgumentException("Custom and template editor HTML are required.");
            }

            string apiBlock = ExtractBlock(templateHtml, ApiBlockPattern);
            string engineBlock = ExtractBlock(templateHtml, EngineBlockPattern);
            string merged;

            if (Regex.IsMatch(customHtml, ApiBlockPattern, RegexOptions.Singleline) &&
                Regex.IsMatch(customHtml, EngineBlockPattern, RegexOptions.Singleline))
            {
                merged = Regex.Replace(customHtml, ApiBlockPattern, _ => apiBlock, RegexOptions.Singleline);
                merged = Regex.Replace(merged, EngineBlockPattern, _ => engineBlock, RegexOptions.Singleline);
            }
            else if (Regex.IsMatch(customHtml, LegacyApiPattern, RegexOptions.Multiline) &&
                     Regex.IsMatch(customHtml, LegacyCompleterPattern, RegexOptions.Multiline))
            {
                merged = Regex.Replace(customHtml, LegacyApiPattern, _ => apiBlock, RegexOptions.Multiline);
                merged = Regex.Replace(merged, LegacyCompleterPattern, _ => engineBlock, RegexOptions.Multiline);
            }
            else
            {
                return null;
            }

            return ApplyVersionMarker(merged, templateHtml);
        }

        private static string ExtractBlock(string html, string pattern)
        {
            Match match = Regex.Match(html, pattern, RegexOptions.Singleline);
            if (!match.Success)
            {
                throw new InvalidOperationException("Embedded editor template is missing a required block.");
            }
            return match.Value;
        }

        private static string ApplyVersionMarker(string html, string templateHtml)
        {
            Match templateMarker = Regex.Match(templateHtml, "<meta name=\"synapse-editor-api\" content=\"[^\"]*\">");
            if (!templateMarker.Success)
            {
                return html;
            }
            if (Regex.IsMatch(html, "<meta name=\"synapse-editor-api\" content=\"[^\"]*\">"))
            {
                return Regex.Replace(html, "<meta name=\"synapse-editor-api\" content=\"[^\"]*\">", templateMarker.Value, RegexOptions.None);
            }
            int headEnd = html.IndexOf("</head>", StringComparison.OrdinalIgnoreCase);
            if (headEnd >= 0)
            {
                return html.Insert(headEnd, templateMarker.Value + Environment.NewLine);
            }
            return html;
        }
    }
}
