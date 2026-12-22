//! Reflection variant model and CLVM value conversion.
//!
//! Roblox reflection passes typed variants around (Vector3, Color3, CFrame,
//! UDim2, EnumItem, ...). CLVM only has nil/bool/number/vector/string/table/
//! function/buffer/thread/userdata, so this module is the single conversion
//! point between the two worlds. Composite types travel as tagged tables and
//! Object variants travel through a caller supplied Instance codec.

use clvm_core::{format_number, GcRef, VMState, Value, Vec3};

use crate::instance::Instance;
use crate::pinned::structs;

/// Tagged union discriminator for [`ReflectionVariant`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum VariantKind {
    /// No value.
    #[default]
    Nil,
    /// Boolean.
    Boolean,
    /// Integer.
    Integer,
    /// Floating point number.
    Number,
    /// String.
    String,
    /// Two component vector.
    Vector2,
    /// Three component vector.
    Vector3,
    /// RGB colour.
    Color3,
    /// Coordinate frame (3x3 rotation plus position).
    CoordinateFrame,
    /// 2D UI dimension (scale plus offset on two axes).
    UDim2,
    /// Minimum/maximum pair.
    NumberRange,
    /// Enum type and item.
    EnumItem,
    /// Brick colour id and optional name.
    BrickColor,
    /// Instance object.
    Object,
}

/// Human readable variant kind name, mirroring `variantKindName`.
pub fn variant_kind_name(kind: VariantKind) -> &'static str {
    match kind {
        VariantKind::Nil => "Nil",
        VariantKind::Boolean => "Boolean",
        VariantKind::Integer => "Integer",
        VariantKind::Number => "Number",
        VariantKind::String => "String",
        VariantKind::Vector2 => "Vector2",
        VariantKind::Vector3 => "Vector3",
        VariantKind::Color3 => "Color3",
        VariantKind::CoordinateFrame => "CFrame",
        VariantKind::UDim2 => "UDim2",
        VariantKind::NumberRange => "NumberRange",
        VariantKind::EnumItem => "EnumItem",
        VariantKind::BrickColor => "BrickColor",
        VariantKind::Object => "Object",
    }
}

/// One reflected value.
#[derive(Clone)]
pub struct ReflectionVariant {
    /// Active variant kind.
    pub kind: VariantKind,
    /// Boolean payload.
    pub bool_value: bool,
    /// Integer payload.
    pub int_value: i64,
    /// Number payload.
    pub number_value: f64,
    /// String payload.
    pub string_value: String,
    /// Vector2 payload.
    pub vector2: structs::Vector2,
    /// Vector3 payload.
    pub vector3: structs::Vector3,
    /// Color3 payload.
    pub color3: structs::Color3,
    /// CFrame payload.
    pub cframe: structs::CoordinateFrame,
    /// UDim2 payload.
    pub udim2: structs::UDim2,
    /// NumberRange payload.
    pub number_range: structs::NumberRange,
    /// Enum type name.
    pub enum_type_name: String,
    /// Enum item name.
    pub enum_item_name: String,
    /// Enum item value.
    pub enum_value: i32,
    /// BrickColor number.
    pub brick_color_id: i32,
    /// BrickColor name.
    pub brick_color_name: String,
    /// Object payload.
    pub object: Option<Instance>,
}

impl std::fmt::Debug for ReflectionVariant {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut out = f.debug_struct("ReflectionVariant");
        out.field("kind", &self.kind);
        match self.kind {
            VariantKind::Boolean => {
                out.field("value", &self.bool_value);
            }
            VariantKind::Integer => {
                out.field("value", &self.int_value);
            }
            VariantKind::Number => {
                out.field("value", &self.number_value);
            }
            VariantKind::String => {
                out.field("value", &self.string_value);
            }
            VariantKind::Vector2 => {
                let value = self.vector2;
                out.field("value", &(value.x, value.y));
            }
            VariantKind::Vector3 => {
                let value = self.vector3;
                out.field("value", &(value.x, value.y, value.z));
            }
            VariantKind::Color3 => {
                let value = self.color3;
                out.field("value", &(value.r, value.g, value.b));
            }
            VariantKind::CoordinateFrame => {
                let position = self.cframe.position;
                out.field("position", &(position.x, position.y, position.z));
            }
            VariantKind::UDim2 => {
                let value = self.udim2;
                out.field(
                    "value",
                    &(
                        value.first.scale,
                        value.first.offset,
                        value.second.scale,
                        value.second.offset,
                    ),
                );
            }
            VariantKind::NumberRange => {
                let value = self.number_range;
                out.field("value", &(value.component[0], value.component[1]));
            }
            VariantKind::EnumItem => {
                out.field("enum_type", &self.enum_type_name)
                    .field("item", &self.enum_item_name)
                    .field("value", &self.enum_value);
            }
            VariantKind::BrickColor => {
                out.field("id", &self.brick_color_id)
                    .field("name", &self.brick_color_name);
            }
            VariantKind::Object => {
                out.field("object", &self.object);
            }
            VariantKind::Nil => {}
        }
        out.finish()
    }
}

impl Default for ReflectionVariant {
    fn default() -> Self {
        Self {
            kind: VariantKind::Nil,
            bool_value: false,
            int_value: 0,
            number_value: 0.0,
            string_value: String::new(),
            vector2: structs::Vector2 { x: 0.0, y: 0.0 },
            vector3: structs::Vector3 {
                x: 0.0,
                y: 0.0,
                z: 0.0,
            },
            color3: structs::Color3 {
                r: 0.0,
                g: 0.0,
                b: 0.0,
            },
            cframe: structs::CoordinateFrame {
                rotation: [0.0; 9],
                position: structs::Vector3 {
                    x: 0.0,
                    y: 0.0,
                    z: 0.0,
                },
            },
            udim2: structs::UDim2 {
                first: structs::UDim {
                    scale: 0.0,
                    offset: 0,
                },
                second: structs::UDim {
                    scale: 0.0,
                    offset: 0,
                },
            },
            number_range: structs::NumberRange {
                component: [0.0; 2],
            },
            enum_type_name: String::new(),
            enum_item_name: String::new(),
            enum_value: 0,
            brick_color_id: 0,
            brick_color_name: String::new(),
            object: None,
        }
    }
}

impl ReflectionVariant {
    /// Nil variant.
    pub fn make_nil() -> Self {
        Self::default()
    }

    /// Boolean variant.
    pub fn make_bool(value: bool) -> Self {
        Self {
            kind: VariantKind::Boolean,
            bool_value: value,
            ..Self::default()
        }
    }

    /// Integer variant.
    pub fn make_integer(value: i64) -> Self {
        Self {
            kind: VariantKind::Integer,
            int_value: value,
            ..Self::default()
        }
    }

    /// Number variant.
    pub fn make_number(value: f64) -> Self {
        Self {
            kind: VariantKind::Number,
            number_value: value,
            ..Self::default()
        }
    }

    /// String variant.
    pub fn make_string(value: impl Into<String>) -> Self {
        Self {
            kind: VariantKind::String,
            string_value: value.into(),
            ..Self::default()
        }
    }

    /// Vector2 variant.
    pub fn make_vector2(x: f32, y: f32) -> Self {
        Self {
            kind: VariantKind::Vector2,
            vector2: structs::Vector2 { x, y },
            ..Self::default()
        }
    }

    /// Vector3 variant.
    pub fn make_vector3(x: f32, y: f32, z: f32) -> Self {
        Self {
            kind: VariantKind::Vector3,
            vector3: structs::Vector3 { x, y, z },
            ..Self::default()
        }
    }

    /// Color3 variant.
    pub fn make_color3(r: f32, g: f32, b: f32) -> Self {
        Self {
            kind: VariantKind::Color3,
            color3: structs::Color3 { r, g, b },
            ..Self::default()
        }
    }

    /// Identity-rotation CFrame at `(x, y, z)`.
    pub fn make_identity_coordinate_frame(x: f32, y: f32, z: f32) -> Self {
        let mut rotation = [0.0f32; 9];
        rotation[0] = 1.0;
        rotation[4] = 1.0;
        rotation[8] = 1.0;
        Self::make_coordinate_frame(&structs::CoordinateFrame {
            rotation,
            position: structs::Vector3 { x, y, z },
        })
    }

    /// CFrame variant from a pinned struct.
    pub fn make_coordinate_frame(value: &structs::CoordinateFrame) -> Self {
        Self {
            kind: VariantKind::CoordinateFrame,
            cframe: *value,
            ..Self::default()
        }
    }

    /// UDim2 variant.
    pub fn make_udim2(scale_x: f32, offset_x: i32, scale_y: f32, offset_y: i32) -> Self {
        Self {
            kind: VariantKind::UDim2,
            udim2: structs::UDim2 {
                first: structs::UDim {
                    scale: scale_x,
                    offset: offset_x,
                },
                second: structs::UDim {
                    scale: scale_y,
                    offset: offset_y,
                },
            },
            ..Self::default()
        }
    }

    /// NumberRange variant.
    pub fn make_number_range(min_value: f32, max_value: f32) -> Self {
        Self {
            kind: VariantKind::NumberRange,
            number_range: structs::NumberRange {
                component: [min_value, max_value],
            },
            ..Self::default()
        }
    }

    /// EnumItem variant.
    pub fn make_enum_item(
        enum_type: impl Into<String>,
        item_name: impl Into<String>,
        value: i32,
    ) -> Self {
        Self {
            kind: VariantKind::EnumItem,
            enum_type_name: enum_type.into(),
            enum_item_name: item_name.into(),
            enum_value: value,
            ..Self::default()
        }
    }

    /// BrickColor variant.
    pub fn make_brick_color(id: i32, name: impl Into<String>) -> Self {
        Self {
            kind: VariantKind::BrickColor,
            brick_color_id: id,
            brick_color_name: name.into(),
            ..Self::default()
        }
    }

    /// Object variant.
    pub fn make_object(instance: Instance) -> Self {
        Self {
            kind: VariantKind::Object,
            object: Some(instance),
            ..Self::default()
        }
    }

    /// True for the nil variant.
    pub fn is_nil(&self) -> bool {
        self.kind == VariantKind::Nil
    }
}

/// Instance to CLVM value.
pub type VariantEncode<'a> = &'a dyn Fn(&mut VMState, &Instance) -> Value;
/// CLVM value to Instance.
pub type VariantDecode<'a> = &'a dyn Fn(&VMState, Value) -> Option<Instance>;

/// Encode/decode functions for Object variants.
#[derive(Clone, Copy, Default)]
pub struct VariantObjectCodec<'a> {
    /// Instance to CLVM value.
    pub encode: Option<VariantEncode<'a>>,
    /// CLVM value to Instance.
    pub decode: Option<VariantDecode<'a>>,
}

fn set_field(state: &mut VMState, table: GcRef, key: &str, value: Value) {
    let interned = state.intern_str(key);
    if let Some(t) = state.table_mut(table) {
        t.raw_set(Value::String(interned), value);
    }
    state.write_barrier(table, interned);
    state.write_barrier_val(table, value);
}

fn set_string(state: &mut VMState, table: GcRef, key: &str, value: &str) {
    let interned = state.intern_str(value);
    set_field(state, table, key, Value::String(interned));
}

fn set_number(state: &mut VMState, table: GcRef, key: &str, value: f64) {
    set_field(state, table, key, Value::Number(value));
}

fn new_tagged_table(state: &mut VMState, tag: &str, reserve: usize) -> GcRef {
    let table = state.new_table(0, reserve);
    let interned = state.intern_str(tag);
    set_field(state, table, "__type", Value::String(interned));
    table
}

fn raw_field(state: &mut VMState, table: GcRef, key: &str) -> Value {
    let interned = state.intern_str(key);
    state.table_get(table, Value::String(interned))
}

fn raw_field_any(state: &mut VMState, table: GcRef, keys: &[&str]) -> Value {
    for key in keys {
        let value = raw_field(state, table, key);
        if !value.is_nil() {
            return value;
        }
    }
    Value::Nil
}

fn number_from_value(state: &VMState, value: Value) -> Option<f64> {
    match value {
        Value::Number(n) => Some(n),
        Value::String(s) => state.string_bytes(s).and_then(clvm_vm::vm::parse_number),
        _ => None,
    }
}

fn float_field(state: &mut VMState, table: GcRef, keys: &[&str], fallback: f32) -> f32 {
    let raw = raw_field_any(state, table, keys);
    match number_from_value(state, raw) {
        Some(value) => value as f32,
        None => fallback,
    }
}

fn int_field(state: &mut VMState, table: GcRef, keys: &[&str], fallback: i32) -> i32 {
    let raw = raw_field_any(state, table, keys);
    let Some(value) = number_from_value(state, raw) else {
        return fallback;
    };
    if value > i32::MAX as f64 {
        return i32::MAX;
    }
    if value < i32::MIN as f64 {
        return i32::MIN;
    }
    value.round() as i32
}

fn string_field(state: &mut VMState, table: GcRef, keys: &[&str]) -> String {
    let value = raw_field_any(state, table, keys);
    match value {
        Value::String(s) => state
            .string_bytes(s)
            .map(|b| String::from_utf8_lossy(b).into_owned())
            .unwrap_or_default(),
        _ => String::new(),
    }
}

fn field_table(state: &mut VMState, table: GcRef, key: &str) -> Option<GcRef> {
    match raw_field(state, table, key) {
        Value::Table(t) => Some(t),
        _ => None,
    }
}

fn decode_tagged_table(state: &mut VMState, table: GcRef, tag: &str) -> ReflectionVariant {
    match tag {
        "Vector2" => ReflectionVariant::make_vector2(
            float_field(state, table, &["X", "x"], 0.0),
            float_field(state, table, &["Y", "y"], 0.0),
        ),
        "Vector3" => ReflectionVariant::make_vector3(
            float_field(state, table, &["X", "x"], 0.0),
            float_field(state, table, &["Y", "y"], 0.0),
            float_field(state, table, &["Z", "z"], 0.0),
        ),
        "Color3" => ReflectionVariant::make_color3(
            float_field(state, table, &["R", "r"], 0.0),
            float_field(state, table, &["G", "g"], 0.0),
            float_field(state, table, &["B", "b"], 0.0),
        ),
        "CFrame" => {
            let rotation = [
                float_field(state, table, &["R00"], 1.0),
                float_field(state, table, &["R01"], 0.0),
                float_field(state, table, &["R02"], 0.0),
                float_field(state, table, &["R10"], 0.0),
                float_field(state, table, &["R11"], 1.0),
                float_field(state, table, &["R12"], 0.0),
                float_field(state, table, &["R20"], 0.0),
                float_field(state, table, &["R21"], 0.0),
                float_field(state, table, &["R22"], 1.0),
            ];
            let position = match raw_field_any(state, table, &["Position", "position", "p"]) {
                Value::Vector(v) => structs::Vector3 {
                    x: v.x,
                    y: v.y,
                    z: v.z,
                },
                _ => structs::Vector3 {
                    x: float_field(state, table, &["X", "x"], 0.0),
                    y: float_field(state, table, &["Y", "y"], 0.0),
                    z: float_field(state, table, &["Z", "z"], 0.0),
                },
            };
            ReflectionVariant::make_coordinate_frame(&structs::CoordinateFrame {
                rotation,
                position,
            })
        }
        "UDim2" => {
            let mut scale_x = float_field(state, table, &["ScaleX"], 0.0);
            let mut offset_x = int_field(state, table, &["OffsetX"], 0);
            let mut scale_y = float_field(state, table, &["ScaleY"], 0.0);
            let mut offset_y = int_field(state, table, &["OffsetY"], 0);
            if let Some(x) = field_table(state, table, "X") {
                scale_x = float_field(state, x, &["Scale", "scale"], scale_x);
                offset_x = int_field(state, x, &["Offset", "offset"], offset_x);
            }
            if let Some(y) = field_table(state, table, "Y") {
                scale_y = float_field(state, y, &["Scale", "scale"], scale_y);
                offset_y = int_field(state, y, &["Offset", "offset"], offset_y);
            }
            ReflectionVariant::make_udim2(scale_x, offset_x, scale_y, offset_y)
        }
        "NumberRange" => ReflectionVariant::make_number_range(
            float_field(state, table, &["Min", "min"], 0.0),
            float_field(state, table, &["Max", "max"], 1.0),
        ),
        "EnumItem" => {
            let enum_type = raw_field_any(state, table, &["EnumType", "enumType"]);
            let type_name = match enum_type {
                Value::String(s) => state
                    .string_bytes(s)
                    .map(|b| String::from_utf8_lossy(b).into_owned())
                    .unwrap_or_default(),
                Value::Number(n) => format_number(n),
                _ => String::new(),
            };
            let item_name = string_field(state, table, &["Name", "name"]);
            let enum_value = int_field(state, table, &["Value", "value"], 0);
            ReflectionVariant::make_enum_item(type_name, item_name, enum_value)
        }
        "BrickColor" => ReflectionVariant::make_brick_color(
            int_field(state, table, &["Number", "number", "Value"], 0),
            string_field(state, table, &["Name", "name"]),
        ),
        _ => ReflectionVariant::make_nil(),
    }
}

/// Convert a variant into a CLVM value.
///
/// Composite variants become tables with a `__type` marker; Vector3 uses the
/// native CLVM vector. Object variants go through `codec`.
pub fn variant_to_clvm(
    state: &mut VMState,
    variant: &ReflectionVariant,
    codec: VariantObjectCodec<'_>,
) -> Value {
    match variant.kind {
        VariantKind::Nil => Value::Nil,
        VariantKind::Boolean => Value::Boolean(variant.bool_value),
        VariantKind::Integer => Value::Number(variant.int_value as f64),
        VariantKind::Number => Value::Number(variant.number_value),
        VariantKind::String => Value::String(state.intern_string(variant.string_value.as_bytes())),
        VariantKind::Vector2 => {
            let table = new_tagged_table(state, "Vector2", 8);
            set_number(state, table, "X", variant.vector2.x as f64);
            set_number(state, table, "x", variant.vector2.x as f64);
            set_number(state, table, "Y", variant.vector2.y as f64);
            set_number(state, table, "y", variant.vector2.y as f64);
            Value::Table(table)
        }
        VariantKind::Vector3 => Value::Vector(Vec3::new(
            variant.vector3.x,
            variant.vector3.y,
            variant.vector3.z,
        )),
        VariantKind::Color3 => {
            let table = new_tagged_table(state, "Color3", 8);
            set_number(state, table, "R", variant.color3.r as f64);
            set_number(state, table, "r", variant.color3.r as f64);
            set_number(state, table, "G", variant.color3.g as f64);
            set_number(state, table, "g", variant.color3.g as f64);
            set_number(state, table, "B", variant.color3.b as f64);
            set_number(state, table, "b", variant.color3.b as f64);
            Value::Table(table)
        }
        VariantKind::CoordinateFrame => {
            let table = new_tagged_table(state, "CFrame", 20);
            let position = variant.cframe.position;
            let rotation = variant.cframe.rotation;
            set_number(state, table, "X", position.x as f64);
            set_number(state, table, "Y", position.y as f64);
            set_number(state, table, "Z", position.z as f64);
            set_field(
                state,
                table,
                "Position",
                Value::Vector(Vec3::new(position.x, position.y, position.z)),
            );
            const ROTATION_KEYS: [&str; 9] = [
                "R00", "R01", "R02", "R10", "R11", "R12", "R20", "R21", "R22",
            ];
            for (index, key) in ROTATION_KEYS.iter().enumerate() {
                set_number(state, table, key, rotation[index] as f64);
            }
            Value::Table(table)
        }
        VariantKind::UDim2 => {
            let table = new_tagged_table(state, "UDim2", 12);
            let x = new_tagged_table(state, "UDim", 4);
            set_number(state, x, "Scale", variant.udim2.first.scale as f64);
            set_number(state, x, "Offset", variant.udim2.first.offset as f64);
            let y = new_tagged_table(state, "UDim", 4);
            set_number(state, y, "Scale", variant.udim2.second.scale as f64);
            set_number(state, y, "Offset", variant.udim2.second.offset as f64);
            set_field(state, table, "X", Value::Table(x));
            set_field(state, table, "Y", Value::Table(y));
            set_number(state, table, "ScaleX", variant.udim2.first.scale as f64);
            set_number(state, table, "OffsetX", variant.udim2.first.offset as f64);
            set_number(state, table, "ScaleY", variant.udim2.second.scale as f64);
            set_number(state, table, "OffsetY", variant.udim2.second.offset as f64);
            Value::Table(table)
        }
        VariantKind::NumberRange => {
            let table = new_tagged_table(state, "NumberRange", 6);
            set_number(
                state,
                table,
                "Min",
                variant.number_range.component[0] as f64,
            );
            set_number(
                state,
                table,
                "Max",
                variant.number_range.component[1] as f64,
            );
            Value::Table(table)
        }
        VariantKind::EnumItem => {
            let table = new_tagged_table(state, "EnumItem", 8);
            if !variant.enum_type_name.is_empty() {
                let name = variant.enum_type_name.clone();
                set_string(state, table, "EnumType", &name);
            } else {
                set_number(state, table, "EnumType", 0.0);
            }
            let item_name = variant.enum_item_name.clone();
            set_string(state, table, "Name", &item_name);
            set_number(state, table, "Value", variant.enum_value as f64);
            Value::Table(table)
        }
        VariantKind::BrickColor => {
            let table = new_tagged_table(state, "BrickColor", 6);
            set_number(state, table, "Number", variant.brick_color_id as f64);
            let name = variant.brick_color_name.clone();
            set_string(state, table, "Name", &name);
            Value::Table(table)
        }
        VariantKind::Object => match (&variant.object, codec.encode) {
            (Some(instance), Some(encode)) => encode(state, instance),
            _ => Value::Nil,
        },
    }
}

/// Convert a CLVM value into a variant.
///
/// Unsupported shapes (functions, arbitrary tables, unknown userdata) become
/// Nil; callers that need a shape reject Nil before storing it.
pub fn clvm_to_variant(
    state: &mut VMState,
    value: Value,
    codec: VariantObjectCodec<'_>,
) -> ReflectionVariant {
    match value {
        Value::Nil => ReflectionVariant::make_nil(),
        Value::Boolean(b) => ReflectionVariant::make_bool(b),
        Value::Number(n) => ReflectionVariant::make_number(n),
        Value::Vector(v) => ReflectionVariant::make_vector3(v.x, v.y, v.z),
        Value::String(s) => {
            let text = state
                .string_bytes(s)
                .map(|b| String::from_utf8_lossy(b).into_owned())
                .unwrap_or_default();
            ReflectionVariant::make_string(text)
        }
        Value::Userdata(_) => match codec.decode {
            Some(decode) => match decode(state, value) {
                Some(instance) => ReflectionVariant::make_object(instance),
                None => ReflectionVariant::make_nil(),
            },
            None => ReflectionVariant::make_nil(),
        },
        Value::Table(table) => {
            let tag = string_field(state, table, &["__type"]);
            if tag.is_empty() {
                return ReflectionVariant::make_nil();
            }
            decode_tagged_table(state, table, &tag)
        }
        _ => ReflectionVariant::make_nil(),
    }
}
