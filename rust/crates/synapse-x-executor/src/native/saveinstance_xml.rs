//! Neutral save tree and RBXLX writer for the native saveinstance port.
//!
//! The guest walker and the virtual-tree tests both feed the same [`Source`]
//! interface; [`Collector`] turns it into [`SavedItem`]s and
//! [`write_document`] emits the RBXLX subset Roblox reads back.

use std::collections::{HashMap, HashSet};
use std::fmt;

pub(crate) const MAX_CLASS_NAME_BYTES: usize = 128;
pub(crate) const MAX_PROPERTY_NAME_BYTES: usize = 512;
pub(crate) const MAX_REFERENTS: usize = u32::MAX as usize;
pub(crate) const MAX_CHILDREN: usize = 1 << 20;

/// A refused save. Every variant is a closed failure: nothing is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SaveError {
    Depth,
    Nodes,
    Properties,
    Size,
    Timeout,
    Empty,
    Malformed(&'static str),
    Guest,
}

impl fmt::Display for SaveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Depth => f.write_str("saveinstance: instance tree is too deep"),
            Self::Nodes => f.write_str("saveinstance: instance tree is too large"),
            Self::Properties => f.write_str("saveinstance: instance has too many properties"),
            Self::Size => f.write_str("saveinstance: output is too large"),
            Self::Timeout => f.write_str("saveinstance: save timed out"),
            Self::Empty => f.write_str("saveinstance: no instances to save"),
            Self::Malformed(reason) => write!(f, "saveinstance: malformed save data ({reason})"),
            Self::Guest => f.write_str("saveinstance: guest call failed"),
        }
    }
}

/// Hard bounds applied while walking and writing.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Limits {
    pub max_depth: usize,
    pub max_nodes: usize,
    pub max_properties: usize,
    pub max_string_bytes: usize,
    pub max_xml_bytes: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_depth: 128,
            max_nodes: 250_000,
            max_properties: 4096,
            max_string_bytes: 64 * 1024 * 1024,
            max_xml_bytes: 256 * 1024 * 1024,
        }
    }
}

/// A value read from the guest or the virtual tree, before referents and
/// script-source rules are applied.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum RawValue {
    String(String),
    BinaryString(Vec<u8>),
    Bool(bool),
    Integer(i64),
    Float32(f32),
    Float64(f64),
    Vector2(f32, f32),
    Vector3([f32; 3]),
    CFrame([f32; 12]),
    Color3([f32; 3]),
    Color3uint8(u32),
    UDim(f32, i32),
    UDim2(f32, i32, f32, i32),
    NumberRange(f32, f32),
    NumberSequence(Vec<(f32, f32, f32)>),
    Rect([f32; 4]),
    BrickColor(i32),
    EnumItem { enum_type: String, item: String, value: i32 },
    Content(String),
    SharedString(Vec<u8>),
    Instance(u64),
}

impl RawValue {
    fn components_are_finite(&self) -> bool {
        match self {
            Self::Float32(value) => value.is_finite(),
            Self::Float64(value) => value.is_finite(),
            Self::Vector2(x, y) => x.is_finite() && y.is_finite(),
            Self::Vector3([x, y, z]) => x.is_finite() && y.is_finite() && z.is_finite(),
            Self::CFrame(parts) => parts.iter().all(|part| part.is_finite()),
            Self::Color3([r, g, b]) => r.is_finite() && g.is_finite() && b.is_finite(),
            Self::UDim(scale, _) => scale.is_finite(),
            Self::UDim2(xs, _, ys, _) => xs.is_finite() && ys.is_finite(),
            Self::NumberRange(min, max) => min.is_finite() && max.is_finite(),
            Self::NumberSequence(points) => points.iter()
                .all(|(time, value, envelope)| time.is_finite() && value.is_finite() && envelope.is_finite()),
            Self::Rect([min_x, min_y, max_x, max_y]) =>
                min_x.is_finite() && min_y.is_finite() && max_x.is_finite() && max_y.is_finite(),
            _ => true,
        }
    }
}

/// A value ready for the writer.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum SavedValue {
    String(String),
    BinaryString(Vec<u8>),
    Bool(bool),
    Int32(i32),
    Int64(i64),
    Float32(f32),
    Float64(f64),
    Vector2(f32, f32),
    Vector3([f32; 3]),
    CFrame([f32; 12]),
    Color3([f32; 3]),
    Color3uint8(u32),
    UDim(f32, i32),
    UDim2(f32, i32, f32, i32),
    NumberRange(f32, f32),
    NumberSequence(Vec<(f32, f32, f32)>),
    Rect([f32; 4]),
    BrickColor(i32),
    EnumItem { enum_type: String, item: String, value: i32 },
    Content(String),
    SharedString(Vec<u8>),
    Ref(String),
    ProtectedString(String),
}

/// One `<Type name="...">value</Type>` entry.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct SavedProperty {
    pub name: String,
    pub value: SavedValue,
}

/// One `<Item class="..." referent="RBX...">` element.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct SavedItem {
    pub class_name: String,
    pub referent: String,
    pub properties: Vec<SavedProperty>,
    pub children: Vec<SavedItem>,
}

/// What the collector can read one instance at a time.
///
/// `Guard` keeps the child list (and every value in it) alive while the
/// collector recurses; the virtual-tree source uses `()`.
pub(crate) trait Source {
    type Guard;
    fn class_name(&mut self, node: u64) -> Result<String, SaveError>;
    fn name(&mut self, node: u64) -> Result<String, SaveError>;
    fn property_names(&mut self, node: u64) -> Result<Vec<String>, SaveError>;
    fn property(&mut self, node: u64, name: &str) -> Result<Option<RawValue>, SaveError>;
    fn children(&mut self, node: u64) -> Result<(Vec<u64>, Self::Guard), SaveError>;
}

/// Behaviour switches shared by both sources.
#[derive(Debug, Clone, Default)]
pub(crate) struct WalkOptions {
    pub scripts_only: bool,
    pub save_scripts: bool,
    pub ignore_list: Vec<String>,
    pub decompile_ignore: Vec<String>,
    pub ignore_properties: Vec<String>,
    pub ignore_shared_strings: bool,
    pub ignore_not_archivable: bool,
}

/// True for classes whose `Source` is script source.
pub(crate) fn is_script_class(class_name: &str) -> bool {
    class_name == "LuaSourceContainer" || class_name.ends_with("Script")
}

fn validate_class_name(class_name: &str) -> Result<(), SaveError> {
    if class_name.is_empty() || class_name.len() > MAX_CLASS_NAME_BYTES {
        return Err(SaveError::Malformed("class name"));
    }
    if !class_name.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'_') {
        return Err(SaveError::Malformed("class name"));
    }
    Ok(())
}

fn item_has_script(item: &SavedItem) -> bool {
    is_script_class(&item.class_name) || item.children.iter().any(item_has_script)
}

fn prune_to_scripts(mut item: SavedItem) -> SavedItem {
    item.children = item.children.into_iter()
        .filter(item_has_script)
        .map(prune_to_scripts)
        .collect();
    item
}

/// Walks a [`Source`] into a bounded neutral tree.
pub(crate) struct Collector {
    limits: Limits,
    options: WalkOptions,
    referents: HashMap<u64, String>,
    next_referent: usize,
    nodes: usize,
}

impl Collector {
    pub(crate) fn new(limits: Limits, options: WalkOptions) -> Self {
        Self { limits, options, referents: HashMap::new(), next_referent: 0, nodes: 0 }
    }

    /// Collects `roots`; `include_root` false walks their children instead
    /// (the whole-game save never emits the DataModel itself).
    pub(crate) fn walk<S: Source>(&mut self, source: &mut S, roots: &[u64],
        include_root: bool) -> Result<Vec<SavedItem>, SaveError> {
        let mut items = Vec::new();
        for root in roots {
            if include_root {
                if let Some(item) = self.collect(source, *root, 0, true)? {
                    items.push(item);
                }
            } else {
                let (children, _guard) = source.children(*root)?;
                if children.len() > MAX_CHILDREN { return Err(SaveError::Nodes); }
                for child in children {
                    if let Some(item) = self.collect(source, child, 0, true)? {
                        items.push(item);
                    }
                }
            }
        }
        Ok(items)
    }

    fn referent_for(&mut self, identity: u64) -> Result<String, SaveError> {
        if let Some(referent) = self.referents.get(&identity) {
            return Ok(referent.clone());
        }
        if self.next_referent >= MAX_REFERENTS {
            return Err(SaveError::Nodes);
        }
        let referent = format!("RBX{:032X}", self.next_referent as u64);
        self.next_referent += 1;
        self.referents.insert(identity, referent.clone());
        Ok(referent)
    }

    fn convert(&mut self, class_name: &str, property: &str,
        raw: RawValue) -> Result<Option<SavedValue>, SaveError> {
        if !raw.components_are_finite() {
            return Ok(None);
        }
        if property == "Source" && is_script_class(class_name) {
            if !self.options.save_scripts
                || self.options.decompile_ignore.iter().any(|ignored| ignored == class_name) {
                return Ok(None);
            }
            return Ok(match raw {
                RawValue::String(text) => Some(SavedValue::ProtectedString(text)),
                _ => None,
            });
        }
        if self.options.ignore_shared_strings && matches!(raw, RawValue::SharedString(_)) {
            return Ok(None);
        }
        let value = match raw {
            RawValue::String(value) => SavedValue::String(value),
            RawValue::BinaryString(value) => SavedValue::BinaryString(value),
            RawValue::Bool(value) => SavedValue::Bool(value),
            RawValue::Integer(value) => {
                if i32::try_from(value).is_ok() {
                    SavedValue::Int32(value as i32)
                } else {
                    SavedValue::Int64(value)
                }
            }
            RawValue::Float32(value) => SavedValue::Float32(value),
            RawValue::Float64(value) => SavedValue::Float64(value),
            RawValue::Vector2(x, y) => SavedValue::Vector2(x, y),
            RawValue::Vector3(value) => SavedValue::Vector3(value),
            RawValue::CFrame(value) => SavedValue::CFrame(value),
            RawValue::Color3(value) => SavedValue::Color3(value),
            RawValue::Color3uint8(value) => SavedValue::Color3uint8(value),
            RawValue::UDim(scale, offset) => SavedValue::UDim(scale, offset),
            RawValue::UDim2(xs, xo, ys, yo) => SavedValue::UDim2(xs, xo, ys, yo),
            RawValue::NumberRange(min, max) => SavedValue::NumberRange(min, max),
            RawValue::NumberSequence(points) => SavedValue::NumberSequence(points),
            RawValue::Rect(value) => SavedValue::Rect(value),
            RawValue::BrickColor(value) => SavedValue::BrickColor(value),
            RawValue::EnumItem { enum_type, item, value } =>
                SavedValue::EnumItem { enum_type, item, value },
            RawValue::Content(value) => SavedValue::Content(value),
            RawValue::SharedString(value) => SavedValue::SharedString(value),
            RawValue::Instance(identity) => SavedValue::Ref(self.referent_for(identity)?),
        };
        Ok(Some(value))
    }

    fn collect<S: Source>(&mut self, source: &mut S, node: u64, depth: usize,
        include: bool) -> Result<Option<SavedItem>, SaveError> {
        if depth > self.limits.max_depth {
            return Err(SaveError::Depth);
        }
        self.nodes += 1;
        if self.nodes > self.limits.max_nodes {
            return Err(SaveError::Nodes);
        }
        let class_name = source.class_name(node)?;
        validate_class_name(&class_name)?;
        let name = source.name(node)?;
        if name.len() > self.limits.max_string_bytes {
            return Err(SaveError::Size);
        }
        if self.options.ignore_list.iter().any(|ignored| ignored == &class_name) {
            return Ok(None);
        }
        let referent = self.referent_for(node)?;
        let mut item = SavedItem {
            class_name: class_name.clone(),
            referent,
            properties: vec![SavedProperty {
                name: "Name".to_string(),
                value: SavedValue::String(name),
            }],
            children: Vec::new(),
        };
        if include {
            if !self.options.ignore_not_archivable {
                if let Some(RawValue::Bool(false)) = source.property(node, "Archivable")? {
                    return Ok(None);
                }
            }
            let names = source.property_names(node)?;
            if names.len() > self.limits.max_properties {
                return Err(SaveError::Properties);
            }
            for property in names {
                if matches!(property.as_str(), "Name" | "Parent" | "ClassName") {
                    continue;
                }
                if property.is_empty() || property.len() > MAX_PROPERTY_NAME_BYTES
                    || property.contains('\0') {
                    continue;
                }
                if self.options.ignore_properties.iter().any(|ignored| ignored == &property) {
                    continue;
                }
                let Some(raw) = source.property(node, &property)? else { continue; };
                let Some(value) = self.convert(&class_name, &property, raw)? else { continue; };
                item.properties.push(SavedProperty { name: property, value });
                if item.properties.len() > self.limits.max_properties {
                    return Err(SaveError::Properties);
                }
            }
        }
        let (children, _guard) = source.children(node)?;
        if children.len() > MAX_CHILDREN {
            return Err(SaveError::Nodes);
        }
        for child in children {
            if let Some(child) = self.collect(source, child, depth + 1, true)? {
                item.children.push(child);
            }
        }
        if self.options.scripts_only {
            if !item_has_script(&item) {
                return Ok(None);
            }
            return Ok(Some(prune_to_scripts(item)));
        }
        Ok(Some(item))
    }
}

/// Deterministic `RBX` + 32 uppercase hex referents, shared across one save.
#[derive(Default)]
struct SharedStrings {
    keys: HashMap<Vec<u8>, String>,
    values: Vec<(String, Vec<u8>)>,
    next: u64,
}

impl SharedStrings {
    fn key(&mut self, content: &[u8]) -> String {
        if let Some(key) = self.keys.get(content) {
            return key.clone();
        }
        let key = base64((1_000_000_000_000_000u64 + self.next).to_string().as_bytes());
        self.next += 1;
        self.keys.insert(content.to_vec(), key.clone());
        self.values.push((key.clone(), content.to_vec()));
        key
    }
}

struct Writer {
    text: String,
    limit: usize,
    string_limit: usize,
    referents: HashSet<String>,
    shared: SharedStrings,
}

impl Writer {
    fn push(&mut self, text: &str) -> Result<(), SaveError> {
        if self.text.len().saturating_add(text.len()) > self.limit {
            return Err(SaveError::Size);
        }
        self.text.push_str(text);
        Ok(())
    }

    fn attribute(&mut self, value: &str) -> Result<(), SaveError> {
        let mut escaped = String::with_capacity(value.len());
        for character in value.chars() {
            match character {
                '&' => escaped.push_str("&amp;"),
                '<' => escaped.push_str("&lt;"),
                '>' => escaped.push_str("&gt;"),
                '"' => escaped.push_str("&quot;"),
                '\'' => escaped.push_str("&apos;"),
                '\0' => {}
                '\t' | '\n' | '\r' => escaped.push(character),
                character if (character as u32) < 0x20 => {
                    escaped.push_str(&format!("&#{};", character as u32));
                }
                character => escaped.push(character),
            }
        }
        self.push(&escaped)
    }

    fn text(&mut self, value: &str) -> Result<(), SaveError> {
        if value.len() > self.string_limit {
            return Err(SaveError::Size);
        }
        let mut escaped = String::with_capacity(value.len());
        for character in value.chars() {
            match character {
                '&' => escaped.push_str("&amp;"),
                '<' => escaped.push_str("&lt;"),
                '>' => escaped.push_str("&gt;"),
                '\0' => {}
                '\t' | '\n' | '\r' => escaped.push(character),
                character if (character as u32) < 0x20 => {
                    escaped.push_str(&format!("&#{};", character as u32));
                }
                character => escaped.push(character),
            }
        }
        self.push(&escaped)
    }

    fn open(&mut self, tag: &str, name: &str) -> Result<(), SaveError> {
        self.push("<")?;
        self.push(tag)?;
        self.push(" name=\"")?;
        self.attribute(name)?;
        self.push("\">")
    }

    fn close(&mut self, tag: &str) -> Result<(), SaveError> {
        self.push("</")?;
        self.push(tag)?;
        self.push(">")
    }

    fn component(&mut self, name: &str, value: &str) -> Result<(), SaveError> {
        self.push("<")?;
        self.push(name)?;
        self.push(">")?;
        self.push(value)?;
        self.push("</")?;
        self.push(name)?;
        self.push(">")
    }

    fn text_element(&mut self, tag: &str, name: &str, value: &str) -> Result<(), SaveError> {
        self.open(tag, name)?;
        self.text(value)?;
        self.close(tag)
    }

    fn item(&mut self, item: &SavedItem) -> Result<(), SaveError> {
        validate_class_name(&item.class_name)?;
        self.push("<Item class=\"")?;
        self.attribute(&item.class_name)?;
        self.push("\" referent=\"")?;
        self.attribute(&item.referent)?;
        self.push("\">\n<Properties>\n")?;
        for property in &item.properties {
            self.property(property)?;
        }
        self.push("</Properties>\n")?;
        for child in &item.children {
            self.item(child)?;
        }
        self.push("</Item>\n")
    }

    fn property(&mut self, property: &SavedProperty) -> Result<(), SaveError> {
        if property.name.is_empty() || property.name.len() > MAX_PROPERTY_NAME_BYTES
            || property.name.contains('\0') {
            return Err(SaveError::Malformed("property name"));
        }
        let name = property.name.as_str();
        match &property.value {
            SavedValue::String(value) => self.text_element("string", name, value),
            SavedValue::BinaryString(value) => {
                let encoded = base64(value);
                self.text_element("BinaryString", name, &encoded)
            }
            SavedValue::Bool(value) =>
                self.text_element("bool", name, if *value { "true" } else { "false" }),
            SavedValue::Int32(value) => {
                let text = value.to_string();
                self.text_element("int", name, &text)
            }
            SavedValue::Int64(value) => {
                let text = value.to_string();
                self.text_element("int64", name, &text)
            }
            SavedValue::Float32(value) => {
                let text = format_f32(*value);
                self.text_element("float", name, &text)
            }
            SavedValue::Float64(value) => {
                let text = format_f64(*value);
                self.text_element("double", name, &text)
            }
            SavedValue::Vector2(x, y) => {
                self.open("Vector2", name)?;
                self.component("X", &format_f32(*x))?;
                self.component("Y", &format_f32(*y))?;
                self.close("Vector2")
            }
            SavedValue::Vector3([x, y, z]) => {
                self.open("Vector3", name)?;
                self.component("X", &format_f32(*x))?;
                self.component("Y", &format_f32(*y))?;
                self.component("Z", &format_f32(*z))?;
                self.close("Vector3")
            }
            SavedValue::CFrame(parts) => {
                self.open("CoordinateFrame", name)?;
                const KEYS: [&str; 12] = ["X", "Y", "Z", "R00", "R01", "R02",
                    "R10", "R11", "R12", "R20", "R21", "R22"];
                for (key, value) in KEYS.iter().zip(parts.iter()) {
                    self.component(key, &format_f32(*value))?;
                }
                self.close("CoordinateFrame")
            }
            SavedValue::Color3([r, g, b]) => {
                self.open("Color3", name)?;
                self.component("R", &format_f32(*r))?;
                self.component("G", &format_f32(*g))?;
                self.component("B", &format_f32(*b))?;
                self.close("Color3")
            }
            SavedValue::Color3uint8(value) => {
                let text = value.to_string();
                self.text_element("Color3uint8", name, &text)
            }
            SavedValue::UDim(scale, offset) => {
                self.open("UDim", name)?;
                self.component("S", &format_f32(*scale))?;
                self.component("O", &offset.to_string())?;
                self.close("UDim")
            }
            SavedValue::UDim2(xs, xo, ys, yo) => {
                self.open("UDim2", name)?;
                self.component("XS", &format_f32(*xs))?;
                self.component("XO", &xo.to_string())?;
                self.component("YS", &format_f32(*ys))?;
                self.component("YO", &yo.to_string())?;
                self.close("UDim2")
            }
            SavedValue::NumberRange(min, max) => {
                let text = format!("{} {}", format_f32(*min), format_f32(*max));
                self.text_element("NumberRange", name, &text)
            }
            SavedValue::NumberSequence(points) => {
                let mut text = String::new();
                for (time, value, envelope) in points {
                    text.push_str(&format_f32(*time));
                    text.push(' ');
                    text.push_str(&format_f32(*value));
                    text.push(' ');
                    text.push_str(&format_f32(*envelope));
                    text.push(' ');
                }
                self.text_element("NumberSequence", name, &text)
            }
            SavedValue::Rect([min_x, min_y, max_x, max_y]) => {
                self.open("Rect2D", name)?;
                self.push("<min><X>")?;
                self.push(&format_f32(*min_x))?;
                self.push("</X><Y>")?;
                self.push(&format_f32(*min_y))?;
                self.push("</Y></min><max><X>")?;
                self.push(&format_f32(*max_x))?;
                self.push("</X><Y>")?;
                self.push(&format_f32(*max_y))?;
                self.push("</Y></max>")?;
                self.close("Rect2D")
            }
            SavedValue::BrickColor(value) => {
                let text = value.to_string();
                self.text_element("BrickColor", name, &text)
            }
            SavedValue::EnumItem { enum_type, item, value } => {
                self.push("<token name=\"")?;
                self.attribute(name)?;
                self.push("\" enum=\"")?;
                let qualified = if enum_type.is_empty() {
                    item.clone()
                } else {
                    format!("{enum_type}.{item}")
                };
                self.attribute(&qualified)?;
                self.push("\">")?;
                self.push(&value.to_string())?;
                self.close("token")
            }
            SavedValue::Content(value) => {
                self.open("Content", name)?;
                if value.is_empty() {
                    self.push("<null></null>")?;
                } else {
                    self.push("<url>")?;
                    self.text(value)?;
                    self.push("</url>")?;
                }
                self.close("Content")
            }
            SavedValue::SharedString(value) => {
                let key = self.shared.key(value);
                self.text_element("SharedString", name, &key)
            }
            SavedValue::Ref(referent) => {
                if self.referents.contains(referent) {
                    self.text_element("Ref", name, referent)
                } else {
                    self.text_element("Ref", name, "null")
                }
            }
            SavedValue::ProtectedString(value) => {
                self.open("ProtectedString", name)?;
                let plain = !value.contains("]]>") && value.chars().all(xml_text_character);
                if plain {
                    self.push("<![CDATA[")?;
                    if self.text.len().saturating_add(value.len()) > self.limit {
                        return Err(SaveError::Size);
                    }
                    self.text.push_str(value);
                    self.push("]]>")?;
                } else {
                    self.text(value)?;
                }
                self.close("ProtectedString")
            }
        }
    }

    fn shared_section(&mut self) -> Result<(), SaveError> {
        if self.shared.values.is_empty() {
            return Ok(());
        }
        let values = self.shared.values.clone();
        self.push("<SharedStrings>\n")?;
        for (key, content) in values {
            self.push("<SharedString md5=\"")?;
            self.attribute(&key)?;
            self.push("\">")?;
            self.push(&base64(&content))?;
            self.push("</SharedString>\n")?;
        }
        self.push("</SharedStrings>\n")
    }
}

fn xml_text_character(character: char) -> bool {
    matches!(character, '\t' | '\n' | '\r')
        || (character as u32) >= 0x20 && character != '\u{FFFE}' && character != '\u{FFFF}'
}

fn format_f32(value: f32) -> String {
    if value.is_nan() {
        return "nan".to_string();
    }
    if value.is_infinite() {
        return if value < 0.0 { "-inf".to_string() } else { "inf".to_string() };
    }
    if value == 0.0 {
        return "0".to_string();
    }
    format!("{value}")
}

fn format_f64(value: f64) -> String {
    if value.is_nan() {
        return "nan".to_string();
    }
    if value.is_infinite() {
        return if value < 0.0 { "-inf".to_string() } else { "inf".to_string() };
    }
    if value == 0.0 {
        return "0".to_string();
    }
    format!("{value}")
}

const BASE64_ALPHABET: &[u8; 64] =
    b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub(crate) fn base64(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let a = chunk[0] as u32;
        let b = chunk.get(1).copied().unwrap_or(0) as u32;
        let c = chunk.get(2).copied().unwrap_or(0) as u32;
        let bits = (a << 16) | (b << 8) | c;
        out.push(BASE64_ALPHABET[((bits >> 18) & 0x3f) as usize] as char);
        out.push(BASE64_ALPHABET[((bits >> 12) & 0x3f) as usize] as char);
        out.push(if chunk.len() > 1 {
            BASE64_ALPHABET[((bits >> 6) & 0x3f) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            BASE64_ALPHABET[(bits & 0x3f) as usize] as char
        } else {
            '='
        });
    }
    out
}

fn collect_referents(item: &SavedItem, referents: &mut HashSet<String>) -> Result<(), SaveError> {
    if item.referent.len() != 35 || !item.referent.starts_with("RBX")
        || !item.referent[3..].bytes().all(|byte| byte.is_ascii_digit()
            || (b'A'..=b'F').contains(&byte)) {
        return Err(SaveError::Malformed("referent"));
    }
    if !referents.insert(item.referent.clone()) {
        return Err(SaveError::Malformed("duplicate referent"));
    }
    for child in &item.children {
        collect_referents(child, referents)?;
    }
    Ok(())
}

/// Serializes the neutral tree as RBXLX.
pub(crate) fn write_document(items: &[SavedItem], is_model: bool,
    limits: &Limits) -> Result<String, SaveError> {
    let mut referents = HashSet::new();
    for item in items {
        collect_referents(item, &mut referents)?;
    }
    let mut writer = Writer {
        text: String::new(),
        limit: limits.max_xml_bytes,
        string_limit: limits.max_string_bytes,
        referents,
        shared: SharedStrings::default(),
    };
    writer.push("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n")?;
    writer.push("<roblox xmlns:xmime=\"http://www.w3.org/2005/05/xmlmime\" \
        xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" \
        xsi:noNamespaceSchemaLocation=\"http://www.roblox.com/roblox.xsd\" version=\"4\">\n")?;
    writer.push("<External>null</External>\n<External>nil</External>\n")?;
    if is_model {
        writer.push("<Meta name=\"ExplicitAutoJoints\">true</Meta>\n")?;
    }
    for item in items {
        writer.item(item)?;
    }
    writer.shared_section()?;
    writer.push("</roblox>")?;
    Ok(writer.text)
}

#[cfg(test)]
pub(crate) mod test_xml {
    use std::collections::HashMap;

    /// Parsed RBXLX value, shaped like [`super::SavedValue`] except that
    /// shared strings stay as their key until resolved against the document.
    #[derive(Debug, Clone, PartialEq)]
    pub(crate) enum ParsedValue {
        String(String),
        BinaryString(Vec<u8>),
        Bool(bool),
        Int(i64),
        Float32(f32),
        Float64(f64),
        Vector2(f32, f32),
        Vector3([f32; 3]),
        CFrame([f32; 12]),
        Color3([f32; 3]),
        Color3uint8(u32),
        UDim(f32, i32),
        UDim2(f32, i32, f32, i32),
        NumberRange(f32, f32),
        NumberSequence(Vec<(f32, f32, f32)>),
        Rect([f32; 4]),
        BrickColor(i32),
        Enum { enum_type: String, item: String, value: i32 },
        Content(String),
        SharedString(String),
        Ref(String),
        ProtectedString(String),
    }

    #[derive(Debug, Clone, PartialEq)]
    pub(crate) struct ParsedItem {
        pub class: String,
        pub referent: String,
        pub properties: Vec<(String, ParsedValue)>,
        pub children: Vec<ParsedItem>,
    }

    #[derive(Debug, Clone, PartialEq)]
    pub(crate) struct ParsedDocument {
        pub items: Vec<ParsedItem>,
        pub shared: HashMap<String, Vec<u8>>,
    }

    #[derive(Debug)]
    struct Element {
        name: String,
        attributes: Vec<(String, String)>,
        children: Vec<Node>,
    }

    #[derive(Debug)]
    enum Node {
        Element(Element),
        Text(String),
    }

    impl Element {
        fn attribute(&self, name: &str) -> Option<&str> {
            self.attributes.iter()
                .find(|(key, _)| key == name)
                .map(|(_, value)| value.as_str())
        }

        fn elements(&self) -> impl Iterator<Item = &Element> {
            self.children.iter().filter_map(|child| match child {
                Node::Element(element) => Some(element),
                Node::Text(_) => None,
            })
        }

        fn text(&self) -> String {
            let mut out = String::new();
            for child in &self.children {
                if let Node::Text(text) = child {
                    out.push_str(text);
                }
            }
            out
        }

        fn element(&self, name: &str) -> Option<&Element> {
            self.elements().find(|element| element.name == name)
        }

        fn number_f32(&self, name: &str) -> f32 {
            self.element(name).map(|element| element.text())
                .and_then(|text| text.trim().parse().ok())
                .unwrap_or(0.0)
        }

        fn number_i32(&self, name: &str) -> i32 {
            self.element(name).map(|element| element.text())
                .and_then(|text| text.trim().parse().ok())
                .unwrap_or(0)
        }
    }

    struct Reader<'a> {
        text: &'a str,
        bytes: &'a [u8],
        pos: usize,
    }

    impl<'a> Reader<'a> {
        fn new(text: &'a str) -> Self {
            Self { text, bytes: text.as_bytes(), pos: 0 }
        }

        fn starts(&self, wanted: &str) -> bool {
            self.bytes[self.pos..].starts_with(wanted.as_bytes())
        }

        fn skip_ws(&mut self) {
            while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_whitespace() {
                self.pos += 1;
            }
        }

        fn expect(&mut self, wanted: &str) {
            assert!(self.starts(wanted), "expected {wanted:?} at {}", self.pos);
            self.pos += wanted.len();
        }

        fn take_until(&mut self, wanted: &str) -> &'a str {
            let start = self.pos;
            let rest = &self.text[start..];
            let offset = rest.find(wanted).unwrap_or(rest.len());
            self.pos = start + offset;
            &self.text[start..self.pos]
        }

        fn name(&mut self) -> &'a str {
            let start = self.pos;
            while self.pos < self.bytes.len()
                && !self.bytes[self.pos].is_ascii_whitespace()
                && !matches!(self.bytes[self.pos], b'>' | b'/' | b'=')
            {
                self.pos += 1;
            }
            &self.text[start..self.pos]
        }

        fn element(&mut self) -> Element {
            self.skip_ws();
            if self.starts("<?") {
                self.take_until("?>");
                self.pos += 2;
                return self.element();
            }
            if self.starts("<!--") {
                self.take_until("-->");
                self.pos += 3;
                return self.element();
            }
            self.expect("<");
            let name = self.name().to_string();
            let mut attributes = Vec::new();
            loop {
                self.skip_ws();
                if self.starts("/>") {
                    self.pos += 2;
                    return Element { name, attributes, children: Vec::new() };
                }
                if self.starts(">") {
                    self.pos += 1;
                    break;
                }
                let key = self.name().to_string();
                self.skip_ws();
                self.expect("=");
                self.skip_ws();
                let quote = self.text[self.pos..].chars().next().expect("quote");
                assert!(quote == '"' || quote == '\'');
                self.pos += 1;
                let value = self.take_until(&quote.to_string());
                self.pos += 1;
                attributes.push((key, decode_entities(value)));
            }
            let mut children = Vec::new();
            loop {
                if self.starts("</") {
                    self.pos += 2;
                    let closing = self.name().to_string();
                    assert_eq!(closing, name);
                    self.expect(">");
                    break;
                }
                if self.starts("<![CDATA[") {
                    self.pos += 9;
                    let text = self.take_until("]]>");
                    self.pos += 3;
                    children.push(Node::Text(text.to_string()));
                } else if self.starts("<!--") {
                    self.take_until("-->");
                    self.pos += 3;
                } else if self.starts("<") {
                    children.push(Node::Element(self.element()));
                } else {
                    let text = self.take_until("<");
                    children.push(Node::Text(decode_entities(text)));
                }
            }
            Element { name, attributes, children }
        }
    }

    fn decode_entities(text: &str) -> String {
        let mut out = String::with_capacity(text.len());
        let mut rest = text;
        while let Some(index) = rest.find('&') {
            out.push_str(&rest[..index]);
            rest = &rest[index..];
            let Some(end) = rest.find(';') else { break };
            let entity = &rest[1..end];
            let decoded = match entity {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                other => other.strip_prefix('#').and_then(|number| {
                    let number = number.strip_prefix(['x', 'X']).map_or_else(
                        || number.parse::<u32>().ok(),
                        |hex| u32::from_str_radix(hex, 16).ok(),
                    )?;
                    char::from_u32(number)
                }),
            };
            match decoded {
                Some(character) => out.push(character),
                None => out.push_str(&rest[..=end]),
            }
            rest = &rest[end + 1..];
        }
        out.push_str(rest);
        out
    }

    fn base64_decode(text: &str) -> Vec<u8> {
        let mut out = Vec::new();
        let mut accumulator = 0u32;
        let mut bits = 0u32;
        for byte in text.bytes() {
            let value = match byte {
                b'A'..=b'Z' => byte - b'A',
                b'a'..=b'z' => byte - b'a' + 26,
                b'0'..=b'9' => byte - b'0' + 52,
                b'+' => 62,
                b'/' => 63,
                b'=' | b'\n' | b'\r' | b' ' | b'\t' => continue,
                _ => panic!("invalid base64 byte {byte}"),
            } as u32;
            accumulator = (accumulator << 6) | value;
            bits += 6;
            if bits >= 8 {
                bits -= 8;
                out.push((accumulator >> bits) as u8);
            }
        }
        out
    }

    fn parse_value(element: &Element) -> ParsedValue {
        match element.name.as_str() {
            "string" => ParsedValue::String(element.text()),
            "BinaryString" => ParsedValue::BinaryString(base64_decode(&element.text())),
            "bool" => ParsedValue::Bool(element.text().trim() == "true"),
            "int" | "int64" => ParsedValue::Int(element.text().trim().parse().expect("int")),
            "float" => ParsedValue::Float32(element.text().trim().parse().expect("float")),
            "double" => ParsedValue::Float64(element.text().trim().parse().expect("double")),
            "Vector2" => ParsedValue::Vector2(element.number_f32("X"), element.number_f32("Y")),
            "Vector3" => ParsedValue::Vector3([
                element.number_f32("X"), element.number_f32("Y"), element.number_f32("Z"),
            ]),
            "CoordinateFrame" => {
                let mut parts = [0.0f32; 12];
                const KEYS: [&str; 12] = ["X", "Y", "Z", "R00", "R01", "R02",
                    "R10", "R11", "R12", "R20", "R21", "R22"];
                for (slot, key) in parts.iter_mut().zip(KEYS) {
                    *slot = element.number_f32(key);
                }
                ParsedValue::CFrame(parts)
            }
            "Color3" => ParsedValue::Color3([
                element.number_f32("R"), element.number_f32("G"), element.number_f32("B"),
            ]),
            "Color3uint8" => ParsedValue::Color3uint8(element.text().trim().parse().expect("color")),
            "UDim" => ParsedValue::UDim(element.number_f32("S"), element.number_i32("O")),
            "UDim2" => ParsedValue::UDim2(
                element.number_f32("XS"), element.number_i32("XO"),
                element.number_f32("YS"), element.number_i32("YO"),
            ),
            "NumberRange" => {
                let numbers: Vec<f32> = element.text().split_whitespace()
                    .map(|number| number.parse().expect("number range")).collect();
                assert_eq!(numbers.len(), 2);
                ParsedValue::NumberRange(numbers[0], numbers[1])
            }
            "NumberSequence" => {
                let numbers: Vec<f32> = element.text().split_whitespace()
                    .map(|number| number.parse().expect("number sequence")).collect();
                assert_eq!(numbers.len() % 3, 0);
                ParsedValue::NumberSequence(numbers.chunks(3)
                    .map(|chunk| (chunk[0], chunk[1], chunk[2])).collect())
            }
            "Rect2D" => {
                let min = element.element("min").expect("rect min");
                let max = element.element("max").expect("rect max");
                ParsedValue::Rect([
                    min.number_f32("X"), min.number_f32("Y"),
                    max.number_f32("X"), max.number_f32("Y"),
                ])
            }
            "BrickColor" => ParsedValue::BrickColor(element.text().trim().parse().expect("brick")),
            "token" => {
                let qualified = element.attribute("enum").unwrap_or("");
                let (enum_type, item) = qualified.split_once('.').unwrap_or(("", qualified));
                ParsedValue::Enum {
                    enum_type: enum_type.to_string(),
                    item: item.to_string(),
                    value: element.text().trim().parse().expect("token"),
                }
            }
            "Content" => {
                if let Some(url) = element.element("url").or_else(|| element.element("uri")) {
                    ParsedValue::Content(url.text())
                } else {
                    ParsedValue::Content(String::new())
                }
            }
            "SharedString" => ParsedValue::SharedString(element.text()),
            "Ref" => ParsedValue::Ref(element.text()),
            "ProtectedString" => ParsedValue::ProtectedString(element.text()),
            other => panic!("unexpected RBXLX tag {other}"),
        }
    }

    fn parse_item(element: &Element) -> ParsedItem {
        let mut properties = Vec::new();
        let mut children = Vec::new();
        for child in element.elements() {
            match child.name.as_str() {
                "Properties" => {
                    for property in child.elements() {
                        let name = property.attribute("name").expect("property name").to_string();
                        properties.push((name, parse_value(property)));
                    }
                }
                "Item" => children.push(parse_item(child)),
                other => panic!("unexpected Item child {other}"),
            }
        }
        ParsedItem {
            class: element.attribute("class").expect("class").to_string(),
            referent: element.attribute("referent").expect("referent").to_string(),
            properties,
            children,
        }
    }

    pub(crate) fn parse(text: &str) -> ParsedDocument {
        let root = Reader::new(text).element();
        assert_eq!(root.name, "roblox");
        let mut items = Vec::new();
        let mut shared = HashMap::new();
        for element in root.elements() {
            match element.name.as_str() {
                "Item" => items.push(parse_item(element)),
                "SharedStrings" => {
                    for entry in element.elements() {
                        assert_eq!(entry.name, "SharedString");
                        let key = entry.attribute("md5").expect("shared key").to_string();
                        shared.insert(key, base64_decode(&entry.text()));
                    }
                }
                "External" | "Meta" => {}
                other => panic!("unexpected roblox child {other}"),
            }
        }
        ParsedDocument { items, shared }
    }
}
