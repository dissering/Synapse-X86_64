//! Native saveinstance: walk the DataModel through the guest API and emit RBXLX.
//!
//! The public contract is unchanged: `saveinstance(options, more_options)`
//! accepts a path string, an Instance, an options table or an instance list,
//! maps the documented aliases (case-insensitively) and never mutates the
//! caller's tables. The serializer itself is this crate's own Rust code; the
//! former UniversalSynSaveInstance chunk is retired.

use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use guest::layout::{LS_BASE, LS_TOP, TAG_BOOLEAN, TAG_NIL, TAG_NUMBER, TAG_STRING,
    TAG_TABLE, TSTRING_DATA, TSTRING_LEN};
use guest::memory::{read_raw, read_u32};

use crate::native::saveinstance_xml::{
    write_document, Collector, Limits, RawValue, SaveError, SavedItem, Source, WalkOptions,
    MAX_CHILDREN,
};
use crate::native::support::{self, Cell};

const TAG_USERDATA: u32 = 8;
const MAX_OPTION_DEPTH: usize = 8;
const MAX_OPTION_ENTRIES: usize = 1 << 18;
const MAX_PROPERTY_NAMES: usize = 4096;
const MAX_BINARY_BYTES: usize = 64 * 1024 * 1024;
const DEFAULT_DECOMPILE_TIMEOUT: f64 = 10.0;

// ---------------------------------------------------------------------------
// Options
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum SaveMode {
    #[default]
    Full,
    Scripts,
    Invalid,
}

/// One option value, read from the guest table without keeping it alive.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum OptionValue {
    Bool(bool),
    Number(f64),
    Text(String),
    Table(Vec<OptionEntry>),
    Cell(Cell),
    Other,
}

impl OptionValue {
    fn truthy(&self) -> bool {
        match self {
            Self::Bool(value) => *value,
            Self::Number(value) => *value != 0.0 && !value.is_nan(),
            Self::Text(value) => !value.is_empty(),
            Self::Table(_) | Self::Cell(_) => true,
            Self::Other => false,
        }
    }

    fn text(&self) -> Option<&str> {
        match self {
            Self::Text(value) => Some(value),
            _ => None,
        }
    }

    fn number(&self) -> Option<f64> {
        match self {
            Self::Number(value) => Some(*value),
            _ => None,
        }
    }

    fn cell(&self) -> Option<Cell> {
        match self {
            Self::Cell(value) => Some(*value),
            _ => None,
        }
    }

    fn strings(&self, out: &mut Vec<String>) {
        match self {
            Self::Text(value) => out.push(value.clone()),
            Self::Table(entries) => {
                for entry in entries {
                    entry.value.strings(out);
                }
            }
            _ => {}
        }
    }

    fn cells(&self, out: &mut Vec<Cell>) {
        match self {
            Self::Cell(value) => out.push(*value),
            Self::Table(entries) => {
                for entry in entries {
                    entry.value.cells(out);
                }
            }
            _ => {}
        }
    }
}

/// One `key = value` pair of an options table.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct OptionEntry {
    pub key: String,
    pub value: OptionValue,
}

impl OptionEntry {
    #[cfg(test)]
    pub(crate) fn new(key: impl Into<String>, value: OptionValue) -> Self {
        Self { key: key.into(), value }
    }
}

/// The first argument, classified the way the vendored wrapper did.
#[derive(Debug, Clone)]
pub(crate) enum SaveInput {
    None,
    Table(Vec<OptionEntry>),
    Path(String),
    Instance(Cell),
    InstanceList(Vec<Cell>),
}

/// Everything the native serializer acts on. Options we accept but do not
/// implement are validated and dropped; unknown keys are ignored like before.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct SaveOptions {
    pub mode: SaveMode,
    pub file_path: Option<String>,
    pub object: Option<Cell>,
    pub extra_instances: Vec<Cell>,
    pub is_model: bool,
    pub decompile: bool,
    pub skip_script_source: bool,
    pub decompile_timeout: f64,
    pub timeout_explicit: bool,
    pub ignore_list: Vec<String>,
    pub decompile_ignore: Vec<String>,
    pub ignore_properties: Vec<String>,
    pub avoid_file_overwrite: bool,
    pub ignore_not_archivable: bool,
    pub ignore_shared_strings: bool,
    pub nil_instances: bool,
}

impl Default for SaveOptions {
    fn default() -> Self {
        Self {
            mode: SaveMode::Full,
            file_path: None,
            object: None,
            extra_instances: Vec::new(),
            is_model: false,
            decompile: false,
            skip_script_source: false,
            decompile_timeout: DEFAULT_DECOMPILE_TIMEOUT,
            timeout_explicit: false,
            ignore_list: vec!["CoreGui".to_string(), "CorePackages".to_string()],
            decompile_ignore: vec!["TextChatService".to_string()],
            ignore_properties: Vec::new(),
            avoid_file_overwrite: true,
            ignore_not_archivable: true,
            ignore_shared_strings: true,
            nil_instances: false,
        }
    }
}

/// Alias -> canonical option, both lowercase.
const OPTION_ALIASES: &[(&str, &str)] = &[
    ("timeout", "decompiletimeout"),
    ("filename", "filepath"),
    ("ignorearchivable", "ignorenotarchivable"),
    ("ignoredefaultprops", "ignoredefaultproperties"),
    ("instancesblacklist", "ignorelist"),
    ("savelocalplayer", "isolatelocalplayer"),
    ("isolateplayergui", "isolatelocalplayer"),
    ("saveplayergui", "isolatelocalplayer"),
    ("savenoncreatable", "savenotcreatable"),
    ("saveplayers", "isolateplayers"),
    ("savecharacters", "saveplayercharacters"),
];

/// Alias -> canonical option whose boolean is inverted, both lowercase.
const OPTION_INVERSE_ALIASES: &[(&str, &str)] = &[
    ("noscripts", "decompile"),
    ("removeplayers", "isolateplayers"),
    ("removeplayercharacters", "saveplayercharacters"),
];

/// Canonical names the wrapper documents. They are accepted even when this
/// native port does not act on them.
const KNOWN_OPTIONS: &[&str] = &[
    "__debug_mode", "readme", "safemode", "killallscripts", "boostfps",
    "shutdownwhendone", "antiidle", "anonymous", "showstatus", "callback", "mode",
    "decompile", "scriptcache", "decompiletimeout", "decompilejobless",
    "savebytecode", "decompileignore", "ignorelist", "extrainstances",
    "ignoreproperties", "savecacheinterval", "filepath", "avoidfileoverwrite",
    "object", "ismodel", "nilinstances", "nilinstancesfixes",
    "ignoredefaultproperties", "ignorenotarchivable",
    "ignorepropertiesofnotscriptsonscriptsmode", "ignorespecialproperties",
    "isolatestarterplayer", "isolateplayers", "isolatelocalplayer",
    "isolatelocalplayercharacter", "saveplayercharacters", "savenotcreatable",
    "notcreatablefixes", "alternativewritefile", "ignoredefaultplayerscripts",
    "ignoresharedstrings", "sharedstringoverwrite", "treatunionsasparts",
];

impl SaveOptions {
    fn apply(&mut self, key: &str, value: &OptionValue, is_model_explicit: &mut Option<bool>) {
        let lowered = key.to_ascii_lowercase();
        let (canonical, invert) = if let Some((_, canonical)) =
            OPTION_ALIASES.iter().find(|(alias, _)| *alias == lowered) {
            (*canonical, false)
        } else if let Some((_, canonical)) =
            OPTION_INVERSE_ALIASES.iter().find(|(alias, _)| *alias == lowered) {
            (*canonical, true)
        } else {
            (lowered.as_str(), false)
        };
        if !KNOWN_OPTIONS.contains(&canonical) {
            return;
        }
        let flag = || if invert { !value.truthy() } else { value.truthy() };
        match canonical {
            "filepath" => {
                if let Some(text) = value.text() {
                    self.file_path = Some(text.to_string());
                }
            }
            "object" => {
                if let Some(cell) = value.cell() {
                    self.object = Some(cell);
                }
            }
            "extrainstances" => {
                let mut cells = Vec::new();
                value.cells(&mut cells);
                self.extra_instances = cells;
            }
            "ismodel" => {
                let flag = flag();
                self.is_model = flag;
                *is_model_explicit = Some(flag);
            }
            "decompile" => {
                self.decompile = flag();
                if lowered == "noscripts" {
                    self.skip_script_source = value.truthy();
                }
            }
            "decompiletimeout" => {
                if let Some(number) = value.number() {
                    self.decompile_timeout = number;
                    self.timeout_explicit = true;
                }
            }
            "ignorelist" => {
                self.ignore_list.clear();
                value.strings(&mut self.ignore_list);
            }
            "decompileignore" => {
                self.decompile_ignore.clear();
                value.strings(&mut self.decompile_ignore);
            }
            "ignoreproperties" => {
                self.ignore_properties.clear();
                value.strings(&mut self.ignore_properties);
            }
            "avoidfileoverwrite" => self.avoid_file_overwrite = flag(),
            "ignorenotarchivable" => self.ignore_not_archivable = flag(),
            "ignoresharedstrings" => self.ignore_shared_strings = flag(),
            "nilinstances" => self.nil_instances = flag(),
            "mode" => {
                if let Some(text) = value.text() {
                    self.mode = match text.to_ascii_lowercase().as_str() {
                        "full" | "optimized" => SaveMode::Full,
                        "scripts" => SaveMode::Scripts,
                        _ => SaveMode::Invalid,
                    };
                }
            }
            _ => {}
        }
    }
}

/// Normalizes the two arguments exactly like the vendored wrapper: the second
/// table replaces the first table, a path string always becomes `FilePath`,
/// and an Instance becomes `Object`.
pub(crate) fn normalize(first: SaveInput, second: Option<Vec<OptionEntry>>) -> SaveOptions {
    let mut options = SaveOptions::default();
    let entries = match second {
        Some(entries) => entries,
        None => match &first {
            SaveInput::Table(entries) => entries.clone(),
            _ => Vec::new(),
        },
    };
    let mut is_model_explicit = None;
    let mut list_argument = false;
    match &first {
        SaveInput::Instance(cell) => options.object = Some(*cell),
        SaveInput::InstanceList(cells) => {
            options.extra_instances = cells.clone();
            options.mode = SaveMode::Invalid;
            list_argument = true;
        }
        _ => {}
    }
    for entry in &entries {
        options.apply(&entry.key, &entry.value, &mut is_model_explicit);
    }
    if let SaveInput::Path(path) = &first {
        options.file_path = Some(path.clone());
    }
    if (options.object.is_some() || list_argument) && is_model_explicit.is_none() {
        options.is_model = true;
    }
    options
}

// ---------------------------------------------------------------------------
// Reading the guest arguments
// ---------------------------------------------------------------------------

fn raise(lua_state: usize, message: &str) -> usize {
    let _ = support::push_text(lua_state, message);
    0
}

fn reset_frame(lua_state: usize) {
    if let Some(base) = guest::memory::read_ptr(lua_state + LS_BASE) {
        let _ = guest::memory::write_ptr(lua_state + LS_TOP, base);
    }
}

fn number_cell_value(cell: &Cell) -> Option<f64> {
    (support::cell_tag(cell) == TAG_NUMBER)
        .then(|| f64::from_bits(support::cell_address(cell) as u64))
}

fn number_to_u32(cell: &Cell) -> Option<u32> {
    let value = number_cell_value(cell)?;
    (value.is_finite() && value >= 0.0 && value <= u32::MAX as f64).then_some(value as u32)
}

fn is_instance(lua_state: usize, value: &Cell) -> Result<bool, usize> {
    if !matches!(support::cell_tag(value), TAG_TABLE | TAG_USERDATA) {
        return Ok(false);
    }
    let Some(typeof_fn) = support::script_global_value(lua_state, "typeof")
        .filter(|cell| support::cell_tag(cell) == guest::layout::TAG_FUNCTION)
        .map(|cell| support::cell_address(&cell)) else {
        return Ok(false);
    };
    let count = support::call_lua(lua_state, typeof_fn, &[*value])?;
    if count < 1 {
        return Ok(false);
    }
    Ok(support::result_cell(lua_state, 0)
        .and_then(|cell| support::string_value(&cell)).as_deref() == Some("Instance"))
}

fn read_option_value(lua_state: usize, cell: &Cell, depth: usize,
    seen: &mut HashSet<usize>) -> Result<OptionValue, usize> {
    match support::cell_tag(cell) {
        TAG_STRING => Ok(OptionValue::Text(support::string_value(cell).unwrap_or_default())),
        TAG_NUMBER => Ok(OptionValue::Number(number_cell_value(cell).unwrap_or(0.0))),
        TAG_BOOLEAN => Ok(OptionValue::Bool(cell[0] != 0)),
        TAG_TABLE => {
            let address = support::cell_address(cell);
            if support::is_table_object(address) {
                Ok(OptionValue::Table(read_option_entries(lua_state, address, depth + 1, seen)?))
            } else {
                Ok(OptionValue::Other)
            }
        }
        _ => Ok(OptionValue::Cell(*cell)),
    }
}

fn read_option_entries(lua_state: usize, table: usize, depth: usize,
    seen: &mut HashSet<usize>) -> Result<Vec<OptionEntry>, usize> {
    if depth > MAX_OPTION_DEPTH || !seen.insert(table) {
        return Ok(Vec::new());
    }
    let mut entries = Vec::new();
    let mut key = support::nil_cell();
    let mut key_keep: Option<support::Keep> = None;
    while entries.len() < MAX_OPTION_ENTRIES {
        let Some((entry_key, entry)) = support::next_entry(lua_state, table, &key)? else {
            break;
        };
        key_keep = support::Keep::store(lua_state, &entry_key);
        key = entry_key;
        let key_text = match support::cell_tag(&key) {
            TAG_STRING => support::string_value(&key),
            TAG_NUMBER => number_cell_value(&key).map(|value| format!("{value}")),
            _ => None,
        };
        let Some(key_text) = key_text else { continue; };
        let value = read_option_value(lua_state, &entry, depth, seen)?;
        entries.push(OptionEntry { key: key_text, value });
    }
    if entries.len() >= MAX_OPTION_ENTRIES
        && support::next_entry(lua_state, table, &key)?.is_some() {
        return Err(raise(lua_state, "saveinstance options are too large"));
    }
    drop(key_keep);
    seen.remove(&table);
    Ok(entries)
}

fn read_save_input(lua_state: usize, cell: &Cell) -> Result<SaveInput, usize> {
    match support::cell_tag(cell) {
        TAG_NIL => Ok(SaveInput::None),
        TAG_STRING => Ok(SaveInput::Path(support::string_value(cell).unwrap_or_default())),
        TAG_TABLE if support::is_table_object(support::cell_address(cell)) => {
            let address = support::cell_address(cell);
            if let Some((_value, tag)) = support::lookup_number_field(address, 1) {
                if tag & support::TAG_MASK == TAG_USERDATA {
                    let mut list = Vec::new();
                    for index in 1..=MAX_OPTION_ENTRIES {
                        let Some((value, tag)) = support::lookup_number_field(address, index)
                            else { break; };
                        if matches!(tag & support::TAG_MASK, TAG_USERDATA | TAG_TABLE) {
                            list.push(support::cell_from(value, tag));
                        }
                    }
                    return Ok(SaveInput::InstanceList(list));
                }
            }
            let mut seen = HashSet::new();
            Ok(SaveInput::Table(read_option_entries(lua_state, address, 0, &mut seen)?))
        }
        _ => Ok(SaveInput::Instance(*cell)),
    }
}

// ---------------------------------------------------------------------------
// Guest source
// ---------------------------------------------------------------------------

fn fnv1a(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for byte in bytes {
        hash ^= *byte as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

struct GuestSource {
    lua_state: usize,
    deadline: Option<Instant>,
    nodes: HashMap<u64, Cell>,
    root_keeps: Vec<support::Keep>,
}

impl GuestSource {
    fn new(lua_state: usize, timeout: Option<f64>) -> Self {
        // Negative, NaN and infinite timeouts mean "no deadline" (the vendored
        // wrapper used -1 to disable it); Duration would panic on them.
        let deadline = match timeout {
            Some(seconds) if seconds.is_finite() && seconds >= 0.0 =>
                Some(Instant::now() + Duration::from_secs_f64(seconds)),
            _ => None,
        };
        Self { lua_state, deadline, nodes: HashMap::new(), root_keeps: Vec::new() }
    }

    fn check_timeout(&self) -> Result<(), SaveError> {
        match self.deadline {
            Some(deadline) if Instant::now() > deadline => Err(SaveError::Timeout),
            _ => Ok(()),
        }
    }

    fn cell(&self, node: u64) -> Result<Cell, SaveError> {
        self.nodes.get(&node).copied().ok_or(SaveError::Guest)
    }

    fn root(&mut self, cell: Cell) -> Result<u64, SaveError> {
        let keep = support::Keep::store(self.lua_state, &cell).ok_or(SaveError::Guest)?;
        self.root_keeps.push(keep);
        let identity = self.identity(&cell)?;
        self.nodes.insert(identity, cell);
        Ok(identity)
    }

    fn identity(&self, cell: &Cell) -> Result<u64, SaveError> {
        if let Some(function) = support::global_function(self.lua_state,
            "__synx_instance_identity_raw") {
            match support::call_lua(self.lua_state, function, &[*cell]) {
                Ok(count) if count >= 2 => {
                    if let Some(unique) = support::result_cell(self.lua_state, 1)
                        .and_then(|cell| support::string_value(&cell)) {
                        if !unique.is_empty() {
                            return Ok(fnv1a(unique.as_bytes()));
                        }
                    }
                }
                Ok(_) => {}
                Err(_) => reset_frame(self.lua_state),
            }
        }
        Ok(support::cell_address(cell) as u64)
    }

    fn safe_index(&self, object: &Cell, name: &str) -> Result<Option<Cell>, SaveError> {
        match support::index_object(self.lua_state, object, name) {
            Ok(value) => Ok(value),
            Err(_) => {
                reset_frame(self.lua_state);
                Ok(None)
            }
        }
    }

    fn safe_method(&self, object: &Cell, name: &str) -> Result<Option<usize>, SaveError> {
        match support::call_object(self.lua_state, object, name, &[]) {
            Ok(count) => Ok(Some(count)),
            Err(_) => {
                reset_frame(self.lua_state);
                Ok(None)
            }
        }
    }

    fn type_of(&self, value: &Cell) -> Result<Option<String>, SaveError> {
        let Some(function) = support::global_function(self.lua_state, "typeof") else {
            return Ok(None);
        };
        match support::call_lua(self.lua_state, function, &[*value]) {
            Ok(count) if count >= 1 => Ok(support::result_cell(self.lua_state, 0)
                .and_then(|cell| support::string_value(&cell))),
            Ok(_) => Ok(None),
            Err(_) => {
                reset_frame(self.lua_state);
                Ok(None)
            }
        }
    }

    fn to_text(&self, value: &Cell) -> Result<Option<String>, SaveError> {
        let Some(function) = support::global_function(self.lua_state, "tostring") else {
            return Ok(None);
        };
        match support::call_lua(self.lua_state, function, &[*value]) {
            Ok(count) if count >= 1 => Ok(support::result_cell(self.lua_state, 0)
                .and_then(|cell| support::string_value(&cell))),
            Ok(_) => Ok(None),
            Err(_) => {
                reset_frame(self.lua_state);
                Ok(None)
            }
        }
    }

    fn number_field(&self, object: &Cell, name: &str) -> Result<Option<f64>, SaveError> {
        match self.safe_index(object, name)? {
            Some(cell) => Ok(number_cell_value(&cell)),
            None => Ok(None),
        }
    }

    fn string_field(&self, object: &Cell, name: &str) -> Result<Option<String>, SaveError> {
        Ok(self.safe_index(object, name)?
            .and_then(|cell| support::string_value(&cell)))
    }

    fn string_bytes(&self, cell: &Cell) -> Option<Vec<u8>> {
        if support::cell_tag(cell) != TAG_STRING {
            return None;
        }
        let string = support::cell_address(cell);
        let length = read_u32(string + TSTRING_LEN)? as usize;
        if length > MAX_BINARY_BYTES {
            return None;
        }
        let mut bytes = vec![0u8; length];
        if length > 0 && !read_raw(string + TSTRING_DATA, &mut bytes) {
            return None;
        }
        Some(bytes)
    }

    fn property_kind(&self, instance: &Cell, name: &str) -> Result<Option<u32>, SaveError> {
        let Some(function) = support::global_function(self.lua_state,
            "__synapse_property_info_raw") else {
            return Ok(None);
        };
        let Some(key) = support::push_text(self.lua_state, name) else {
            return Ok(None);
        };
        match support::call_lua(self.lua_state, function, &[*instance, key]) {
            Ok(count) if count >= 3 =>
                Ok(support::result_cell(self.lua_state, 2).and_then(|cell| number_to_u32(&cell))),
            Ok(_) => Ok(None),
            Err(_) => {
                reset_frame(self.lua_state);
                Ok(None)
            }
        }
    }

    fn convert(&mut self, value: &Cell, hidden_kind: Option<u32>)
        -> Result<Option<RawValue>, SaveError> {
        match support::cell_tag(value) {
            TAG_STRING => {
                let Some(bytes) = self.string_bytes(value) else { return Ok(None); };
                match hidden_kind {
                    Some(30) => Ok(Some(RawValue::BinaryString(bytes))),
                    Some(63) => Ok(Some(RawValue::SharedString(bytes))),
                    _ => Ok(Some(RawValue::String(
                        String::from_utf8_lossy(&bytes).into_owned()))),
                }
            }
            TAG_BOOLEAN => Ok(Some(RawValue::Bool(value[0] != 0))),
            TAG_NUMBER => {
                let number = number_cell_value(value).unwrap_or(0.0);
                // Property kinds from the reflection descriptor: 2 = int,
                // 4 = float, 5 = double (see memory::fallback_type_name).
                if hidden_kind == Some(2) && number.is_finite()
                    && number.abs() <= i64::MAX as f64 {
                    Ok(Some(RawValue::Integer(number as i64)))
                } else if hidden_kind == Some(4) {
                    Ok(Some(RawValue::Float32(number as f32)))
                } else {
                    Ok(Some(RawValue::Float64(number)))
                }
            }
            TAG_USERDATA | TAG_TABLE => {
                // `type_of` reuses the stack base slot that holds `value`.
                let Some(_keep) = support::Keep::store(self.lua_state, value) else {
                    return Err(SaveError::Guest);
                };
                let Some(kind) = self.type_of(value)? else { return Ok(None); };
                self.convert_typed(value, &kind, hidden_kind)
            }
            _ => Ok(None),
        }
    }

    fn convert_typed(&mut self, value: &Cell, kind: &str, hidden_kind: Option<u32>)
        -> Result<Option<RawValue>, SaveError> {
        match kind {
            "Instance" => Ok(Some(RawValue::Instance(self.identity(value)?))),
            "Vector2" => match (self.number_field(value, "X")?, self.number_field(value, "Y")?) {
                (Some(x), Some(y)) => Ok(Some(RawValue::Vector2(x as f32, y as f32))),
                _ => Ok(None),
            },
            "Vector3" => match (self.number_field(value, "X")?, self.number_field(value, "Y")?,
                self.number_field(value, "Z")?) {
                (Some(x), Some(y), Some(z)) =>
                    Ok(Some(RawValue::Vector3([x as f32, y as f32, z as f32]))),
                _ => Ok(None),
            },
            "CFrame" => {
                let Some(count) = self.safe_method(value, "GetComponents")? else {
                    return Ok(None);
                };
                if count < 12 {
                    return Ok(None);
                }
                let mut parts = [0.0f32; 12];
                for (slot, part) in parts.iter_mut().enumerate() {
                    let Some(cell) = support::result_cell(self.lua_state, slot) else {
                        return Ok(None);
                    };
                    let Some(number) = number_cell_value(&cell) else { return Ok(None); };
                    *part = number as f32;
                }
                Ok(Some(RawValue::CFrame(parts)))
            }
            "Color3" => {
                let (Some(r), Some(g), Some(b)) = (self.number_field(value, "R")?,
                    self.number_field(value, "G")?, self.number_field(value, "B")?) else {
                    return Ok(None);
                };
                if hidden_kind == Some(18) {
                    let pack = |component: f64| {
                        (component * 255.0).round().clamp(0.0, 255.0) as u32
                    };
                    let packed = 0xFF00_0000 | pack(r) << 16 | pack(g) << 8 | pack(b);
                    Ok(Some(RawValue::Color3uint8(packed)))
                } else {
                    Ok(Some(RawValue::Color3([r as f32, g as f32, b as f32])))
                }
            }
            "UDim" => {
                let (Some(scale), Some(offset)) = (self.number_field(value, "Scale")?,
                    self.number_field(value, "Offset")?) else {
                    return Ok(None);
                };
                Ok(Some(RawValue::UDim(scale as f32, offset as i32)))
            }
            "UDim2" => {
                let Some(x) = self.safe_index(value, "X")? else { return Ok(None); };
                let Some(_x_keep) = support::Keep::store(self.lua_state, &x) else {
                    return Ok(None);
                };
                let (Some(xs), Some(xo)) = (self.number_field(&x, "Scale")?,
                    self.number_field(&x, "Offset")?) else {
                    return Ok(None);
                };
                let Some(y) = self.safe_index(value, "Y")? else { return Ok(None); };
                let Some(_y_keep) = support::Keep::store(self.lua_state, &y) else {
                    return Ok(None);
                };
                let (Some(ys), Some(yo)) = (self.number_field(&y, "Scale")?,
                    self.number_field(&y, "Offset")?) else {
                    return Ok(None);
                };
                Ok(Some(RawValue::UDim2(xs as f32, xo as i32, ys as f32, yo as i32)))
            }
            "NumberRange" => {
                let (Some(min), Some(max)) = (self.number_field(value, "Min")?,
                    self.number_field(value, "Max")?) else {
                    return Ok(None);
                };
                Ok(Some(RawValue::NumberRange(min as f32, max as f32)))
            }
            "NumberSequence" => {
                let Some(keypoints) = self.safe_index(value, "Keypoints")? else {
                    return Ok(None);
                };
                if support::cell_tag(&keypoints) != TAG_TABLE {
                    return Ok(None);
                }
                let Some(_keypoints_keep) = support::Keep::store(self.lua_state, &keypoints)
                    else { return Ok(None); };
                let address = support::cell_address(&keypoints);
                let mut points = Vec::new();
                for index in 1..=256usize {
                    let Some((raw, tag)) = support::lookup_number_field(address, index)
                        else { break; };
                    let keypoint = support::cell_from(raw, tag);
                    let (Some(time), Some(component), Some(envelope)) =
                        (self.number_field(&keypoint, "Time")?,
                            self.number_field(&keypoint, "Value")?,
                            self.number_field(&keypoint, "Envelope")?) else {
                        continue;
                    };
                    points.push((time as f32, component as f32, envelope as f32));
                }
                if points.is_empty() {
                    return Ok(None);
                }
                Ok(Some(RawValue::NumberSequence(points)))
            }
            "Rect" => {
                let Some(min) = self.safe_index(value, "Min")? else { return Ok(None); };
                let Some(_min_keep) = support::Keep::store(self.lua_state, &min) else {
                    return Ok(None);
                };
                let (Some(min_x), Some(min_y)) = (self.number_field(&min, "X")?,
                    self.number_field(&min, "Y")?) else {
                    return Ok(None);
                };
                let Some(max) = self.safe_index(value, "Max")? else { return Ok(None); };
                let Some(_max_keep) = support::Keep::store(self.lua_state, &max) else {
                    return Ok(None);
                };
                let (Some(max_x), Some(max_y)) = (self.number_field(&max, "X")?,
                    self.number_field(&max, "Y")?) else {
                    return Ok(None);
                };
                Ok(Some(RawValue::Rect([
                    min_x as f32, min_y as f32, max_x as f32, max_y as f32,
                ])))
            }
            "BrickColor" => Ok(self.number_field(value, "Number")?
                .map(|number| RawValue::BrickColor(number as i32))),
            "EnumItem" => {
                let Some(qualified) = self.to_text(value)? else { return Ok(None); };
                let mut parts = qualified.split('.');
                let (Some("Enum"), Some(enum_type), Some(item), None) = (parts.next(),
                    parts.next(), parts.next(), parts.next()) else {
                    return Ok(None);
                };
                let enum_value = self.number_field(value, "Value")?.unwrap_or(0.0) as i32;
                Ok(Some(RawValue::EnumItem {
                    enum_type: enum_type.to_string(),
                    item: item.to_string(),
                    value: enum_value,
                }))
            }
            "Content" => {
                let uri = self.string_field(value, "Uri")?.unwrap_or_default();
                if !uri.is_empty() {
                    return Ok(Some(RawValue::Content(uri)));
                }
                if let Some(object) = self.safe_index(value, "Object")? {
                    if matches!(support::cell_tag(&object), TAG_USERDATA | TAG_TABLE) {
                        let Some(_object_keep) = support::Keep::store(self.lua_state, &object)
                            else { return Ok(None); };
                        return Ok(Some(RawValue::Instance(self.identity(&object)?)));
                    }
                }
                Ok(Some(RawValue::Content(String::new())))
            }
            "SharedString" => {
                let Some(function) = support::global_function(self.lua_state, "tostring")
                    else { return Ok(None); };
                match support::call_lua(self.lua_state, function, &[*value]) {
                    Ok(count) if count >= 1 => {
                        let Some(cell) = support::result_cell(self.lua_state, 0) else {
                            return Ok(None);
                        };
                        Ok(self.string_bytes(&cell).map(RawValue::SharedString))
                    }
                    _ => {
                        reset_frame(self.lua_state);
                        Ok(None)
                    }
                }
            }
            _ => Ok(None),
        }
    }
}

impl Source for GuestSource {
    type Guard = Option<support::Keep>;

    fn class_name(&mut self, node: u64) -> Result<String, SaveError> {
        let cell = self.cell(node)?;
        self.safe_index(&cell, "ClassName")?
            .and_then(|value| support::string_value(&value))
            .ok_or(SaveError::Guest)
    }

    fn name(&mut self, node: u64) -> Result<String, SaveError> {
        let cell = self.cell(node)?;
        Ok(self.safe_index(&cell, "Name")?
            .and_then(|value| support::string_value(&value))
            .unwrap_or_default())
    }

    fn property_names(&mut self, node: u64) -> Result<Vec<String>, SaveError> {
        let cell = self.cell(node)?;
        let Some(function) = support::global_function(self.lua_state,
            "__synx_property_names") else {
            return Err(SaveError::Guest);
        };
        let count = support::call_lua(self.lua_state, function, &[cell])
            .map_err(|_| SaveError::Guest)?;
        let Some(raw) = (count >= 1).then(|| support::result_cell(self.lua_state, 0))
            .flatten() else {
            return Ok(Vec::new());
        };
        let Some(text) = support::string_value(&raw) else {
            return Ok(Vec::new());
        };
        let mut names: Vec<String> = Vec::new();
        for name in text.split('\n') {
            if name.is_empty() {
                continue;
            }
            if names.len() >= MAX_PROPERTY_NAMES {
                return Err(SaveError::Properties);
            }
            if !names.iter().any(|seen| seen == name) {
                names.push(name.to_string());
            }
        }
        Ok(names)
    }

    fn property(&mut self, node: u64, name: &str) -> Result<Option<RawValue>, SaveError> {
        self.check_timeout()?;
        let cell = self.cell(node)?;
        if let Some(value) = self.safe_index(&cell, name)? {
            if support::cell_tag(&value) != TAG_NIL {
                return self.convert(&value, None);
            }
        }
        let Some(hidden) = support::global_function(self.lua_state, "gethiddenproperty")
            else { return Ok(None); };
        let kind = self.property_kind(&cell, name)?;
        let Some(key) = support::push_text(self.lua_state, name) else { return Ok(None); };
        match support::call_lua(self.lua_state, hidden, &[cell, key]) {
            Ok(count) if count >= 1 => {
                let value = support::result_cell(self.lua_state, 0)
                    .unwrap_or_else(support::nil_cell);
                if support::cell_tag(&value) == TAG_NIL {
                    return Ok(None);
                }
                self.convert(&value, kind)
            }
            Ok(_) => Ok(None),
            Err(_) => {
                reset_frame(self.lua_state);
                Ok(None)
            }
        }
    }

    fn children(&mut self, node: u64) -> Result<(Vec<u64>, Self::Guard), SaveError> {
        self.check_timeout()?;
        let cell = self.cell(node)?;
        let Some(count) = self.safe_method(&cell, "GetChildren")? else {
            return Ok((Vec::new(), None));
        };
        if count < 1 {
            return Ok((Vec::new(), None));
        }
        let Some(children) = support::result_cell(self.lua_state, 0)
            .filter(|cell| support::cell_tag(cell) == TAG_TABLE) else {
            return Ok((Vec::new(), None));
        };
        let keep = support::Keep::store(self.lua_state, &children);
        let address = support::cell_address(&children);
        let mut out = Vec::new();
        for index in 1..=MAX_CHILDREN {
            let Some((value, tag)) = support::lookup_number_field(address, index)
                else { break; };
            if !matches!(tag & support::TAG_MASK, TAG_USERDATA | TAG_TABLE) {
                continue;
            }
            let child = support::cell_from(value, tag);
            let identity = self.identity(&child)?;
            self.nodes.insert(identity, child);
            out.push(identity);
        }
        if out.len() == MAX_CHILDREN
            && support::lookup_number_field(address, MAX_CHILDREN + 1).is_some() {
            return Err(SaveError::Nodes);
        }
        Ok((out, keep))
    }
}

// ---------------------------------------------------------------------------
// Saving
// ---------------------------------------------------------------------------

fn sanitize_file_name(text: &str) -> String {
    let mut out = String::new();
    let mut last_space = false;
    for character in text.chars() {
        if character.is_ascii_alphanumeric() || character == '_' {
            out.push(character);
            last_space = false;
        } else if character == ' ' && !last_space {
            out.push(' ');
            last_space = true;
        }
    }
    let trimmed = out.trim();
    let capped: String = trimmed.chars().take(240).collect();
    if capped.is_empty() { "place".to_string() } else { capped }
}

fn game_place_id(lua_state: usize) -> Option<String> {
    let game = support::global_value(lua_state, "game")?;
    match support::index_object(lua_state, &game, "PlaceId") {
        Ok(Some(cell)) => number_cell_value(&cell).map(|value| format!("{value}")),
        Ok(None) => None,
        Err(_) => {
            reset_frame(lua_state);
            None
        }
    }
}

fn output_path(lua_state: usize, options: &SaveOptions, is_model: bool) -> String {
    let extension = if is_model { ".rbxmx" } else { ".rbxlx" };
    let base = match &options.file_path {
        Some(path) if !path.is_empty() => path.clone(),
        _ => {
            let place = game_place_id(lua_state).unwrap_or_else(|| "game".to_string());
            if is_model {
                sanitize_file_name(&format!("model {place}"))
            } else {
                sanitize_file_name(&format!("place {place}"))
            }
        }
    };
    let mut candidate = base.clone();
    if options.avoid_file_overwrite {
        let mut counter = 0usize;
        while crate::native::fs::resolve_workspace_path(&format!("{candidate}{extension}"), false)
            .map(|path| path.exists()).unwrap_or(false) {
            counter += 1;
            candidate = format!("{base}({counter})");
        }
    }
    format!("{candidate}{extension}")
}

fn collect_document(lua_state: usize, options: &SaveOptions)
    -> Result<(Vec<SavedItem>, bool), SaveError> {
    let limits = Limits::default();
    let timeout = options.timeout_explicit.then_some(options.decompile_timeout);
    let mut source = GuestSource::new(lua_state, timeout);
    let mut collector = Collector::new(limits, WalkOptions {
        scripts_only: options.mode == SaveMode::Scripts,
        save_scripts: !options.skip_script_source,
        ignore_list: options.ignore_list.clone(),
        decompile_ignore: options.decompile_ignore.clone(),
        ignore_properties: options.ignore_properties.clone(),
        ignore_shared_strings: options.ignore_shared_strings,
        ignore_not_archivable: options.ignore_not_archivable,
    });
    let mut items = Vec::new();
    if let Some(object) = options.object {
        let root = source.root(object)?;
        // `saveinstance(game, {})` is a place save, not a model of the DataModel.
        if source.class_name(root)? == "DataModel" {
            items.extend(collector.walk(&mut source, &[root], false)?);
            return Ok((items, false));
        }
        items.extend(collector.walk(&mut source, &[root], true)?);
    } else if options.mode == SaveMode::Invalid {
        if options.extra_instances.is_empty() {
            return Err(SaveError::Empty);
        }
        let mut roots = Vec::new();
        for cell in &options.extra_instances {
            roots.push(source.root(*cell)?);
        }
        items.extend(collector.walk(&mut source, &roots, true)?);
    } else {
        let Some(game) = support::global_value(lua_state, "game") else {
            return Err(SaveError::Guest);
        };
        let game_root = source.root(game)?;
        items.extend(collector.walk(&mut source, &[game_root], false)?);
        if options.nil_instances {
            if let Some(function) = support::global_function(lua_state, "getnilinstances") {
                let count = support::call_lua(lua_state, function, &[])
                    .map_err(|_| SaveError::Guest)?;
                if count >= 1 {
                    if let Some(list) = support::result_cell(lua_state, 0)
                        .filter(|cell| support::cell_tag(cell) == TAG_TABLE) {
                        let _list_keep = support::Keep::store(lua_state, &list);
                        let address = support::cell_address(&list);
                        let mut roots = Vec::new();
                        for index in 1..=MAX_CHILDREN {
                            let Some((value, tag)) = support::lookup_number_field(address, index)
                                else { break; };
                            if matches!(tag & support::TAG_MASK, TAG_USERDATA | TAG_TABLE) {
                                roots.push(source.root(support::cell_from(value, tag))?);
                            }
                        }
                        items.extend(collector.walk(&mut source, &roots, true)?);
                    }
                }
            }
        }
    }
    Ok((items, options.is_model))
}

fn saveinstance(lua_state: usize) -> Result<usize, usize> {
    let first = support::argument_cell(lua_state, 1).unwrap_or_else(support::nil_cell);
    let second = support::argument_cell(lua_state, 2).unwrap_or_else(support::nil_cell);
    let first_tag = support::cell_tag(&first);
    // Guest calls below reuse the stack base slots, so keep both arguments
    // reachable for the whole request.
    let _first_keep = if first_tag != TAG_NIL {
        support::Keep::store(lua_state, &first)
    } else {
        None
    };
    let _second_keep = if support::cell_tag(&second) != TAG_NIL {
        support::Keep::store(lua_state, &second)
    } else {
        None
    };
    if first_tag != TAG_NIL && first_tag != TAG_TABLE && first_tag != TAG_STRING
        && !is_instance(lua_state, &first)? {
        return Err(raise(lua_state, "saveinstance expects options, an Instance, or a path"));
    }
    let second_tag = support::cell_tag(&second);
    if second_tag != TAG_NIL && second_tag != TAG_TABLE {
        return Err(raise(lua_state, "saveinstance options must be a table"));
    }
    let input = read_save_input(lua_state, &first)?;
    let more = if second_tag == TAG_TABLE {
        let table = support::cell_address(&second);
        if !support::is_table_object(table) {
            return Err(raise(lua_state, "saveinstance options must be a table"));
        }
        let mut seen = HashSet::new();
        Some(read_option_entries(lua_state, table, 0, &mut seen)?)
    } else {
        None
    };
    let options = normalize(input, more);
    if options.decompile_timeout.is_nan() {
        return Err(raise(lua_state, "saveinstance: timeout must be a number"));
    }
    let (items, is_model) = collect_document(lua_state, &options)
        .map_err(|error| raise(lua_state, &error.to_string()))?;
    let xml = write_document(&items, is_model, &Limits::default())
        .map_err(|error| raise(lua_state, &error.to_string()))?;
    let path = output_path(lua_state, &options, is_model);
    crate::native::fs::write_workspace_file(&path, xml.as_bytes())
        .map_err(|reason| raise(lua_state, &reason))?;
    Ok(0)
}

unsafe extern "sysv64" fn saveinstance_native(lua_state: usize) -> i32 {
    support::finish(saveinstance(lua_state))
}

/// Installs the native serializer at the point the Lua vendor block used to run.
pub fn install() -> Result<(), String> {
    let snapshot = guest::exec::ready_snapshot()?;
    support::install(snapshot.image_base, snapshot.lua_state)?;
    let mut callbacks = support::Callbacks::new()
        .ok_or("saveinstance thunk is unavailable")?;
    let wrapper = callbacks.publish(snapshot.lua_state, "__synx_saveinstance_raw",
        saveinstance_native).ok_or("saveinstance wrapper could not be installed")?;
    support::publish_function(snapshot.lua_state, "saveinstance", wrapper)
        .then_some(()).ok_or_else(|| "saveinstance could not be published".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::native::saveinstance_xml::test_xml::{self, ParsedDocument, ParsedItem, ParsedValue};
    use crate::native::saveinstance_xml::{SavedProperty, SavedValue};

    fn cell(address: usize) -> Cell {
        support::cell_from(address, TAG_USERDATA)
    }

    #[test]
    fn options_are_case_insensitive_and_aliased() {
        let entries = vec![
            OptionEntry::new("Noscripts", OptionValue::Bool(true)),
            OptionEntry::new("TIMEOUT", OptionValue::Number(3.0)),
            OptionEntry::new("FileName", OptionValue::Text("out".into())),
        ];
        let options = normalize(SaveInput::None, Some(entries));
        assert!(!options.decompile);
        assert!(options.skip_script_source);
        assert_eq!(options.decompile_timeout, 3.0);
        assert!(options.timeout_explicit);
        assert_eq!(options.file_path.as_deref(), Some("out"));
    }

    #[test]
    fn noscripts_false_keeps_scripts_enabled() {
        let entries = vec![OptionEntry::new("noScripts", OptionValue::Bool(false))];
        let options = normalize(SaveInput::None, Some(entries));
        assert!(options.decompile);
        assert!(!options.skip_script_source);
    }

    #[test]
    fn path_argument_becomes_file_path_and_overrides_the_option() {
        let entries = vec![OptionEntry::new("FilePath", OptionValue::Text("option".into()))];
        let options = normalize(SaveInput::Path("direct".into()), Some(entries));
        assert_eq!(options.file_path.as_deref(), Some("direct"));
    }

    #[test]
    fn second_table_replaces_first_table() {
        let first = vec![OptionEntry::new("FilePath", OptionValue::Text("first".into()))];
        let second = vec![OptionEntry::new("Noscripts", OptionValue::Bool(true))];
        let options = normalize(SaveInput::Table(first), Some(second));
        assert_eq!(options.file_path, None);
        assert!(options.skip_script_source);
    }

    #[test]
    fn instance_argument_selects_the_object_and_model_mode() {
        let handle = cell(0x1234);
        let options = normalize(SaveInput::Instance(handle), None);
        assert_eq!(options.object, Some(handle));
        assert!(options.is_model);
        let entries = vec![OptionEntry::new("IsModel", OptionValue::Bool(false))];
        let options = normalize(SaveInput::Instance(handle), Some(entries));
        assert!(!options.is_model);
    }

    #[test]
    fn instance_list_switches_to_invalid_mode() {
        let list = vec![cell(0x10), cell(0x20)];
        let options = normalize(SaveInput::InstanceList(list.clone()), None);
        assert_eq!(options.extra_instances, list);
        assert_eq!(options.mode, SaveMode::Invalid);
        assert!(options.is_model);
    }

    #[test]
    fn ignore_list_entries_are_collected_and_replace_the_default() {
        let entries = vec![OptionEntry::new("InstancesBlacklist", OptionValue::Table(vec![
            OptionEntry::new("1", OptionValue::Text("CoreGui".into())),
            OptionEntry::new("2", OptionValue::Text("Wanted".into())),
        ]))];
        let options = normalize(SaveInput::None, Some(entries));
        assert_eq!(options.ignore_list, vec!["CoreGui".to_string(), "Wanted".to_string()]);
    }

    #[test]
    fn unknown_options_are_ignored_and_defaults_stay() {
        let entries = vec![
            OptionEntry::new("NotAnOption", OptionValue::Bool(true)),
            OptionEntry::new("SafeMode", OptionValue::Bool(true)),
        ];
        let options = normalize(SaveInput::None, Some(entries));
        assert_eq!(options, SaveOptions::default());
    }

    #[test]
    fn file_names_are_sanitized() {
        assert_eq!(sanitize_file_name("place 12345"), "place 12345");
        assert_eq!(sanitize_file_name("a/b:c*d?e"), "abcde");
        assert_eq!(sanitize_file_name("   "), "place");
        assert_eq!(sanitize_file_name("x".repeat(400).as_str()).len(), 240);
    }

    // ---- virtual instance tree -------------------------------------------

    use roblox_bridge::{Bridge, BridgeMode, Instance, ReflectionVariant, VariantKind};

    struct BridgeSource<'a> {
        bridge: &'a mut Bridge,
        nodes: HashMap<u64, Instance>,
    }

    impl<'a> BridgeSource<'a> {
        fn new(bridge: &'a mut Bridge) -> Self {
            Self { bridge, nodes: HashMap::new() }
        }

        fn root(&mut self, instance: Instance) -> u64 {
            let id = instance.id();
            self.nodes.insert(id, instance);
            id
        }

        fn instance(&self, node: u64) -> Result<Instance, SaveError> {
            self.nodes.get(&node).cloned().ok_or(SaveError::Malformed("node"))
        }
    }

    impl Source for BridgeSource<'_> {
        type Guard = ();

        fn class_name(&mut self, node: u64) -> Result<String, SaveError> {
            Ok(self.instance(node)?.class_name())
        }

        fn name(&mut self, node: u64) -> Result<String, SaveError> {
            Ok(self.instance(node)?.name())
        }

        fn property_names(&mut self, node: u64) -> Result<Vec<String>, SaveError> {
            Ok(self.instance(node)?.property_names())
        }

        fn property(&mut self, node: u64, name: &str) -> Result<Option<RawValue>, SaveError> {
            let instance = self.instance(node)?;
            let Some(variant) = self.bridge.get_property(&instance, name) else {
                return Ok(None);
            };
            Ok(variant_to_raw(variant))
        }

        fn children(&mut self, node: u64) -> Result<(Vec<u64>, Self::Guard), SaveError> {
            let instance = self.instance(node)?;
            let mut ids = Vec::new();
            for child in instance.children() {
                let id = child.id();
                self.nodes.insert(id, child);
                ids.push(id);
            }
            Ok((ids, ()))
        }
    }

    fn variant_to_raw(variant: ReflectionVariant) -> Option<RawValue> {
        match variant.kind {
            VariantKind::Nil => None,
            VariantKind::Boolean => Some(RawValue::Bool(variant.bool_value)),
            VariantKind::Integer => Some(RawValue::Integer(variant.int_value)),
            VariantKind::Number => Some(RawValue::Float64(variant.number_value)),
            VariantKind::String => Some(RawValue::String(variant.string_value)),
            VariantKind::Vector2 => {
                let value = variant.vector2;
                Some(RawValue::Vector2(value.x, value.y))
            }
            VariantKind::Vector3 => {
                let value = variant.vector3;
                Some(RawValue::Vector3([value.x, value.y, value.z]))
            }
            VariantKind::Color3 => {
                let value = variant.color3;
                Some(RawValue::Color3([value.r, value.g, value.b]))
            }
            VariantKind::CoordinateFrame => {
                let value = variant.cframe;
                let position = value.position;
                let mut parts = [0.0f32; 12];
                parts[0] = position.x;
                parts[1] = position.y;
                parts[2] = position.z;
                let rotation: [f32; 9] = value.rotation;
                parts[3..].copy_from_slice(&rotation);
                Some(RawValue::CFrame(parts))
            }
            VariantKind::UDim2 => {
                let value = variant.udim2;
                Some(RawValue::UDim2(
                    value.first.scale, value.first.offset,
                    value.second.scale, value.second.offset))
            }
            VariantKind::NumberRange => {
                let value = variant.number_range;
                Some(RawValue::NumberRange(value.component[0], value.component[1]))
            }
            VariantKind::EnumItem => Some(RawValue::EnumItem {
                enum_type: variant.enum_type_name,
                item: variant.enum_item_name,
                value: variant.enum_value,
            }),
            VariantKind::BrickColor => Some(RawValue::BrickColor(variant.brick_color_id)),
            VariantKind::Object => variant.object.map(|instance| RawValue::Instance(instance.id())),
        }
    }

    fn walk_options() -> WalkOptions {
        WalkOptions { save_scripts: true, ..WalkOptions::default() }
    }

    fn collect_bridge(bridge: &mut Bridge, root: &Instance, options: WalkOptions,
        limits: Limits) -> Result<Vec<SavedItem>, SaveError> {
        let mut source = BridgeSource::new(bridge);
        let root = source.root(root.clone());
        let mut collector = Collector::new(limits, options);
        collector.walk(&mut source, &[root], true)
    }

    fn bridge_tree() -> (Bridge, Instance) {
        let mut bridge = Bridge::new(BridgeMode::Standalone);
        let game = bridge.game().expect("game");
        let root = bridge.create_instance("Folder", Some(&game), "Root").expect("root");
        let part = bridge.create_instance("Part", Some(&root), "Brick").expect("part");
        bridge.set_property(&part, "Size",
            &ReflectionVariant::make_vector3(4.0, 1.5, 2.25)).expect("size");
        bridge.set_property(&part, "Anchored",
            &ReflectionVariant::make_bool(true)).expect("anchored");
        bridge.set_property(&part, "Transparency",
            &ReflectionVariant::make_number(0.25)).expect("transparency");
        bridge.set_property(&part, "Color",
            &ReflectionVariant::make_color3(0.2, 0.4, 0.6)).expect("color");
        bridge.set_property(&part, "Material",
            &ReflectionVariant::make_enum_item("Material", "Neon", 288)).expect("material");
        bridge.set_property(&part, "BrickColor",
            &ReflectionVariant::make_brick_color(194, "Medium stone grey")).expect("brick");
        bridge.set_property(&part, "Position",
            &ReflectionVariant::make_udim2(0.5, 10, 0.25, -4)).expect("udim2");
        let cframe = roblox_bridge::pinned::structs::CoordinateFrame {
            rotation: [0.0, -1.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0],
            position: roblox_bridge::pinned::structs::Vector3 { x: 1.5, y: -2.5, z: 3.5 },
        };
        bridge.set_property(&part, "CFrame",
            &ReflectionVariant::make_coordinate_frame(&cframe)).expect("cframe");
        bridge.set_property(&part, "Note",
            &ReflectionVariant::make_string("a < b & \"c\" ]]> d")).expect("note");
        let value = bridge.create_instance("IntValue", Some(&root), "Count").expect("int");
        bridge.set_property(&value, "Value",
            &ReflectionVariant::make_integer(42)).expect("int value");
        let ratio = bridge.create_instance("NumberValue", Some(&root), "Ratio").expect("num");
        bridge.set_property(&ratio, "Value",
            &ReflectionVariant::make_number(2.5)).expect("num value");
        let flag = bridge.create_instance("BoolValue", Some(&root), "Flag").expect("bool");
        bridge.set_property(&flag, "Value",
            &ReflectionVariant::make_bool(true)).expect("bool value");
        let script = bridge.create_instance("Script", Some(&root), "Main").expect("script");
        bridge.set_property(&script, "Source",
            &ReflectionVariant::make_string("print('hi')\n-- <tag>")).expect("source");
        let link = bridge.create_instance("ObjectValue", Some(&root), "Link").expect("link");
        bridge.set_property(&link, "Value",
            &ReflectionVariant::make_object(part.clone())).expect("link value");
        let nested = bridge.create_instance("Folder", Some(&part), "Nested").expect("nested");
        let range = bridge.create_instance("NumberValue", Some(&nested), "Range").expect("range");
        bridge.set_property(&range, "Value",
            &ReflectionVariant::make_number_range(1.5, 7.5)).expect("range value");
        (bridge, root)
    }

    fn assert_item(expected: &SavedItem, actual: &ParsedItem, document: &ParsedDocument) {
        assert_eq!(expected.class_name, actual.class);
        assert_eq!(expected.referent, actual.referent);
        assert_eq!(expected.properties.len(), actual.properties.len(),
            "property count on {}", expected.class_name);
        for property in &expected.properties {
            let parsed = actual.properties.iter()
                .find(|(name, _)| name == &property.name)
                .unwrap_or_else(|| panic!("missing property {}", property.name));
            assert_eq!(expected_as_parsed(&property.value, document), parsed.1,
                "property {} on {}", property.name, expected.class_name);
        }
        assert_eq!(expected.children.len(), actual.children.len(),
            "child count on {}", expected.class_name);
        for (expected, actual) in expected.children.iter().zip(&actual.children) {
            assert_item(expected, actual, document);
        }
    }

    fn expected_as_parsed(value: &SavedValue, document: &ParsedDocument) -> ParsedValue {
        match value {
            SavedValue::String(value) => ParsedValue::String(value.clone()),
            SavedValue::BinaryString(value) => ParsedValue::BinaryString(value.clone()),
            SavedValue::Bool(value) => ParsedValue::Bool(*value),
            SavedValue::Int32(value) => ParsedValue::Int(*value as i64),
            SavedValue::Int64(value) => ParsedValue::Int(*value),
            SavedValue::Float32(value) => ParsedValue::Float32(*value),
            SavedValue::Float64(value) => ParsedValue::Float64(*value),
            SavedValue::Vector2(x, y) => ParsedValue::Vector2(*x, *y),
            SavedValue::Vector3(value) => ParsedValue::Vector3(*value),
            SavedValue::CFrame(value) => ParsedValue::CFrame(*value),
            SavedValue::Color3(value) => ParsedValue::Color3(*value),
            SavedValue::Color3uint8(value) => ParsedValue::Color3uint8(*value),
            SavedValue::UDim(scale, offset) => ParsedValue::UDim(*scale, *offset),
            SavedValue::UDim2(xs, xo, ys, yo) => ParsedValue::UDim2(*xs, *xo, *ys, *yo),
            SavedValue::NumberRange(min, max) => ParsedValue::NumberRange(*min, *max),
            SavedValue::NumberSequence(points) => ParsedValue::NumberSequence(points.clone()),
            SavedValue::Rect(value) => ParsedValue::Rect(*value),
            SavedValue::BrickColor(value) => ParsedValue::BrickColor(*value),
            SavedValue::EnumItem { enum_type, item, value } => ParsedValue::Enum {
                enum_type: enum_type.clone(), item: item.clone(), value: *value,
            },
            SavedValue::Content(value) => ParsedValue::Content(value.clone()),
            SavedValue::SharedString(content) => {
                let key = document.shared.iter()
                    .find(|(_, value)| value.as_slice() == content.as_slice())
                    .unwrap_or_else(|| panic!("shared string content missing"))
                    .0.clone();
                ParsedValue::SharedString(key)
            }
            SavedValue::Ref(referent) => ParsedValue::Ref(referent.clone()),
            SavedValue::ProtectedString(value) => ParsedValue::ProtectedString(value.clone()),
        }
    }

    #[test]
    fn bridge_tree_round_trips_every_property() {
        let (mut bridge, root) = bridge_tree();
        let items = collect_bridge(&mut bridge, &root, walk_options(), Limits::default())
            .expect("collect");
        let xml = write_document(&items, false, &Limits::default()).expect("write");
        let document = test_xml::parse(&xml);
        assert_eq!(items.len(), document.items.len());
        for (expected, actual) in items.iter().zip(&document.items) {
            assert_item(expected, actual, &document);
        }
        assert!(document.items[0].children.len() >= 4);
    }

    #[test]
    fn bridge_noscripts_skips_script_source() {
        let (mut bridge, root) = bridge_tree();
        let options = WalkOptions { save_scripts: false, ..WalkOptions::default() };
        let items = collect_bridge(&mut bridge, &root, options, Limits::default())
            .expect("collect");
        let script = items[0].children.iter()
            .find(|item| item.class_name == "Script").expect("script item");
        assert!(script.properties.iter().all(|property| property.name != "Source"));
        let xml = write_document(&items, false, &Limits::default()).expect("write");
        assert!(!xml.contains("ProtectedString name=\"Source\""));
    }

    #[test]
    fn scripts_only_prunes_non_script_branches() {
        let mut bridge = Bridge::new(BridgeMode::Standalone);
        let game = bridge.game().expect("game");
        let root = bridge.create_instance("Folder", Some(&game), "Root").expect("root");
        bridge.create_instance("Part", Some(&root), "Brick").expect("part");
        let holder = bridge.create_instance("Folder", Some(&root), "Holder").expect("holder");
        bridge.create_instance("Script", Some(&holder), "Main").expect("script");
        let options = WalkOptions { scripts_only: true, save_scripts: true,
            ..WalkOptions::default() };
        let items = collect_bridge(&mut bridge, &root, options, Limits::default())
            .expect("collect");
        let classes: Vec<&str> = items.iter().map(|item| item.class_name.as_str()).collect();
        assert_eq!(classes, vec!["Folder"]);
        assert_eq!(items[0].children.len(), 1);
        assert_eq!(items[0].children[0].class_name, "Folder");
        assert_eq!(items[0].children[0].children[0].class_name, "Script");
    }

    #[test]
    fn over_deep_tree_fails_closed() {
        let mut bridge = Bridge::new(BridgeMode::Standalone);
        let game = bridge.game().expect("game");
        let mut parent = bridge.create_instance("Folder", Some(&game), "0").expect("folder");
        for index in 1..40 {
            parent = bridge.create_instance("Folder", Some(&parent),
                &index.to_string()).expect("folder");
        }
        let options = WalkOptions { save_scripts: true, ..WalkOptions::default() };
        let limits = Limits { max_depth: 8, ..Limits::default() };
        let result = collect_bridge(&mut bridge, &game, options, limits);
        assert_eq!(result, Err(SaveError::Depth));
    }

    #[test]
    fn malformed_item_fails_closed() {
        let item = SavedItem {
            class_name: String::new(),
            referent: "RBX00000000000000000000000000000000".to_string(),
            properties: Vec::new(),
            children: Vec::new(),
        };
        assert_eq!(write_document(&[item], false, &Limits::default()),
            Err(SaveError::Malformed("class name")));
        let item = SavedItem {
            class_name: "Folder".to_string(),
            referent: "not-a-referent".to_string(),
            properties: Vec::new(),
            children: Vec::new(),
        };
        assert_eq!(write_document(&[item], false, &Limits::default()),
            Err(SaveError::Malformed("referent")));
    }

    #[test]
    fn size_limit_fails_closed() {
        let item = SavedItem {
            class_name: "Folder".to_string(),
            referent: "RBX00000000000000000000000000000000".to_string(),
            properties: vec![SavedProperty {
                name: "Name".to_string(),
                value: SavedValue::String("x".repeat(64)),
            }],
            children: Vec::new(),
        };
        let limits = Limits { max_xml_bytes: 128, ..Limits::default() };
        assert_eq!(write_document(&[item], false, &limits), Err(SaveError::Size));
    }

    #[test]
    fn extended_value_types_round_trip() {
        let target = "RBX00000000000000000000000000000001";
        let item = SavedItem {
            class_name: "Folder".to_string(),
            referent: "RBX00000000000000000000000000000000".to_string(),
            properties: vec![
                SavedProperty { name: "Name".to_string(),
                    value: SavedValue::String("Root".to_string()) },
                SavedProperty { name: "Int32".to_string(), value: SavedValue::Int32(-7) },
                SavedProperty { name: "Int64".to_string(),
                    value: SavedValue::Int64(9_000_000_000) },
                SavedProperty { name: "Float32".to_string(), value: SavedValue::Float32(1.25) },
                SavedProperty { name: "Float64".to_string(),
                    value: SavedValue::Float64(-2.5e-9) },
                SavedProperty { name: "UDim".to_string(), value: SavedValue::UDim(0.5, -3) },
                SavedProperty { name: "Vector".to_string(),
                    value: SavedValue::Vector2(1.5, -2.5) },
                SavedProperty { name: "Sequence".to_string(),
                    value: SavedValue::NumberSequence(vec![(0.0, 1.0, 0.0), (1.0, 0.5, 0.25)]) },
                SavedProperty { name: "Rectangle".to_string(),
                    value: SavedValue::Rect([1.0, 2.0, 3.0, 4.0]) },
                SavedProperty { name: "Bytes".to_string(),
                    value: SavedValue::BinaryString(vec![0, 1, 2, 250, 255]) },
                SavedProperty { name: "Shared".to_string(),
                    value: SavedValue::SharedString(b"shared bytes".to_vec()) },
                SavedProperty { name: "Source".to_string(),
                    value: SavedValue::ProtectedString("local x = 1\n-- <&>".to_string()) },
                SavedProperty { name: "Color".to_string(),
                    value: SavedValue::Color3uint8(0xFF00_FF80) },
                SavedProperty { name: "Asset".to_string(),
                    value: SavedValue::Content("rbxassetid://123".to_string()) },
                SavedProperty { name: "EmptyAsset".to_string(),
                    value: SavedValue::Content(String::new()) },
                SavedProperty { name: "Link".to_string(),
                    value: SavedValue::Ref(target.to_string()) },
            ],
            children: vec![SavedItem {
                class_name: "Folder".to_string(),
                referent: target.to_string(),
                properties: Vec::new(),
                children: Vec::new(),
            }],
        };
        let xml = write_document(&[item], true, &Limits::default()).expect("write");
        let document = test_xml::parse(&xml);
        let expected = &document.items[0];
        assert_eq!(expected.class, "Folder");
        assert_eq!(expected.referent, "RBX00000000000000000000000000000000");
        let property = |name: &str| expected.properties.iter()
            .find(|(key, _)| key == name).map(|(_, value)| value.clone()).expect(name);
        assert_eq!(property("Int32"), ParsedValue::Int(-7));
        assert_eq!(property("Int64"), ParsedValue::Int(9_000_000_000));
        assert_eq!(property("Float32"), ParsedValue::Float32(1.25));
        assert_eq!(property("Float64"), ParsedValue::Float64(-2.5e-9));
        assert_eq!(property("UDim"), ParsedValue::UDim(0.5, -3));
        assert_eq!(property("Vector"), ParsedValue::Vector2(1.5, -2.5));
        assert_eq!(property("Sequence"),
            ParsedValue::NumberSequence(vec![(0.0, 1.0, 0.0), (1.0, 0.5, 0.25)]));
        assert_eq!(property("Rectangle"), ParsedValue::Rect([1.0, 2.0, 3.0, 4.0]));
        assert_eq!(property("Bytes"), ParsedValue::BinaryString(vec![0, 1, 2, 250, 255]));
        assert_eq!(document.shared.values().next().map(|value| value.as_slice()),
            Some(b"shared bytes".as_slice()));
        assert_eq!(property("Source"),
            ParsedValue::ProtectedString("local x = 1\n-- <&>".to_string()));
        assert_eq!(property("Color"), ParsedValue::Color3uint8(0xFF00_FF80));
        assert_eq!(property("Asset"), ParsedValue::Content("rbxassetid://123".to_string()));
        assert_eq!(property("EmptyAsset"), ParsedValue::Content(String::new()));
        assert_eq!(property("Link"), ParsedValue::Ref(target.to_string()));
        assert_eq!(expected.children[0].referent, target);
    }
}
