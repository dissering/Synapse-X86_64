//! Values, value tags and hashing, mirroring `clvm::Value`.

use std::hash::{Hash, Hasher};

use crate::gc::GcRef;

/// Value tag, in the same order as `clvm::ValType`.
///
/// The order matters: everything from [`ValType::String`] onwards is a GC
/// object, exactly like the C++ `type >= ValType::String` check.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u8)]
pub enum ValType {
    /// nil
    #[default]
    Nil = 0,
    /// boolean
    Boolean,
    /// number
    Number,
    /// vector
    Vector,
    /// string
    String,
    /// table
    Table,
    /// closure
    Closure,
    /// native function
    Native,
    /// buffer
    Buffer,
    /// coroutine
    Coroutine,
    /// userdata
    Userdata,
}

/// Three-component float vector, mirroring `clvm::Vec3`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vec3 {
    /// X component.
    pub x: f32,
    /// Y component.
    pub y: f32,
    /// Z component.
    pub z: f32,
}

impl Vec3 {
    /// Build a vector.
    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }
}

/// A CLVM value, mirroring `clvm::Value`.
///
/// GC variants carry a [`GcRef`] instead of a raw pointer; equality of those
/// variants is handle equality, which is what pointer equality means in C++.
#[derive(Clone, Copy, Debug, Default)]
pub enum Value {
    /// nil
    #[default]
    Nil,
    /// boolean
    Boolean(bool),
    /// number
    Number(f64),
    /// vector
    Vector(Vec3),
    /// string
    String(GcRef),
    /// table
    Table(GcRef),
    /// closure
    Closure(GcRef),
    /// native function
    Native(GcRef),
    /// buffer
    Buffer(GcRef),
    /// coroutine
    Coroutine(GcRef),
    /// userdata
    Userdata(GcRef),
}

impl Value {
    /// The C++ `Int` constructor: an integer stored as a number.
    pub fn int(i: i64) -> Self {
        Value::Number(i as f64)
    }

    /// Tag of this value.
    pub fn val_type(self) -> ValType {
        match self {
            Value::Nil => ValType::Nil,
            Value::Boolean(_) => ValType::Boolean,
            Value::Number(_) => ValType::Number,
            Value::Vector(_) => ValType::Vector,
            Value::String(_) => ValType::String,
            Value::Table(_) => ValType::Table,
            Value::Closure(_) => ValType::Closure,
            Value::Native(_) => ValType::Native,
            Value::Buffer(_) => ValType::Buffer,
            Value::Coroutine(_) => ValType::Coroutine,
            Value::Userdata(_) => ValType::Userdata,
        }
    }

    /// True for every variant that owns a GC object.
    pub fn is_gc_object(self) -> bool {
        matches!(
            self,
            Value::String(_)
                | Value::Table(_)
                | Value::Closure(_)
                | Value::Native(_)
                | Value::Buffer(_)
                | Value::Coroutine(_)
                | Value::Userdata(_)
        )
    }

    /// The referenced GC object, if any.
    pub fn as_gc(self) -> Option<GcRef> {
        match self {
            Value::String(r)
            | Value::Table(r)
            | Value::Closure(r)
            | Value::Native(r)
            | Value::Buffer(r)
            | Value::Coroutine(r)
            | Value::Userdata(r) => Some(r),
            _ => None,
        }
    }

    /// True for `nil`.
    pub fn is_nil(self) -> bool {
        matches!(self, Value::Nil)
    }

    /// True for booleans.
    pub fn is_bool(self) -> bool {
        matches!(self, Value::Boolean(_))
    }

    /// True for numbers.
    pub fn is_num(self) -> bool {
        matches!(self, Value::Number(_))
    }

    /// True for vectors.
    pub fn is_vec(self) -> bool {
        matches!(self, Value::Vector(_))
    }

    /// True for strings.
    pub fn is_str(self) -> bool {
        matches!(self, Value::String(_))
    }

    /// True for tables.
    pub fn is_tab(self) -> bool {
        matches!(self, Value::Table(_))
    }

    /// True for closures.
    pub fn is_fun(self) -> bool {
        matches!(self, Value::Closure(_))
    }

    /// True for native functions.
    pub fn is_nat(self) -> bool {
        matches!(self, Value::Native(_))
    }

    /// True for buffers.
    pub fn is_buf(self) -> bool {
        matches!(self, Value::Buffer(_))
    }

    /// True for coroutines.
    pub fn is_thr(self) -> bool {
        matches!(self, Value::Coroutine(_))
    }

    /// True for userdata.
    pub fn is_udata(self) -> bool {
        matches!(self, Value::Userdata(_))
    }

    /// True for closures and native functions.
    pub fn is_callable(self) -> bool {
        matches!(self, Value::Closure(_) | Value::Native(_))
    }

    /// Lua truthiness: everything except `nil` and `false`.
    pub fn truthy(self) -> bool {
        match self {
            Value::Nil => false,
            Value::Boolean(b) => b,
            _ => true,
        }
    }

    /// Raw equality, mirroring the C++ `operator==`.
    ///
    /// Numbers and vectors compare with `==` (so NaN never equals itself);
    /// GC values compare by handle.
    pub fn raw_equal(self, other: Value) -> bool {
        match (self, other) {
            (Value::Nil, Value::Nil) => true,
            (Value::Boolean(a), Value::Boolean(b)) => a == b,
            (Value::Number(a), Value::Number(b)) => a == b,
            (Value::Vector(a), Value::Vector(b)) => a == b,
            (Value::String(a), Value::String(b))
            | (Value::Table(a), Value::Table(b))
            | (Value::Closure(a), Value::Closure(b))
            | (Value::Native(a), Value::Native(b))
            | (Value::Buffer(a), Value::Buffer(b))
            | (Value::Coroutine(a), Value::Coroutine(b))
            | (Value::Userdata(a), Value::Userdata(b)) => a == b,
            _ => false,
        }
    }
}

impl PartialEq for Value {
    fn eq(&self, other: &Self) -> bool {
        self.raw_equal(*other)
    }
}

/// Value hash used by table indexes and compiler constant maps.
///
/// The C++ hasher reads an interned string's stored FNV hash. Since interning
/// makes string identity equivalent to content equality, this port hashes the
/// GC handle instead; the only requirement of a hasher is agreement with
/// equality, and the numeric/vector cases keep the exact C++ bit mixing.
pub fn value_hash(v: &Value) -> u64 {
    let mix = |mut bits: u64| {
        bits ^= bits >> 33;
        bits = bits.wrapping_mul(0xff51afd7ed558ccd);
        bits ^= bits >> 33;
        bits
    };
    match *v {
        Value::Nil => 0,
        Value::Boolean(b) => {
            if b {
                0x9e37_79b9
            } else {
                0x7f4a_7c15
            }
        }
        Value::Number(n) => {
            // Canonicalize -0.0 and +0.0, exactly like the C++ hasher.
            let d = if n == 0.0 { 0.0 } else { n };
            mix(d.to_bits())
        }
        Value::Vector(vv) => {
            let fx = if vv.x == 0.0 { 0.0 } else { vv.x };
            let fy = if vv.y == 0.0 { 0.0 } else { vv.y };
            let fz = if vv.z == 0.0 { 0.0 } else { vv.z };
            let ux = fx.to_bits() as u64;
            let uy = fy.to_bits() as u64;
            let uz = fz.to_bits() as u64;
            let mut h = ux;
            h ^= uy
                .wrapping_add(0x9e37_79b9)
                .wrapping_add(h << 6)
                .wrapping_add(h >> 2);
            h ^= uz
                .wrapping_add(0x9e37_79b9)
                .wrapping_add(h << 6)
                .wrapping_add(h >> 2);
            h
        }
        other => other.as_gc().map_or(0, |r| r.raw()),
    }
}

/// Hashable wrapper around [`Value`] for `HashMap` keys.
#[derive(Clone, Copy, Debug)]
pub struct ValueKey(pub Value);

impl PartialEq for ValueKey {
    fn eq(&self, other: &Self) -> bool {
        self.0.raw_equal(other.0)
    }
}

impl Eq for ValueKey {}

impl Hash for ValueKey {
    fn hash<H: Hasher>(&self, state: &mut H) {
        state.write_u64(value_hash(&self.0));
    }
}
