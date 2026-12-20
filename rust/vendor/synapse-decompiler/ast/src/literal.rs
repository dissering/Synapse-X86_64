use derive_more::From;
use enum_as_inner::EnumAsInner;
use std::fmt;

use crate::{
    formatter::Formatter, type_system::Infer, LocalRw, Reduce, SideEffects, Traverse, Type,
    TypeSystem,
};

#[derive(Debug, From, PartialOrd, EnumAsInner)]
#[cfg_attr(not(feature = "byte-storage-trace"), derive(Clone))]
pub enum Literal {
    Nil,
    Boolean(bool),
    Number(f64),
    /// Preserve Luau's signed integer type and all 64 bits (the `i` suffix).
    Integer(i64),
    String(Vec<u8>),
    Vector(f32, f32, f32),
    /// A Luau vector constant whose components were encoded as doubles.
    ///
    /// Keep this distinct from [`Vector`] so legacy f32 constants retain their
    /// compact formatting while v13+ constants are never narrowed.
    VectorD(f64, f64, f64),
}

/// The same literal, numbers compared bit for bit: an expression equal to
/// another may stand for it, and `1 / x` tells `-0` from `0`.
impl PartialEq for Literal {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Nil, Self::Nil) => true,
            (Self::Boolean(a), Self::Boolean(b)) => a == b,
            (Self::Number(a), Self::Number(b)) => a.to_bits() == b.to_bits(),
            (Self::Integer(a), Self::Integer(b)) => a == b,
            (Self::String(a), Self::String(b)) => a == b,
            (Self::Vector(x, y, z), Self::Vector(a, b, c)) => {
                [x, y, z].into_iter().zip([a, b, c]).all(|(p, q)| p.to_bits() == q.to_bits())
            }
            (Self::VectorD(x, y, z), Self::VectorD(a, b, c)) => {
                [x, y, z].into_iter().zip([a, b, c]).all(|(p, q)| p.to_bits() == q.to_bits())
            }
            _ => false,
        }
    }
}

// Keep the default derived implementation intact. The attribution build uses
// the same field copies (including all floating-point bits) and Vec::clone;
// only string clone counts and byte lengths are recorded, never contents.
#[cfg(feature = "byte-storage-trace")]
impl Clone for Literal {
    fn clone(&self) -> Self {
        match self {
            Self::Nil => Self::Nil,
            Self::Boolean(value) => Self::Boolean(*value),
            Self::Number(value) => Self::Number(*value),
            Self::Integer(value) => Self::Integer(*value),
            Self::String(value) => {
                crate::telemetry::count("byte_literal_clone_calls", 1);
                crate::telemetry::count("byte_literal_clone_bytes", value.len() as u64);
                crate::telemetry::count("byte_literal_clone_nonempty", u64::from(!value.is_empty()));
                Self::String(value.clone())
            }
            Self::Vector(x, y, z) => Self::Vector(*x, *y, *z),
            Self::VectorD(x, y, z) => Self::VectorD(*x, *y, *z),
        }
    }
}

impl Reduce for Literal {
    fn reduce(self) -> crate::RValue {
        self.into()
    }

    fn reduce_condition(self) -> crate::RValue {
        Literal::Boolean(match self {
            Literal::Boolean(false) | Literal::Nil => false,
            Literal::Boolean(true)
            | Literal::Number(_)
            | Literal::Integer(_)
            | Literal::String(_)
            | Literal::Vector(..)
            | Literal::VectorD(..) => true,
        })
        .into()
    }
}

impl Infer for Literal {
    fn infer<'a: 'b, 'b>(&'a mut self, _: &mut TypeSystem<'b>) -> Type {
        match self {
            Literal::Nil => Type::Nil,
            Literal::Boolean(_) => Type::Boolean,
            Literal::Number(_) => Type::Number,
            Literal::Integer(_) => Type::Integer,
            Literal::String(_) => Type::String,
            Literal::Vector(..) | Literal::VectorD(..) => Type::Vector,
        }
    }
}

impl From<&str> for Literal {
    fn from(value: &str) -> Self {
        Self::String(value.into())
    }
}

impl LocalRw for Literal {}

impl SideEffects for Literal {}

impl Traverse for Literal {}

impl Literal {
    /// Long brackets normalize CR/LF and discard the first newline. Emit one
    /// framing LF (which the lexer discards), then the exact payload. Decline
    /// CR, control bytes and invalid UTF-8 rather than changing constant bytes,
    /// and text that does not read as prose.
    fn long_string(value: &[u8]) -> Option<(&str, usize)> {
        let text = std::str::from_utf8(value).ok()?;
        if !Self::reads_as_prose(text) || text.chars().any(|c| c.is_control() && c != '\n' && c != '\t') {
            return None;
        }
        // A delimiter ]=...=] is unavailable when it occurs in the payload,
        // or when its prefix ]=...= ends the payload: the appended closing ]
        // would finish an earlier delimiter across that boundary. Record all
        // 17 permitted widths in one scan, without copying the payload per try.
        let mut forbidden = 0u32;
        let mut index = 0;
        while index < value.len() {
            if value[index] != b']' { index += 1; continue; }
            let start = index + 1;
            index = start;
            while value.get(index) == Some(&b'=') { index += 1; }
            let count = index - start;
            if count <= 16 && (index == value.len() || value[index] == b']') {
                forbidden |= 1 << count;
            }
            // A closing ] can also begin the next collision (for example ]]]).
        }
        let count = (!forbidden & ((1 << 17) - 1)).trailing_zeros() as usize;
        (count <= 16).then_some((text, count))
    }

    /// Text that reads best between long brackets: three lines or more, two of
    /// them at least 8 characters long, no newline at either end. A Lua
    /// pattern or format string (a leading `^`, `%` before a letter, `(.-)`)
    /// reads best quoted, its newlines escaped, like a message with a blank
    /// line at an end (`"\nPromise created at:\n\n"`).
    fn reads_as_prose(text: &str) -> bool {
        if text.starts_with(['\n', '^']) || text.ends_with('\n') || text.contains("(.-)") {
            return false;
        }
        let (mut lines, mut long_lines) = (0, 0);
        for line in text.split('\n') {
            lines += 1;
            long_lines += usize::from(line.chars().nth(7).is_some());
        }
        lines >= 3 && long_lines >= 2
            && !text.as_bytes().windows(2).any(|pair| pair[0] == b'%' && pair[1].is_ascii_alphabetic())
    }

    pub(crate) fn format_number(value: f64) -> String {
        NumberText(value).to_string()
    }

    /// Whether this literal prints with a leading `-` (`-1`, `-1e999`, the
    /// positive NaN `-(0 / 0)`), so it groups like a negation.
    pub fn prints_negated(&self) -> bool {
        match *self {
            Literal::Number(value) => if value.is_nan() { value.is_sign_positive() } else { value.is_sign_negative() },
            Literal::Integer(value) => value < 0 && value != i64::MIN,
            _ => false,
        }
    }

    /// Whether this literal prints as a long bracket string (`[[...]]`).
    pub(crate) fn prints_as_long_string(&self) -> bool {
        matches!(self, Literal::String(value) if Self::long_string(value).is_some())
    }

}

/// Display adapters keep temporary numeric text on the stack. The owned
/// format_number API uses the same spelling when a caller needs a String.
struct NumberText(f64);
impl fmt::Display for NumberText {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        if self.0.is_infinite() {
            f.write_str(if self.0.is_sign_positive() { "1e999" } else { "-1e999" })
        } else if self.0.is_nan() {
            // `0 / 0` folds to the default NaN, whose sign bit is set on
            // x86; negating it gives the other sign, which `buffer.writef64`
            // and friends can observe. No NaN arithmetic makes another payload.
            f.write_str(if self.0.is_sign_negative() { "(0 / 0)" } else { "-(0 / 0)" })
        } else {
            // Constants cannot depend on a shadowed global (including math.pi).
            let mut buffer = ryu::Buffer::new();
            let printed = buffer.format_finite(self.0);
            f.write_str(printed.strip_suffix(".0").unwrap_or(printed))
        }
    }
}

struct VectorComponentText(f32);
impl fmt::Display for VectorComponentText {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        if self.0.is_infinite() {
            f.write_str(if self.0.is_sign_positive() { "1e999" } else { "-1e999" })
        } else if self.0.is_nan() {
            f.write_str(if self.0.is_sign_negative() { "(0 / 0)" } else { "-(0 / 0)" })
        } else {
            // Keep standard f32 spelling; widening to f64 expands e.g. 0.1.
            write!(f, "{}", self.0)
        }
    }
}

impl fmt::Display for Literal {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Literal::Nil => write!(f, "nil"),
            Literal::Boolean(value) => write!(f, "{}", value),
            &Literal::Number(value) => write!(f, "{}", NumberText(value)),
            // Decimal tokens are parsed as positive i64 before unary minus;
            // MIN's magnitude overflows. Hex tokens preserve all 64 bits.
            Literal::Integer(i64::MIN) => write!(f, "0x8000000000000000i"),
            Literal::Integer(value) => write!(f, "{value}i"),
            Literal::String(value) => {
                if let Some((text, count)) = Self::long_string(value) {
                    let equals = &"================"[..count];
                    f.write_str("[")?;
                    f.write_str(equals)?;
                    f.write_str("[\n")?;
                    f.write_str(text)?;
                    f.write_str("]")?;
                    f.write_str(equals)?;
                    return f.write_str("]");
                }
                f.write_str("\"")?;
                Formatter::<fmt::Formatter>::write_escaped_string(value, f)?;
                f.write_str("\"")
            }
            Literal::Vector(x, y, z) => write!(
                f,
                "vector.create({}, {}, {})",
                VectorComponentText(*x),
                VectorComponentText(*y),
                VectorComponentText(*z)
            ),
            Literal::VectorD(x, y, z) => write!(
                f,
                "vector.create({}, {}, {})",
                NumberText(*x),
                NumberText(*y),
                NumberText(*z)
            ),
        }
    }
}

