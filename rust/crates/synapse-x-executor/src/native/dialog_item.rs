//! File-dialog item family: the shared item metatable, the nine item
//! methods and the four dialog runners. Items stay ordinary guest tables and
//! their paths live in one weak-keyed guest table rooted for the session.

use std::sync::atomic::{AtomicUsize, Ordering};

use guest::layout::{TAG_NIL, TAG_NUMBER, TAG_STRING, TAG_TABLE};

use crate::native::support::{self, Cell};

const MAX_ITEMS: usize = 100_000;

const METHOD_READ: f64 = 1.0;
const METHOD_WRITE: f64 = 2.0;
const METHOD_APPEND: f64 = 3.0;
const METHOD_DELETE: f64 = 4.0;
const METHOD_GET_NAME: f64 = 5.0;
const METHOD_IS_FILE: f64 = 6.0;
const METHOD_IS_FOLDER: f64 = 7.0;
const METHOD_LIST: f64 = 8.0;
const METHOD_MAKE_FOLDER: f64 = 9.0;

const DIALOG_OPEN: f64 = 0.0;
const DIALOG_OPEN_MULTI: f64 = 1.0;
const DIALOG_SAVE: f64 = 2.0;
const DIALOG_FOLDER: f64 = 3.0;

static ITEM_PATHS: AtomicUsize = AtomicUsize::new(0);
static ITEM_METHODS: AtomicUsize = AtomicUsize::new(0);
static ITEM_METATABLE: AtomicUsize = AtomicUsize::new(0);
static ITEM_METHOD_THUNK: AtomicUsize = AtomicUsize::new(0);
static DIALOG_RUN_THUNK: AtomicUsize = AtomicUsize::new(0);

fn stored(slot: &AtomicUsize) -> Option<usize> {
    Some(slot.load(Ordering::Acquire)).filter(|&value| value != 0)
}

fn table_cell(value: usize) -> Cell { support::table_cell(value) }

fn text_cell(lua_state: usize, text: &str) -> Option<Cell> {
    support::push_text(lua_state, text)
}

fn pop_cells(lua_state: usize, count: usize) {
    if let Some(top) = guest::memory::read_ptr(lua_state + guest::layout::LS_TOP) {
        let _ = guest::memory::write_ptr(lua_state + guest::layout::LS_TOP,
            top.saturating_sub(count * guest::layout::TVALUE_STRIDE));
    }
}

fn raise(lua_state: usize, message: &str) -> usize {
    let _ = support::push_text(lua_state, message);
    0
}

fn path_of(item: &Cell) -> Option<String> {
    let paths = stored(&ITEM_PATHS)?;
    support::lookup_object_field(paths, support::cell_address(item),
        support::cell_tag(item) & support::TAG_MASK)
        .map(|(value, tag)| support::cell_from(value, tag))
        .and_then(|cell| support::string_value(&cell))
}

fn wrap_item(lua_state: usize, path: &Cell) -> Option<Cell> {
    let paths = stored(&ITEM_PATHS)?;
    let metatable = stored(&ITEM_METATABLE)?;
    let _path_keep = support::Keep::store(lua_state, path)?;
    let path = _path_keep.get().unwrap_or(*path);
    let item = support::create_table(lua_state, 0, 0)?;
    if !support::set_metatable(lua_state, &table_cell(item), &table_cell(metatable)) {
        return None;
    }
    support::set_table_value(lua_state, &table_cell(paths), &table_cell(item), &path);
    Some(table_cell(item))
}

#[derive(Clone, Default)]
struct DialogOptions {
    title: String,
    initial_dir: String,
    suggested_name: String,
    default_extension: String,
    filter: String,
}

fn option_string(lua_state: usize, options: &Cell, name: &str) -> Result<String, String> {
    let value = support::index_object(lua_state, options, name)
        .map_err(|_| format!("{name} must be a string"))?;
    match value {
        None => Ok(String::new()),
        Some(cell) if support::cell_tag(&cell) == TAG_STRING =>
            support::string_value(&cell).ok_or_else(|| format!("{name} must be a string")),
        Some(_) => Err(format!("{name} must be a string")),
    }
}

fn parse_dialog_options(lua_state: usize, index: usize) -> Result<DialogOptions, String> {
    let options = support::argument_cell(lua_state, index)
        .filter(|cell| support::cell_tag(cell) == TAG_TABLE)
        .ok_or_else(|| "dialog options must be a table".to_string())?;
    let Some(_options_keep) = support::Keep::store(lua_state, &options) else {
        return Err("dialog options must be a table".into());
    };
    let options = _options_keep.get().unwrap_or(options);
    let mut parsed = DialogOptions {
        title: option_string(lua_state, &options, "title")?,
        initial_dir: option_string(lua_state, &options, "defaultPath")?,
        suggested_name: option_string(lua_state, &options, "suggestedName")?,
        default_extension: option_string(lua_state, &options, "defaultExtension")?,
        filter: String::new(),
    };
    let entries = support::index_object(lua_state, &options, "extensionFilter")
        .map_err(|_| "extensionFilter must be a table".to_string())?;
    if let Some(entries) = entries.filter(|cell| support::cell_tag(cell) != TAG_NIL) {
        if support::cell_tag(&entries) != TAG_TABLE {
            return Err("extensionFilter must be a table".into());
        }
        let entries = support::cell_address(&entries);
        let mut values = Vec::new();
        for position in 1..=MAX_ITEMS {
            let Some((value, tag)) = support::lookup_number_field(entries, position) else { break; };
            let cell = support::cell_from(value, tag);
            match support::string_value(&cell) {
                Some(text) => values.push(text),
                None => return Err("extensionFilter entries must be strings".into()),
            }
        }
        parsed.filter = build_extension_filter(&values);
    }
    Ok(parsed)
}

fn run_dialog(lua_state: usize, kind: f64, title: &str, filter: &str,
    options: Option<&DialogOptions>) -> Result<Option<Cell>, usize> {
    let Some(raw) = support::global_function(lua_state, "__synx_file_dialog_raw") else {
        return Ok(None);
    };
    let initial = options.map(|options| options.initial_dir.as_str()).unwrap_or("");
    let suggested = options.map(|options| options.suggested_name.as_str()).unwrap_or("");
    let extension = options.map(|options| options.default_extension.as_str()).unwrap_or("");
    let title_cell = text_cell(lua_state, title).unwrap_or_else(support::nil_cell);
    let filter_cell = text_cell(lua_state, filter).unwrap_or_else(support::nil_cell);
    let initial_cell = text_cell(lua_state, initial).unwrap_or_else(support::nil_cell);
    let suggested_cell = text_cell(lua_state, suggested).unwrap_or_else(support::nil_cell);
    let extension_cell = text_cell(lua_state, extension).unwrap_or_else(support::nil_cell);
    let count = support::call_lua(lua_state, raw, &[support::number_cell(kind), title_cell,
        filter_cell, initial_cell, suggested_cell, extension_cell])?;
    let selected = if count >= 1 { support::result_cell(lua_state, 0) } else { None };
    match selected {
        Some(cell) if support::cell_tag(&cell) != TAG_NIL => Ok(Some(cell)),
        _ => {
            let reason = if count >= 2 { support::result_cell(lua_state, 1).as_ref()
                .and_then(support::string_value) } else { None };
            match reason.filter(|reason| !reason.is_empty()) {
                Some(reason) => Err(raise(lua_state, &reason)),
                None => Ok(None),
            }
        }
    }
}

fn item_method(lua_state: usize) -> Result<usize, usize> {
    let Some(closure) = support::current_closure(lua_state) else { return Ok(0); };
    let id = support::upvalue(closure, 1).as_ref().and_then(|cell| {
        (support::cell_tag(cell) == TAG_NUMBER)
            .then(|| f64::from_bits(u64::from_le_bytes(cell[..8].try_into().unwrap())))
    }).unwrap_or(0.0);
    let self_cell = support::argument_cell(lua_state, 1).unwrap_or_else(support::nil_cell);
    let Some(path) = path_of(&self_cell) else {
        return Ok(match id {
            METHOD_IS_FILE | METHOD_IS_FOLDER => support::push_boolean(lua_state, false) as usize,
            _ => support::push_nil(lua_state) as usize,
        });
    };
    match id {
        METHOD_READ => {
            let Some(read) = support::global_function(lua_state, "__synx_abs_read_raw") else { return Ok(0); };
            let path_cell = text_cell(lua_state, &path).unwrap_or_else(support::nil_cell);
            let count = support::call_lua(lua_state, read, &[path_cell])?;
            let data = if count >= 1 { support::result_cell(lua_state, 0) } else { None };
            match data.filter(|cell| support::cell_tag(cell) != TAG_NIL) {
                Some(data) => {
                    if support::push_cell(lua_state, &data) { Ok(1) } else { Ok(0) }
                }
                None => {
                    let reason = if count >= 2 { support::result_cell(lua_state, 1)
                        .and_then(|cell| support::string_value(&cell)) } else { None };
                    Err(raise(lua_state, reason.as_deref()
                        .unwrap_or("MadiumFileDialogItem.Read: cannot read file")))
                }
            }
        }
        METHOD_WRITE | METHOD_APPEND => {
            let append = id == METHOD_APPEND;
            let data = support::argument_cell(lua_state, 2).unwrap_or_else(support::nil_cell);
            if support::cell_tag(&data) != TAG_STRING {
                return Err(raise(lua_state, "MadiumFileDialogItem.Write expects a string"));
            }
            let Some(write) = support::global_function(lua_state, "__synx_abs_write_raw") else { return Ok(0); };
            let path_cell = text_cell(lua_state, &path).unwrap_or_else(support::nil_cell);
            let count = support::call_lua(lua_state, write,
                &[path_cell, data, support::boolean_cell(append)])?;
            let ok = count >= 1 && support::result_cell(lua_state, 0)
                .is_some_and(|cell| support::cell_tag(&cell) == 1 && cell[0] != 0);
            if !ok {
                let reason = if count >= 2 { support::result_cell(lua_state, 1)
                    .and_then(|cell| support::string_value(&cell)) } else { None };
                return Err(raise(lua_state, reason.as_deref()
                    .unwrap_or("MadiumFileDialogItem.Write: write failed")));
            }
            Ok(0)
        }
        METHOD_DELETE => {
            let Some(delete) = support::global_function(lua_state, "__synx_abs_delete_raw") else { return Ok(0); };
            let path_cell = text_cell(lua_state, &path).unwrap_or_else(support::nil_cell);
            let count = support::call_lua(lua_state, delete, &[path_cell])?;
            let ok = count >= 1 && support::result_cell(lua_state, 0)
                .is_some_and(|cell| support::cell_tag(&cell) == 1 && cell[0] != 0);
            if !ok {
                let reason = if count >= 2 { support::result_cell(lua_state, 1)
                    .and_then(|cell| support::string_value(&cell)) } else { None };
                return Err(raise(lua_state, reason.as_deref()
                    .unwrap_or("MadiumFileDialogItem.Delete: delete failed")));
            }
            Ok(0)
        }
        METHOD_GET_NAME => {
            let name = item_name(&path);
            match text_cell(lua_state, &name) { Some(_) => Ok(1), None => Ok(0) }
        }
        METHOD_IS_FILE | METHOD_IS_FOLDER => {
            let name = if id == METHOD_IS_FILE { "__synx_abs_isfile_raw" } else { "__synx_abs_isfolder_raw" };
            let Some(check) = support::global_function(lua_state, name) else {
                return Ok(support::push_boolean(lua_state, false) as usize);
            };
            let path_cell = text_cell(lua_state, &path).unwrap_or_else(support::nil_cell);
            let count = support::call_lua(lua_state, check, &[path_cell])?;
            let value = count >= 1 && support::result_cell(lua_state, 0)
                .is_some_and(|cell| support::cell_tag(&cell) == 1 && cell[0] != 0);
            Ok(support::push_boolean(lua_state, value) as usize)
        }
        METHOD_LIST => {
            let Some(list) = support::global_function(lua_state, "__synx_abs_list_raw") else { return Ok(0); };
            let recursive = support::argument_cell(lua_state, 2)
                .is_some_and(|cell| support::cell_tag(&cell) == 1 && cell[0] != 0);
            let path_cell = text_cell(lua_state, &path).unwrap_or_else(support::nil_cell);
            let count = support::call_lua(lua_state, list,
                &[path_cell, support::boolean_cell(recursive)])?;
            let text = if count >= 1 { support::result_cell(lua_state, 0) } else { None };
            let Some(text) = text.filter(|cell| support::cell_tag(cell) == TAG_STRING) else {
                let reason = if count >= 2 { support::result_cell(lua_state, 1)
                    .and_then(|cell| support::string_value(&cell)) } else { None };
                return Err(raise(lua_state, reason.as_deref()
                    .unwrap_or("MadiumFileDialogItem.List: cannot list folder")));
            };
            let text = support::string_value(&text).unwrap_or_default();
            let entries = split_selected(&text);
            let Some(result) = support::create_table(lua_state, entries.len() as i32, 0) else { return Ok(0); };
            let Some(_result_keep) = support::Keep::store(lua_state, &table_cell(result)) else { return Ok(0); };
            for (index, entry) in entries.iter().enumerate() {
                if index >= MAX_ITEMS { break; }
                let Some(entry_cell) = text_cell(lua_state, entry) else { continue; };
                let Some(item) = wrap_item(lua_state, &entry_cell) else { continue; };
                let item_address = support::cell_address(&item);
                let _ = item_address;
                if let Some(rooted) = support::read_cell(
                    guest::memory::read_ptr(lua_state + guest::layout::LS_TOP)
                        .unwrap_or(0).saturating_sub(guest::layout::TVALUE_STRIDE)) {
                    support::set_table_value(lua_state, &table_cell(result),
                        &support::number_cell((index + 1) as f64), &rooted);
                }
                pop_cells(lua_state, 2);
            }
            match _result_keep.get() {
                Some(cell) => Ok(if support::push_cell(lua_state, &cell) { 1 } else { 0 }),
                None => Ok(0),
            }
        }
        METHOD_MAKE_FOLDER => {
            let name = support::argument_cell(lua_state, 2).unwrap_or_else(support::nil_cell);
            if support::cell_tag(&name) != TAG_STRING {
                return Err(raise(lua_state, "MadiumFileDialogItem.MakeFolder expects a name"));
            }
            let Some(make) = support::global_function(lua_state, "__synx_abs_makefolder_raw") else { return Ok(0); };
            let path_cell = text_cell(lua_state, &path).unwrap_or_else(support::nil_cell);
            let count = support::call_lua(lua_state, make, &[path_cell, name])?;
            let result = if count >= 1 { support::result_cell(lua_state, 0) } else { None };
            let Some(result) = result.filter(|cell| support::cell_tag(cell) == TAG_STRING) else {
                let reason = if count >= 2 { support::result_cell(lua_state, 1)
                    .and_then(|cell| support::string_value(&cell)) } else { None };
                return Err(raise(lua_state, reason.as_deref()
                    .unwrap_or("MadiumFileDialogItem.MakeFolder: cannot create folder")));
            };
            match wrap_item(lua_state, &result) {
                Some(_) => Ok(1),
                None => Ok(0),
            }
        }
        _ => Ok(0),
    }
}

unsafe extern "sysv64" fn item_method_native(lua_state: usize) -> i32 {
    support::finish(item_method(lua_state))
}

unsafe extern "sysv64" fn item_index_native(lua_state: usize) -> i32 {
    let Some(closure) = support::current_closure(lua_state) else { return 0; };
    let Some(methods) = support::upvalue(closure, 1).filter(|cell| support::cell_tag(cell) == TAG_TABLE)
        else { return 0; };
    let key = support::argument_cell(lua_state, 2).unwrap_or_else(support::nil_cell);
    let Some(key_text) = support::string_value(&key) else { return support::push_nil(lua_state); };
    match support::lookup_string_field(support::cell_address(&methods), &key_text) {
        Some((value, tag)) => if support::push_cell(lua_state, &support::cell_from(value, tag)) { 1 } else { 0 },
        None => support::push_nil(lua_state),
    }
}

unsafe extern "sysv64" fn item_tostring_native(lua_state: usize) -> i32 {
    let item = support::argument_cell(lua_state, 1).unwrap_or_else(support::nil_cell);
    match path_of(&item) {
        Some(path) => text_cell(lua_state, &path).map_or(0, |_| 1),
        None => text_cell(lua_state, "").map_or(0, |_| 1),
    }
}

fn dialog_kind(lua_state: usize) -> f64 {
    let Some(closure) = support::current_closure(lua_state) else { return DIALOG_OPEN; };
    support::upvalue(closure, 1).as_ref().and_then(|cell| {
        (support::cell_tag(cell) == TAG_NUMBER)
            .then(|| f64::from_bits(u64::from_le_bytes(cell[..8].try_into().unwrap())))
    }).unwrap_or(DIALOG_OPEN)
}

fn dialog_run(lua_state: usize) -> Result<usize, usize> {
    let kind = dialog_kind(lua_state);
    let first = support::argument_cell(lua_state, 1);
    let second = support::argument_cell(lua_state, 2);
    let _first_keep = first.as_ref().and_then(|cell| support::Keep::store(lua_state, cell));
    let _second_keep = second.as_ref().and_then(|cell| support::Keep::store(lua_state, cell));
    let mut title = match kind {
        DIALOG_OPEN => "Open File",
        DIALOG_OPEN_MULTI => "Open Files",
        DIALOG_SAVE => "Save File",
        _ => "Select Folder",
    }.to_string();
    let mut filter = "All Files\0*.*\0".to_string();
    let mut options: Option<DialogOptions> = None;
    let mut content: Option<Cell> = None;
    let mut has_content = false;
    let relevant = if kind == DIALOG_SAVE { second.as_ref() } else { first.as_ref() };
    if relevant.is_some_and(|cell| support::cell_tag(cell) == TAG_TABLE) {
        if kind == DIALOG_SAVE && second.as_ref().is_some_and(|cell| support::cell_tag(cell) == TAG_TABLE) {
            options = Some(parse_dialog_options(lua_state, 2).map_err(|message| raise(lua_state, &message))?);
            if first.as_ref().is_some_and(|cell| support::cell_tag(cell) == TAG_STRING) {
                content = first;
                has_content = true;
            }
        } else {
            options = Some(parse_dialog_options(lua_state, 1).map_err(|message| raise(lua_state, &message))?);
        }
        let parsed = options.as_ref().unwrap();
        if !parsed.title.is_empty() { title = parsed.title.clone(); }
        if !parsed.filter.is_empty() { filter = parsed.filter.clone(); }
    } else {
        if first.as_ref().is_some_and(|cell| support::cell_tag(cell) == TAG_STRING) {
            filter = support::string_value(first.as_ref().unwrap()).unwrap_or_default();
        }
        if second.as_ref().is_some_and(|cell| support::cell_tag(cell) == TAG_STRING) {
            title = support::string_value(second.as_ref().unwrap()).unwrap_or_default();
        }
    }
    let selected = run_dialog(lua_state, kind, &title, &filter, options.as_ref())?;
    let Some(selected) = selected else {
        if kind == DIALOG_OPEN_MULTI && options.is_none() {
            let Some(empty) = support::create_table(lua_state, 0, 0) else { return Ok(0); };
            let _ = empty;
            return Ok(1);
        }
        return Ok(support::push_nil(lua_state) as usize);
    };
    if kind == DIALOG_OPEN_MULTI {
        let text = support::string_value(&selected).unwrap_or_default();
        let paths = split_selected(&text);
        let Some(result) = support::create_table(lua_state, paths.len() as i32, 0) else { return Ok(0); };
        let Some(_result_keep) = support::Keep::store(lua_state, &table_cell(result)) else { return Ok(0); };
        for (index, path) in paths.iter().enumerate() {
            if index >= MAX_ITEMS { break; }
            if options.is_none() {
                if let Some(cell) = text_cell(lua_state, path) {
                    support::set_table_value(lua_state, &table_cell(result),
                        &support::number_cell((index + 1) as f64), &cell);
                }
            } else if let Some(path_cell) = text_cell(lua_state, path) {
                if wrap_item(lua_state, &path_cell).is_some() {
                    if let Some(item) = support::read_cell(
                        guest::memory::read_ptr(lua_state + guest::layout::LS_TOP)
                            .unwrap_or(0).saturating_sub(guest::layout::TVALUE_STRIDE)) {
                        support::set_table_value(lua_state, &table_cell(result),
                            &support::number_cell((index + 1) as f64), &item);
                    }
                    pop_cells(lua_state, 2);
                }
            }
        }
        return match _result_keep.get() {
            Some(cell) => Ok(if support::push_cell(lua_state, &cell) { 1 } else { 0 }),
            None => Ok(0),
        };
    }
    if kind == DIALOG_SAVE && options.is_some() && has_content {
        let Some(write) = support::global_function(lua_state, "__synx_abs_write_raw") else { return Ok(0); };
        let path_cell = selected;
        let data = content.unwrap_or_else(support::nil_cell);
        let count = support::call_lua(lua_state, write,
            &[path_cell, data, support::boolean_cell(false)])?;
        let ok = count >= 1 && support::result_cell(lua_state, 0)
            .is_some_and(|cell| support::cell_tag(&cell) == 1 && cell[0] != 0);
        if !ok { return Ok(support::push_nil(lua_state) as usize); }
    }
    if options.is_some() {
        // The write call above clobbered the slot the selection lived in.
        let _ = support::push_cell(lua_state, &selected);
        match wrap_item(lua_state, &selected) {
            Some(_) => Ok(1),
            None => Ok(0),
        }
    } else {
        Ok(if support::push_cell(lua_state, &selected) { 1 } else { 0 })
    }
}

unsafe extern "sysv64" fn dialog_run_native(lua_state: usize) -> i32 {
    support::finish(dialog_run(lua_state))
}

pub fn register() -> Result<(), String> {
    let snapshot = guest::exec::ready_snapshot()?;
    support::install(snapshot.image_base, snapshot.lua_state)?;
    let lua_state = snapshot.lua_state;
    let top = guest::memory::read_ptr(lua_state + guest::layout::LS_TOP)
        .ok_or("dialog item stack is unavailable")?;
    let paths = support::create_weak_table(lua_state, "k")
        .ok_or("dialog item path table is unavailable")?;
    // create_weak_table leaves nothing on the stack, so root through a slot.
    let _ = support::push_cell(lua_state, &table_cell(paths));
    if !support::root(lua_state, &table_cell(paths)) {
        return Err("dialog item path table could not be rooted".into());
    }
    pop_cells(lua_state, 1);
    ITEM_PATHS.store(paths, Ordering::Release);
    let methods = support::create_table(lua_state, 0, 9)
        .ok_or("dialog item method table is unavailable")?;
    if !support::root(lua_state, &table_cell(methods)) {
        return Err("dialog item method table could not be rooted".into());
    }
    ITEM_METHODS.store(methods, Ordering::Release);
    let metatable = support::create_table(lua_state, 0, 3)
        .ok_or("dialog item metatable is unavailable")?;
    if !support::root(lua_state, &table_cell(metatable)) {
        return Err("dialog item metatable could not be rooted".into());
    }
    ITEM_METATABLE.store(metatable, Ordering::Release);
    let mut callbacks = support::Callbacks::new()
        .ok_or("dialog item thunk is unavailable")?;
    let method_thunk = callbacks.thunk(item_method_native)
        .ok_or("dialog item method thunk is unavailable")?;
    ITEM_METHOD_THUNK.store(method_thunk, Ordering::Release);
    let run_thunk = callbacks.thunk(dialog_run_native)
        .ok_or("dialog runner thunk is unavailable")?;
    DIALOG_RUN_THUNK.store(run_thunk, Ordering::Release);
    for (name, id) in [("Read", METHOD_READ), ("Write", METHOD_WRITE),
        ("Append", METHOD_APPEND), ("Delete", METHOD_DELETE), ("GetName", METHOD_GET_NAME),
        ("IsFile", METHOD_IS_FILE), ("IsFolder", METHOD_IS_FOLDER), ("List", METHOD_LIST),
        ("MakeFolder", METHOD_MAKE_FOLDER)] {
        let Some(closure) = support::push_closure(lua_state, method_thunk,
            c"dialog item method", &[support::number_cell(id)]) else { return Err("dialog item method could not be built".into()); };
        let _ = support::set_field_value(lua_state, methods, name, &support::function_cell(closure));
        pop_cells(lua_state, 1);
    }
    let index_thunk = callbacks.thunk(item_index_native).ok_or("dialog item index thunk is unavailable")?;
    let tostring_thunk = callbacks.thunk(item_tostring_native).ok_or("dialog item tostring thunk is unavailable")?;
    let Some(index) = support::push_closure(lua_state, index_thunk, c"dialog item index",
        &[table_cell(methods)]) else { return Err("dialog item index could not be built".into()); };
    let _ = support::set_field_value(lua_state, metatable, "__index", &support::function_cell(index));
    pop_cells(lua_state, 1);
    let Some(tostring) = support::push_closure(lua_state, tostring_thunk, c"dialog item tostring", &[])
        else { return Err("dialog item tostring could not be built".into()); };
    let _ = support::set_field_value(lua_state, metatable, "__tostring", &support::function_cell(tostring));
    pop_cells(lua_state, 1);
    let _ = support::set_field_value(lua_state, metatable, "__type", &text_cell(lua_state, "MadiumFileDialogItem").unwrap_or_else(support::nil_cell));
    for (name, kind) in [("openfiledialog", DIALOG_OPEN), ("openfilesdialog", DIALOG_OPEN_MULTI),
        ("savefiledialog", DIALOG_SAVE), ("openfolderdialog", DIALOG_FOLDER)] {
        let Some(runner) = support::push_closure(lua_state, run_thunk, c"dialog runner",
            &[support::number_cell(kind)]) else { return Err("dialog runner could not be built".into()); };
        if !support::publish_function(lua_state, name, runner) {
            return Err(format!("dialog runner {name} could not be published"));
        }
        pop_cells(lua_state, 1);
    }
    for (alias, target) in [("open_file_dialog", "openfiledialog"),
        ("save_file_dialog", "savefiledialog"), ("open_files_dialog", "openfilesdialog"),
        ("open_folder_dialog", "openfolderdialog")] {
        let Some(function) = support::global_function(lua_state, target) else { continue; };
        let _ = support::publish_function(lua_state, alias, function);
    }
    let _ = guest::memory::write_ptr(lua_state + guest::layout::LS_TOP, top);
    Ok(())
}

fn build_extension_filter(entries: &[String]) -> String {
    let mut patterns = Vec::with_capacity(entries.len());
    for entry in entries {
        if entry.contains('*') { patterns.push(entry.clone()); }
        else { patterns.push(format!("*.{entry}")); }
    }
    let joined = patterns.join(";");
    let label = if joined == "*.*" { "All Files" } else { "Custom Files" };
    format!("{label}\0{joined}\0All Files\0*.*\0")
}

fn split_selected(text: &str) -> Vec<String> {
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
    if start < text.len() { result.push(text[start..].to_string()); }
    result
}

fn item_name(path: &str) -> String {
    let trimmed = path.trim_end_matches(['\\', '/']);
    match trimmed.rsplit(['\\', '/']).next() {
        Some(name) if !name.is_empty() => name.to_string(),
        _ => path.to_string(),
    }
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
    }

    #[test]
    fn selections_split_on_newlines_and_skip_empty_lines() {
        assert_eq!(split_selected("a\\b.lua\nc.lua\n"), vec!["a\\b.lua", "c.lua"]);
        assert_eq!(split_selected("only.lua"), vec!["only.lua"]);
        assert_eq!(split_selected(""), Vec::<String>::new());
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
}
