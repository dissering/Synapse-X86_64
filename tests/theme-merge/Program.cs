using System.Text.RegularExpressions;
using Synapse_X;

string templatePath = args.Length > 0
    ? args[0]
    : Path.Combine(AppContext.BaseDirectory, "editor.html");
string template = File.ReadAllText(templatePath);

string custom = template
    .Replace("#2d2d2d", "#101010")
    .Replace("content=\"4\"", "content=\"1\"");
string merged = EditorHtmlUpdater.Merge(custom, template);
if (merged == null ||
    !merged.Contains("#101010") ||
    !merged.Contains("content=\"4\"") ||
    !merged.Contains("// BEGIN SYNAPSE COMPLETION ENGINE"))
{
    throw new InvalidOperationException("Marker-based theme merge failed.");
}

string apiBlock = Regex.Match(
    template,
    @"// BEGIN SYNAPSE API COMPLETIONS\r?\n.*?\r?\n\s*// END SYNAPSE API COMPLETIONS",
    RegexOptions.Singleline).Value;
string engineBlock = Regex.Match(
    template,
    @"// BEGIN SYNAPSE COMPLETION ENGINE\r?\n.*?\r?\n\s*// END SYNAPSE COMPLETION ENGINE",
    RegexOptions.Singleline).Value;
if (string.IsNullOrEmpty(apiBlock) || string.IsNullOrEmpty(engineBlock))
{
    throw new InvalidOperationException("Template completion blocks were not found.");
}

string legacy = template;
legacy = Regex.Replace(
    legacy,
    @"// BEGIN SYNAPSE API COMPLETIONS\r?\n.*?\r?\n\s*// END SYNAPSE API COMPLETIONS",
    "var luaUFunctions = [\n      { label: \"getgenv\", kind: \"function\", detail: \"Function\", documentation: \"old\", insertText: \"getgenv\" }\n    ];",
    RegexOptions.Singleline);
legacy = Regex.Replace(
    legacy,
    @"// BEGIN SYNAPSE COMPLETION ENGINE\r?\n.*?\r?\n\s*// END SYNAPSE COMPLETION ENGINE",
    "// Custom completer\n    var customCompleter = {\n      getCompletions: function (e, s, p, pre, cb) { cb(null, []); }\n    };\n\n    // Add the custom completer to the editor\n    editor.completers = [customCompleter];",
    RegexOptions.Singleline);
legacy = legacy.Replace("#2d2d2d", "#202020");
string legacyMerged = EditorHtmlUpdater.Merge(legacy, template);
if (legacyMerged == null ||
    !legacyMerged.Contains("#202020") ||
    legacyMerged.Contains("documentation: \"old\"") ||
    !legacyMerged.Contains("function synapseCompletionsFor") ||
    legacyMerged.Contains("content=\"1\"") ||
    !legacyMerged.Contains("content=\"4\""))
{
    throw new InvalidOperationException("Legacy theme merge failed.");
}

if (EditorHtmlUpdater.Merge("<html><head></head><body>custom</body></html>", template) != null)
{
    throw new InvalidOperationException("Unknown custom HTML should fall back to the template.");
}

Console.WriteLine("ok   theme_merge (marker and legacy custom editor.html migration)");
