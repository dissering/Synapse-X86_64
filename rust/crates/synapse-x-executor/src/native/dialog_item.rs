//! Pure pieces of the file-dialog item family, moved out of the
//! extensions wrapper. The VM-facing callbacks (metatable construction and
//! per-method C closures) land on top of these next; the public names stay in
//! `init.lua` until the whole family is native.

#![allow(dead_code)]

use std::path::Path;

/// NUL-separated filter text for the Windows dialog: `label\0patterns\0...`.
/// Mirrors the Lua `build_extension_filter`: entries without `*` get a `*.`
/// prefix, the label is "All Files" for `*.*` and "Custom Files" otherwise,
/// and the stock all-files pair is always appended.
pub(crate) fn build_extension_filter(entries: &[String]) -> String {
    let mut patterns = Vec::with_capacity(entries.len());
    for entry in entries {
        if entry.contains('*') {
            patterns.push(entry.clone());
        } else {
            patterns.push(format!("*.{entry}"));
        }
    }
    let joined = patterns.join(";");
    let label = if joined == "*.*" { "All Files" } else { "Custom Files" };
    format!("{label}\0{joined}\0All Files\0*.*\0")
}

/// Splits the newline-separated selection text the dialog native returns.
/// Mirrors `string.gmatch(text .. "\n", "(.-)\n")` with empty lines skipped.
pub(crate) fn split_selected(text: &str) -> Vec<String> {
    if text.is_empty() { return Vec::new(); }
    let mut result = Vec::new();
    let mut start = 0;
    for (index, byte) in text.bytes().enumerate() {
        if byte == b'\n' {
            let line = &text[start..index];
            if !line.is_empty() { result.push(line.to_string()); }
            start = index + 1;
        }
    }
    if start < text.len() {
        result.push(text[start..].to_string());
    }
    result
}

/// Item display name: the final path component, keeping the whole path when
/// there is none. Mirrors `string.match(path, "([^\\/]+)[\\/]*$")`.
pub(crate) fn item_name(path: &str) -> String {
    let trimmed = path.trim_end_matches(['\\', '/']);
    match trimmed.rsplit(['\\', '/']).next() {
        Some(name) if !name.is_empty() => name.to_string(),
        _ => path.to_string(),
    }
}

/// Extension for a file path, lowercased, or an empty string.
pub(crate) fn extension(path: &str) -> String {
    Path::new(path).extension().and_then(|value| value.to_str())
        .map(|value| value.to_ascii_lowercase()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entries(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    #[test]
    fn extension_filters_match_the_lua_builder() {
        assert_eq!(build_extension_filter(&entries(&["lua"])),
            "Custom Files\0*.lua\0All Files\0*.*\0");
        assert_eq!(build_extension_filter(&entries(&["lua", "txt"])),
            "Custom Files\0*.lua;*.txt\0All Files\0*.*\0");
        assert_eq!(build_extension_filter(&entries(&["*.json"])),
            "Custom Files\0*.json\0All Files\0*.*\0");
        assert_eq!(build_extension_filter(&entries(&["*.*"])),
            "All Files\0*.*\0All Files\0*.*\0");
        assert_eq!(build_extension_filter(&[]), "Custom Files\0\0All Files\0*.*\0");
    }

    #[test]
    fn selections_split_on_newlines_and_skip_empty_lines() {
        assert_eq!(split_selected("a\\b.lua\nc.lua\n"), vec!["a\\b.lua", "c.lua"]);
        assert_eq!(split_selected("only.lua"), vec!["only.lua"]);
        assert_eq!(split_selected(""), Vec::<String>::new());
        assert_eq!(split_selected("\n\n"), Vec::<String>::new());
        assert_eq!(split_selected("a\n\nb"), vec!["a", "b"]);
    }

    #[test]
    fn item_names_use_the_last_path_component() {
        assert_eq!(item_name("C:\\work\\file.lua"), "file.lua");
        assert_eq!(item_name("C:\\work\\folder\\"), "folder");
        assert_eq!(item_name("/home/user/file.txt"), "file.txt");
        assert_eq!(item_name("plain.lua"), "plain.lua");
        assert_eq!(item_name(""), "");
    }

    #[test]
    fn extensions_are_lowercase_or_empty() {
        assert_eq!(extension("A:\\Dir\\File.LUA"), "lua");
        assert_eq!(extension("noext"), "");
        assert_eq!(extension("archive.tar.gz"), "gz");
    }
}
