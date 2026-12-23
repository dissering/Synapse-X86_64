// Legacy identity-forwarding alias rows, moved out of the Lua wrappers.
//
// The rows are applied by one installer that runs at the end of the wrapper
// sequence, so every source is read in its final binding: names deliberately
// rebound mid-file (getgc, gethui, debug.getproto, request, setthreadidentity)
// resolve to the value a scattered `alias = target` row would have captured at
// its own position. Rows are applied in the exact order they appeared in the
// file, so a row may target an alias published by an earlier row.

use std::ffi::c_char;

use crate::native::support;

/// Where a row reads its value from.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Source {
    /// A global name.
    Global(&'static str),
    /// A field of a global table, e.g. `debug.getproto`.
    Field(&'static str, &'static str),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Row {
    alias: &'static str,
    source: Source,
}

const fn global(alias: &'static str, name: &'static str) -> Row {
    Row { alias, source: Source::Global(name) }
}

const fn field(alias: &'static str, table: &'static str, name: &'static str) -> Row {
    Row { alias, source: Source::Field(table, name) }
}

/// Rows in their original file order.
const ROWS: &[Row] = &[
    // debug.WRAPPER: getgc and gethui are rebound to their native holders here.
    global("getgc", "__synx_debug_getgc_impl_raw"),
    global("get_gc", "getgc"),
    global("gethui", "__synx_gethui_holder_raw"),
    global("get_hidden_ui", "gethui"),
    global("get_hidden_gui", "gethui"),
    global("gethiddengui", "gethui"),
    global("get_hui", "gethui"),
    // fs.LISTFILES_WRAPPER
    global("write_custom_asset", "writecustomasset"),
    global("open_file_dialog", "openfiledialog"),
    global("save_file_dialog", "savefiledialog"),
    // http.WRAPPER
    global("http_request", "request"),
    // identity.WRAPPER
    global("setidentity", "setthreadidentity"),
    global("setthreadcontext", "setthreadidentity"),
    // misc.WRAPPER: clipboard
    global("setrbxclipboard", "setclipboard"),
    global("set_clipboard", "setclipboard"),
    global("toclipboard", "setclipboard"),
    global("to_clipboard", "setclipboard"),
    global("get_clipboard", "getclipboard"),
    // misc.WRAPPER: mouse
    global("mouse_1_click", "mouse1click"),
    global("mouse_1_press", "mouse1press"),
    global("mouse_1_release", "mouse1release"),
    global("mouse_2_click", "mouse2click"),
    global("mouse_2_press", "mouse2press"),
    global("mouse_2_release", "mouse2release"),
    global("mouse_move_abs", "mousemoveabs"),
    global("mouse_move_rel", "mousemoverel"),
    global("mouse_scroll", "mousescroll"),
    // proto_hook.WRAPPER: debug.getproto was rebound just above these rows.
    field("getproto", "debug", "getproto"),
    field("getprotos", "debug", "getprotos"),
    global("hookproto", "__synx_hookproto_api_raw"),
    global("isprotohooked", "__synx_isprotohooked_api_raw"),
    global("restoreproto", "__synx_restoreproto_api_raw"),
];

fn source_value(lua_state: usize, source: Source) -> Option<support::Cell> {
    match source {
        Source::Global(name) => support::global_value(lua_state, name),
        Source::Field(table, name) => {
            let table = support::global_table(lua_state, table)?;
            support::lookup_string_field(table, name)
                .map(|(value, tag)| support::cell_from(value, tag))
        },
    }
}

/// Applies rows through caller-supplied read/write operations. Split from the
/// guest bindings so the ordering rules can be exercised without a Lua state.
fn apply_rows<T>(rows: &[Row], mut read: impl FnMut(Source) -> Option<T>,
    mut write: impl FnMut(&str, T) -> bool) -> bool {
    for row in rows {
        let Some(value) = read(row.source) else { return false; };
        if !write(row.alias, value) { return false; }
    }
    true
}

fn install_rows(lua_state: usize) -> bool {
    apply_rows(ROWS,
        |source| source_value(lua_state, source),
        |alias, value| support::publish_value(lua_state, alias, &value))
}

unsafe extern "sysv64" fn install_alias_rows_native(lua_state: usize) -> i32 {
    let _ = install_rows(lua_state);
    0
}

pub fn register() -> Result<(), String> {
    let snapshot = guest::exec::ready_snapshot()?;
    support::install(snapshot.image_base, snapshot.lua_state)?;
    let lua_state = snapshot.lua_state;
    guest::exec::with_guest_fs(|| unsafe {
        let push: unsafe extern "sysv64" fn(usize, unsafe extern "sysv64" fn(usize) -> i32,
            *const c_char, i32, usize) =
            std::mem::transmute(snapshot.image_base + support::PUSH_CCLOSURE_RVA);
        let set: unsafe extern "sysv64" fn(usize, i32, *const c_char) =
            std::mem::transmute(snapshot.image_base + support::SET_FIELD_RVA);
        push(lua_state, install_alias_rows_native, c"__synx_install_alias_rows_raw".as_ptr(), 0, 0);
        set(lua_state, support::LUA_GLOBALSINDEX, c"__synx_install_alias_rows_raw".as_ptr());
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{HashMap, HashSet};

    #[test]
    fn rows_are_unique_and_named() {
        let mut aliases = HashSet::new();
        for row in ROWS {
            assert!(!row.alias.is_empty());
            assert!(aliases.insert(row.alias), "duplicate alias {}", row.alias);
            match row.source {
                Source::Global(name) => assert!(!name.is_empty()),
                Source::Field(table, name) => {
                    assert!(!table.is_empty() && !name.is_empty());
                },
            }
        }
    }

    #[test]
    fn row_order_matches_the_original_lua_order() {
        let expected = [
            "getgc", "get_gc", "gethui", "get_hidden_ui", "get_hidden_gui",
            "gethiddengui", "get_hui",
            "write_custom_asset", "open_file_dialog", "save_file_dialog",
            "http_request",
            "setidentity", "setthreadcontext",
            "setrbxclipboard", "set_clipboard", "toclipboard", "to_clipboard",
            "get_clipboard",
            "mouse_1_click", "mouse_1_press", "mouse_1_release",
            "mouse_2_click", "mouse_2_press", "mouse_2_release",
            "mouse_move_abs", "mouse_move_rel", "mouse_scroll",
            "getproto", "getprotos", "hookproto", "isprotohooked", "restoreproto",
        ];
        assert_eq!(ROWS.iter().map(|row| row.alias).collect::<Vec<_>>(), expected);
    }

    #[test]
    fn a_row_that_targets_an_alias_reads_it_after_publication() {
        let mut published: HashSet<&str> = HashSet::new();
        for row in ROWS {
            if let Source::Global(name) = row.source {
                if ROWS.iter().any(|other| other.alias == name) {
                    assert!(published.contains(name),
                        "{} reads {name} before it is published", row.alias);
                }
            }
            published.insert(row.alias);
        }
    }

    #[test]
    fn apply_rows_captures_rebound_names_and_chained_aliases() {
        // The environment as the installer sees it: names deliberately
        // rebound mid-file already hold their final values.
        let mut initial: HashMap<String, u32> = HashMap::new();
        for row in ROWS {
            if let Source::Global(name) = row.source {
                initial.entry(name.to_string()).or_insert(1);
            }
        }
        for name in ["getgc", "gethui", "request", "setthreadidentity",
            "setclipboard", "getclipboard"] {
            initial.insert(name.to_string(), 2);
        }
        initial.insert("__synx_debug_getgc_impl_raw".into(), 9);
        initial.insert("__synx_gethui_holder_raw".into(), 9);
        let env = std::cell::RefCell::new(initial);
        let mut fields: HashMap<(&str, &str), u32> = HashMap::new();
        fields.insert(("debug", "getproto"), 3);
        fields.insert(("debug", "getprotos"), 3);

        let mut order: Vec<String> = Vec::new();
        let applied = apply_rows(ROWS,
            |source| match source {
                Source::Global(name) => env.borrow().get(name).copied(),
                Source::Field(table, name) => fields.get(&(table, name)).copied(),
            },
            |alias, value| {
                order.push(alias.to_string());
                env.borrow_mut().insert(alias.to_string(), value);
                true
            });
        assert!(applied);
        assert_eq!(order, ROWS.iter().map(|row| row.alias.to_string()).collect::<Vec<_>>());
        let env = env.into_inner();
        // The alias sees the rebinding, not the stale pre-wrapper value.
        assert_eq!(env["get_gc"], 9);
        assert_eq!(env["get_hidden_ui"], 9);
        assert_eq!(env["get_hui"], 9);
        assert_eq!(env["http_request"], 2);
        assert_eq!(env["setidentity"], 2);
        assert_eq!(env["setthreadcontext"], 2);
        assert_eq!(env["getproto"], 3);
        assert_eq!(env["getprotos"], 3);
        assert_eq!(env["toclipboard"], 2);
        assert_eq!(env["get_clipboard"], 2);
    }

    #[test]
    fn apply_rows_stops_when_a_source_is_missing() {
        let mut published: Vec<(String, u32)> = Vec::new();
        let applied = apply_rows(&ROWS[..3],
            |source| match source {
                Source::Global("__synx_debug_getgc_impl_raw") => Some(1u32),
                Source::Global("getgc") => Some(1u32),
                Source::Global(_) => None,
                Source::Field(..) => None,
            },
            |alias, value| {
                published.push((alias.to_string(), value));
                true
            });
        assert!(!applied);
        // getgc publishes, get_gc chains off it, gethui is missing and stops.
        assert_eq!(published, vec![("getgc".to_string(), 1), ("get_gc".to_string(), 1)]);
    }
}
