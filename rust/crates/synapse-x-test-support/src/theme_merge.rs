//! Rust port of the retired C# `tests/theme-merge` helper.
//!
//! It proves that a user's custom `editor.html` is migrated onto the shipped
//! completion blocks, by marker for a current editor and by the legacy
//! completion shapes for an old one, and that the API version marker always
//! comes from the template.

use regex::Regex;

const API_BLOCK_PATTERN: &str =
    r"(?s)// BEGIN SYNAPSE API COMPLETIONS\r?\n.*?// END SYNAPSE API COMPLETIONS";
const ENGINE_BLOCK_PATTERN: &str =
    r"(?s)// BEGIN SYNAPSE COMPLETION ENGINE\r?\n.*?// END SYNAPSE COMPLETION ENGINE";
const LEGACY_API_PATTERN: &str = r"(?ms)^[ \t]*var luaUFunctions = \[.*?^[ \t]*\];";
const LEGACY_COMPLETER_PATTERN: &str =
    r"(?ms)^[ \t]*// Custom completer.*?^[ \t]*editor\.completers = \[customCompleter\];";
const VERSION_MARKER_PATTERN: &str = r#"<meta name="synapse-editor-api" content="[^"]*">"#;

fn regex(pattern: &str) -> Regex {
    Regex::new(pattern).expect("valid theme merge pattern")
}

fn extract_block(html: &str, pattern: &str) -> String {
    regex(pattern)
        .find(html)
        .map(|matched| matched.as_str().to_owned())
        .expect("template is missing a required completion block")
}

/// Merges a custom editor shell onto the shipped template.
///
/// Returns `None` when the custom HTML carries neither the current marker
/// blocks nor the legacy completion shapes.
pub fn merge(custom_html: &str, template_html: &str) -> Option<String> {
    assert!(
        !custom_html.is_empty() && !template_html.is_empty(),
        "custom and template editor HTML are required"
    );

    let api_block = extract_block(template_html, API_BLOCK_PATTERN);
    let engine_block = extract_block(template_html, ENGINE_BLOCK_PATTERN);

    let api = regex(API_BLOCK_PATTERN);
    let engine = regex(ENGINE_BLOCK_PATTERN);
    let legacy_api = regex(LEGACY_API_PATTERN);
    let legacy_completer = regex(LEGACY_COMPLETER_PATTERN);

    let merged = if api.is_match(custom_html) && engine.is_match(custom_html) {
        let merged = api.replace(custom_html, api_block.as_str()).into_owned();
        engine.replace(&merged, engine_block.as_str()).into_owned()
    } else if legacy_api.is_match(custom_html) && legacy_completer.is_match(custom_html) {
        let merged = legacy_api.replace(custom_html, api_block.as_str()).into_owned();
        legacy_completer.replace(&merged, engine_block.as_str()).into_owned()
    } else {
        return None;
    };

    Some(apply_version_marker(&merged, template_html))
}

fn apply_version_marker(html: &str, template_html: &str) -> String {
    let marker = regex(VERSION_MARKER_PATTERN);
    let Some(template_marker) = marker.find(template_html) else {
        return html.to_owned();
    };
    if marker.is_match(html) {
        return marker.replace(html, template_marker.as_str()).into_owned();
    }
    if let Some(head_end) = regex(r"(?i)</head>").find(html) {
        let mut updated = html.to_owned();
        updated.insert_str(head_end.start(), &format!("{}\r\n", template_marker.as_str()));
        return updated;
    }
    html.to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn template() -> String {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../ui-tauri/public/editor/editor.html");
        std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
    }

    fn block(template: &str, pattern: &str) -> String {
        regex(pattern)
            .find(template)
            .map(|matched| matched.as_str().to_owned())
            .unwrap_or_default()
    }

    #[test]
    fn marker_based_merge_keeps_custom_style_and_template_completions() {
        let template = template();
        let custom = template
            .replace("#2d2d2d", "#101010")
            .replace("content=\"4\"", "content=\"1\"");
        let merged = merge(&custom, &template).expect("marker-based merge");
        assert!(merged.contains("#101010"), "custom style was lost");
        assert!(merged.contains("content=\"4\""), "API version marker was not migrated");
        assert!(
            merged.contains("// BEGIN SYNAPSE COMPLETION ENGINE"),
            "completion engine block is missing"
        );
    }

    #[test]
    fn legacy_merge_replaces_old_completion_blocks() {
        let template = template();
        let api_pattern = r"(?s)// BEGIN SYNAPSE API COMPLETIONS\r?\n.*?\r?\n\s*// END SYNAPSE API COMPLETIONS";
        let engine_pattern = r"(?s)// BEGIN SYNAPSE COMPLETION ENGINE\r?\n.*?\r?\n\s*// END SYNAPSE COMPLETION ENGINE";
        assert!(
            !block(&template, api_pattern).is_empty(),
            "template API completion block was not found"
        );
        assert!(
            !block(&template, engine_pattern).is_empty(),
            "template completion engine block was not found"
        );

        let legacy_api = "var luaUFunctions = [\n      { label: \"getgenv\", kind: \"function\", detail: \"Function\", documentation: \"old\", insertText: \"getgenv\" }\n    ];";
        let legacy_completer = "// Custom completer\n    var customCompleter = {\n      getCompletions: function (e, s, p, pre, cb) { cb(null, []); }\n    };\n\n    // Add the custom completer to the editor\n    editor.completers = [customCompleter];";
        let legacy = regex(api_pattern)
            .replace(&template, legacy_api)
            .into_owned();
        let legacy = regex(engine_pattern)
            .replace(&legacy, legacy_completer)
            .into_owned();
        let legacy = legacy.replace("#2d2d2d", "#202020");

        let merged = merge(&legacy, &template).expect("legacy merge");
        assert!(merged.contains("#202020"), "custom style was lost");
        assert!(!merged.contains("documentation: \"old\""), "legacy API list survived");
        assert!(
            merged.contains("function synapseCompletionsFor"),
            "template completion engine was not installed"
        );
        assert!(!merged.contains("content=\"1\""), "stale API version marker survived");
        assert!(merged.contains("content=\"4\""), "API version marker was not migrated");
    }

    #[test]
    fn unknown_custom_html_has_no_merge() {
        assert_eq!(
            merge("<html><head></head><body>custom</body></html>", &template()),
            None
        );
    }
}
