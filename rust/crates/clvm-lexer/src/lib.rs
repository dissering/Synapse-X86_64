//! Rust port of CLVM's Luau lexer.
//!
//! This crate mirrors `CLVM/Ast/include/lexer.hpp` and
//! `CLVM/Ast/src/clvm_lexer.cpp`: the same [`TokKind`] variants, the same
//! lexemes, the same line/column tracking and the same error messages. The C++
//! lexer throws `CompileException`; this port returns [`CompileError`] values
//! instead, so malformed input never panics.
//!
//! Non-UTF-8 source bytes are handled as bytes, exactly like the C++ lexer.
//! Error messages are UTF-8 strings, so a non-ASCII byte in an error message is
//! rendered as its Latin-1 scalar (ASCII messages are byte-identical to C++).

#![forbid(unsafe_code)]

use std::collections::VecDeque;
use std::error::Error;
use std::fmt;

/// Chunk name used when the caller does not supply one.
pub const DEFAULT_CHUNK_NAME: &str = "=[string]";

/// Token kinds, in the same order and with the same meaning as the C++
/// `clvm::TokKind` (`uint16_t`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u16)]
pub enum TokKind {
    Eof = 0,

    // Identifiers and Literals
    Ident,
    Number,
    String,
    InterpSimple,
    InterpBegin,
    InterpMid,
    InterpEnd,

    // Keywords
    KwAnd,
    KwBreak,
    KwContinue,
    KwDo,
    KwElse,
    KwElseif,
    KwEnd,
    KwExport,
    KwFalse,
    KwFor,
    KwFunction,
    KwIf,
    KwIn,
    KwLocal,
    KwNil,
    KwNot,
    KwOr,
    KwRepeat,
    KwReturn,
    KwThen,
    KwTrue,
    KwType,
    KwTypeof,
    KwUntil,
    KwWhile,

    // Operators & Punctuation
    Plus,
    Minus,
    Star,
    Slash,
    FloorDiv,
    Percent,
    Caret,
    Hash,
    Amp,
    Pipe,
    Question,
    Bang,
    At,

    PlusEq,
    MinusEq,
    StarEq,
    SlashEq,
    FloorDivEq,
    PercentEq,
    CaretEq,
    ConcatEq,

    Eq,
    Neq,
    Lt,
    Le,
    Gt,
    Ge,
    Assign,
    ThinArrow,
    ColonColon,

    LParen,
    RParen,
    LBrace,
    RBrace,
    LBracket,
    RBracket,
    Semi,
    Colon,
    Comma,
    Dot,
    Concat,
    Ellipsis,
}

/// Human-readable name for a token kind, matching the C++ `tokenKindName`.
pub fn token_kind_name(kind: TokKind) -> &'static str {
    match kind {
        TokKind::Eof => "<eof>",
        TokKind::Ident => "<ident>",
        TokKind::Number => "<number>",
        TokKind::String => "<string>",
        TokKind::InterpSimple => "<interp_simple>",
        TokKind::InterpBegin => "<interp_begin>",
        TokKind::InterpMid => "<interp_mid>",
        TokKind::InterpEnd => "<interp_end>",
        TokKind::KwAnd => "and",
        TokKind::KwBreak => "break",
        TokKind::KwContinue => "continue",
        TokKind::KwDo => "do",
        TokKind::KwElse => "else",
        TokKind::KwElseif => "elseif",
        TokKind::KwEnd => "end",
        TokKind::KwExport => "export",
        TokKind::KwFalse => "false",
        TokKind::KwFor => "for",
        TokKind::KwFunction => "function",
        TokKind::KwIf => "if",
        TokKind::KwIn => "in",
        TokKind::KwLocal => "local",
        TokKind::KwNil => "nil",
        TokKind::KwNot => "not",
        TokKind::KwOr => "or",
        TokKind::KwRepeat => "repeat",
        TokKind::KwReturn => "return",
        TokKind::KwThen => "then",
        TokKind::KwTrue => "true",
        TokKind::KwType => "type",
        TokKind::KwTypeof => "typeof",
        TokKind::KwUntil => "until",
        TokKind::KwWhile => "while",
        TokKind::Plus => "+",
        TokKind::Minus => "-",
        TokKind::Star => "*",
        TokKind::Slash => "/",
        TokKind::FloorDiv => "//",
        TokKind::Percent => "%",
        TokKind::Caret => "^",
        TokKind::Hash => "#",
        TokKind::Amp => "&",
        TokKind::Pipe => "|",
        TokKind::Question => "?",
        TokKind::Bang => "!",
        TokKind::At => "@",
        TokKind::PlusEq => "+=",
        TokKind::MinusEq => "-=",
        TokKind::StarEq => "*=",
        TokKind::SlashEq => "/=",
        TokKind::FloorDivEq => "//=",
        TokKind::PercentEq => "%=",
        TokKind::CaretEq => "^=",
        TokKind::ConcatEq => "..=",
        TokKind::Eq => "==",
        TokKind::Neq => "~=",
        TokKind::Lt => "<",
        TokKind::Le => "<=",
        TokKind::Gt => ">",
        TokKind::Ge => ">=",
        TokKind::Assign => "=",
        TokKind::ThinArrow => "->",
        TokKind::ColonColon => "::",
        TokKind::LParen => "(",
        TokKind::RParen => ")",
        TokKind::LBrace => "{",
        TokKind::RBrace => "}",
        TokKind::LBracket => "[",
        TokKind::RBracket => "]",
        TokKind::Semi => ";",
        TokKind::Colon => ":",
        TokKind::Comma => ",",
        TokKind::Dot => ".",
        TokKind::Concat => "..",
        TokKind::Ellipsis => "...",
    }
}

/// One token. `lexeme` holds raw bytes, like the C++ `std::string`.
#[derive(Clone, Debug, PartialEq)]
pub struct Token {
    pub kind: TokKind,
    pub lexeme: Vec<u8>,
    pub num_val: f64,
    pub line: i32,
    pub column: i32,
}

impl Default for Token {
    fn default() -> Self {
        Self {
            kind: TokKind::Eof,
            lexeme: Vec::new(),
            num_val: 0.0,
            line: 1,
            column: 1,
        }
    }
}

impl Token {
    fn simple(kind: TokKind, line: i32, column: i32) -> Self {
        Self {
            kind,
            line,
            column,
            ..Self::default()
        }
    }

    /// Same as the C++ `Token::is`.
    pub fn is(&self, kind: TokKind) -> bool {
        self.kind == kind
    }

    /// Same as the C++ `Token::isKeyword` (the keyword variants are contiguous
    /// in [`TokKind`], as in the C++ enum).
    pub fn is_keyword(&self) -> bool {
        matches!(
            self.kind,
            TokKind::KwAnd
                | TokKind::KwBreak
                | TokKind::KwContinue
                | TokKind::KwDo
                | TokKind::KwElse
                | TokKind::KwElseif
                | TokKind::KwEnd
                | TokKind::KwExport
                | TokKind::KwFalse
                | TokKind::KwFor
                | TokKind::KwFunction
                | TokKind::KwIf
                | TokKind::KwIn
                | TokKind::KwLocal
                | TokKind::KwNil
                | TokKind::KwNot
                | TokKind::KwOr
                | TokKind::KwRepeat
                | TokKind::KwReturn
                | TokKind::KwThen
                | TokKind::KwTrue
                | TokKind::KwType
                | TokKind::KwTypeof
                | TokKind::KwUntil
                | TokKind::KwWhile
        )
    }
}

/// Compile-time error, the Rust counterpart of `clvm::CompileException`.
///
/// `Display` produces exactly the C++ `what()` text: `chunk:line: message`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CompileError {
    pub chunk: String,
    pub line: i32,
    pub message: String,
}

impl CompileError {
    pub fn new(chunk: impl Into<String>, line: i32, message: impl Into<String>) -> Self {
        Self {
            chunk: chunk.into(),
            line,
            message: message.into(),
        }
    }
}

impl fmt::Display for CompileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}: {}", self.chunk, self.line, self.message)
    }
}

impl Error for CompileError {}

#[derive(Clone, Copy, Debug, Default)]
struct InterpState {
    brace_depth: i32,
}

fn is_alpha(c: u8) -> bool {
    c.is_ascii_alphabetic() || c == b'_'
}

fn is_digit(c: u8) -> bool {
    c.is_ascii_digit()
}

fn is_hex_digit(c: u8) -> bool {
    c.is_ascii_hexdigit()
}

fn is_alpha_num(c: u8) -> bool {
    is_alpha(c) || is_digit(c)
}

fn hex_value(c: u8) -> u8 {
    match c {
        b'0'..=b'9' => c - b'0',
        b'a'..=b'f' => 10 + (c - b'a'),
        b'A'..=b'F' => 10 + (c - b'A'),
        _ => 0,
    }
}

/// Round `value >> shift` to nearest, ties to even. `sticky` says that
/// non-zero bits were already dropped below `value` (hex float conversion).
fn round_shift(value: u128, shift: u32, sticky: bool) -> u128 {
    if shift == 0 {
        return value;
    }
    if shift < 128 {
        let kept = value >> shift;
        let rem = value & ((1u128 << shift) - 1);
        let half = 1u128 << (shift - 1);
        let round_up = rem > half || (rem == half && (sticky || kept & 1 == 1));
        return kept + u128::from(round_up);
    }
    if shift == 128 {
        let guard = (value >> 127) & 1 == 1;
        let rest = value & !(1u128 << 127) != 0 || sticky;
        return u128::from(guard && rest);
    }
    0
}

/// Convert `mant * 2^exp2` (plus sticky low bits) to the nearest `f64`.
fn scaled_to_f64(mant: u128, exp2: i32, sticky: bool) -> f64 {
    if mant == 0 {
        return 0.0;
    }
    let bits = (128 - mant.leading_zeros()) as i32;
    let msb_exp = exp2.saturating_add(bits - 1);
    if msb_exp > 1023 {
        return f64::INFINITY;
    }
    if msb_exp >= -1022 {
        let shift = bits - 53;
        let (mut kept, mut exp) = if shift > 0 {
            (round_shift(mant, shift as u32, sticky), msb_exp)
        } else {
            (mant << ((-shift) as u32), msb_exp)
        };
        if kept == 1u128 << 53 {
            kept >>= 1;
            exp += 1;
        }
        if exp > 1023 {
            return f64::INFINITY;
        }
        let exponent_field = (exp + 1023) as u64;
        let fraction = (kept - (1u128 << 52)) as u64;
        f64::from_bits((exponent_field << 52) | fraction)
    } else {
        // Subnormal: round the value to a multiple of 2^-1074.
        let shift = exp2.saturating_add(1074);
        let q = if shift >= 0 {
            mant.checked_shl(shift as u32).unwrap_or(0)
        } else {
            round_shift(mant, shift.unsigned_abs(), sticky)
        };
        if q >= 1u128 << 52 {
            // Rounded up into the smallest normal number.
            f64::from_bits(1u64 << 52)
        } else {
            f64::from_bits(q as u64)
        }
    }
}

/// Parse the hex float body (no `0x` prefix) the way the C++ lexer feeds it to
/// `strtod`: `1.8p1`, `1p3`, `.8`, `1.`.
fn parse_hex_float(hex: &[u8]) -> f64 {
    let exp_pos = hex
        .iter()
        .position(|&b| b == b'p' || b == b'P')
        .unwrap_or(hex.len());
    let mantissa = &hex[..exp_pos];
    let exp_part = if exp_pos < hex.len() {
        &hex[exp_pos + 1..]
    } else {
        &[][..]
    };

    let mut exp: i64 = 0;
    let mut exp_neg = false;
    for (i, &b) in exp_part.iter().enumerate() {
        match b {
            b'+' if i == 0 => {}
            b'-' if i == 0 => exp_neg = true,
            b'0'..=b'9' => {
                exp = exp
                    .saturating_mul(10)
                    .saturating_add(i64::from(b - b'0'))
                    .min(1_000_000);
            }
            _ => {}
        }
    }
    if exp_neg {
        exp = -exp;
    }

    let mut mant: u128 = 0;
    let mut frac_digits: i64 = 0;
    let mut dropped_exp: i64 = 0;
    let mut sticky = false;
    let mut seen_dot = false;
    for &b in mantissa {
        if b == b'.' {
            seen_dot = true;
            continue;
        }
        let digit = u128::from(hex_value(b));
        if let Some(m) = mant.checked_mul(16).and_then(|m| m.checked_add(digit)) {
            mant = m;
        } else {
            dropped_exp += 4;
            if digit != 0 {
                sticky = true;
            }
        }
        if seen_dot {
            frac_digits += 1;
        }
    }

    let exp2 = exp
        .saturating_add(dropped_exp)
        .saturating_sub(frac_digits.saturating_mul(4))
        .clamp(i64::from(i32::MIN), i64::from(i32::MAX));
    scaled_to_f64(mant, exp2 as i32, sticky)
}

/// Luau lexer over a byte slice.
pub struct Lexer {
    src: Vec<u8>,
    chunk: String,
    pos: usize,
    line: i32,
    col: i32,
    lookahead: VecDeque<Token>,
    interp_stack: Vec<InterpState>,
}

impl Lexer {
    /// Same as `Lexer(std::string_view)` with the default chunk name.
    pub fn new(source: &str) -> Self {
        Self::with_chunk_name(source, DEFAULT_CHUNK_NAME)
    }

    /// Same as `Lexer(std::string_view, std::string chunkName)`.
    pub fn with_chunk_name(source: &str, chunk_name: &str) -> Self {
        Self::from_bytes(source.as_bytes().to_vec(), chunk_name)
    }

    /// Byte-level constructor, for sources that are not valid UTF-8.
    pub fn from_bytes(source: impl Into<Vec<u8>>, chunk_name: &str) -> Self {
        let src = source.into();
        let mut lexer = Self {
            src,
            chunk: chunk_name.to_owned(),
            pos: 0,
            line: 1,
            col: 1,
            lookahead: VecDeque::new(),
            interp_stack: Vec::new(),
        };
        // Strip UTF-8 BOM if present.
        if lexer.src.len() >= 3
            && lexer.src[0] == 0xEF
            && lexer.src[1] == 0xBB
            && lexer.src[2] == 0xBF
        {
            lexer.pos = 3;
        }
        // Strip shebang on the first line if present (#!...). The newline is
        // left for the whitespace skipper, exactly like the C++ lexer.
        if lexer.src.get(lexer.pos) == Some(&b'#') && lexer.src.get(lexer.pos + 1) == Some(&b'!') {
            while lexer.pos < lexer.src.len() && lexer.src[lexer.pos] != b'\n' {
                lexer.pos += 1;
            }
        }
        lexer
    }

    /// Current line (1-based).
    pub fn current_line(&self) -> i32 {
        self.line
    }

    /// Current column (1-based).
    pub fn current_column(&self) -> i32 {
        self.col
    }

    /// Chunk name used in errors.
    pub fn chunk_name(&self) -> &str {
        &self.chunk
    }

    fn cur(&self) -> u8 {
        self.src.get(self.pos).copied().unwrap_or(0)
    }

    fn look(&self, offset: usize) -> u8 {
        self.src
            .get(self.pos.saturating_add(offset))
            .copied()
            .unwrap_or(0)
    }

    fn at_end(&self) -> bool {
        self.pos >= self.src.len()
    }

    fn advance(&mut self) -> u8 {
        let Some(&c) = self.src.get(self.pos) else {
            return 0;
        };
        self.pos += 1;
        if c == b'\n' {
            self.line = self.line.saturating_add(1);
            self.col = 1;
        } else if c == b'\r' {
            if self.src.get(self.pos) == Some(&b'\n') {
                self.pos += 1;
            }
            self.line = self.line.saturating_add(1);
            self.col = 1;
            return b'\n';
        } else {
            self.col = self.col.saturating_add(1);
        }
        c
    }

    fn eat(&mut self, expected: u8) -> bool {
        if self.src.get(self.pos).copied() != Some(expected) {
            return false;
        }
        self.advance();
        true
    }

    fn lex_error(&self, line: i32, message: impl Into<String>) -> CompileError {
        CompileError::new(self.chunk.clone(), line, message)
    }

    fn skip_line_comment(&mut self) {
        while !self.at_end() {
            let c = self.cur();
            if c == b'\n' || c == b'\r' {
                break;
            }
            self.advance();
        }
    }

    fn skip_escape_whitespace(&mut self) {
        while !self.at_end() {
            let c = self.cur();
            if matches!(c, b' ' | b'\t' | 0x0B | 0x0C | b'\n' | b'\r') {
                self.advance();
            } else {
                break;
            }
        }
    }

    fn try_read_long_bracket(
        &mut self,
        out: &mut Vec<u8>,
        is_comment: bool,
    ) -> Result<bool, CompileError> {
        if self.cur() != b'[' {
            return Ok(false);
        }
        let save_pos = self.pos;
        let save_line = self.line;
        let save_col = self.col;

        self.advance(); // consume '['
        let mut eq_count = 0usize;
        while self.cur() == b'=' {
            eq_count += 1;
            self.advance();
        }
        if self.cur() != b'[' {
            self.pos = save_pos;
            self.line = save_line;
            self.col = save_col;
            return Ok(false);
        }
        self.advance(); // consume second '['

        // Immediate newline right after the opening long bracket is skipped.
        if !is_comment && (self.cur() == b'\n' || self.cur() == b'\r') {
            self.advance();
        }

        let open_line = save_line;
        out.clear();

        while !self.at_end() {
            if self.cur() == b']' {
                let mut check_pos = self.pos + 1;
                let mut matched_eq = 0usize;
                while check_pos < self.src.len()
                    && self.src[check_pos] == b'='
                    && matched_eq < eq_count
                {
                    matched_eq += 1;
                    check_pos += 1;
                }
                if matched_eq == eq_count
                    && check_pos < self.src.len()
                    && self.src[check_pos] == b']'
                {
                    // Consume closing ]==]
                    for _ in 0..eq_count + 2 {
                        self.advance();
                    }
                    return Ok(true);
                }
            }
            let c = self.advance();
            if !is_comment {
                out.push(c);
            }
        }

        Err(self.lex_error(
            open_line,
            if is_comment {
                "unfinished long comment"
            } else {
                "unfinished long string"
            },
        ))
    }

    fn skip_whitespace_and_comments(&mut self) -> Result<(), CompileError> {
        loop {
            let c = self.cur();
            if matches!(c, b' ' | b'\t' | 0x0B | 0x0C | b'\n' | b'\r') {
                self.advance();
                continue;
            }
            if c == b'-' && self.look(1) == b'-' {
                self.advance();
                self.advance();
                if self.cur() == b'[' {
                    let mut dummy = Vec::new();
                    if self.try_read_long_bracket(&mut dummy, true)? {
                        continue;
                    }
                }
                self.skip_line_comment();
                continue;
            }
            break;
        }
        Ok(())
    }

    fn append_utf8(&self, out: &mut Vec<u8>, cp: u32) -> Result<(), CompileError> {
        if cp <= 0x7F {
            out.push(cp as u8);
        } else if cp <= 0x7FF {
            out.push((0xC0 | (cp >> 6)) as u8);
            out.push((0x80 | (cp & 0x3F)) as u8);
        } else if cp <= 0xFFFF {
            out.push((0xE0 | (cp >> 12)) as u8);
            out.push((0x80 | ((cp >> 6) & 0x3F)) as u8);
            out.push((0x80 | (cp & 0x3F)) as u8);
        } else if cp <= 0x10FFFF {
            out.push((0xF0 | (cp >> 18)) as u8);
            out.push((0x80 | ((cp >> 12) & 0x3F)) as u8);
            out.push((0x80 | ((cp >> 6) & 0x3F)) as u8);
            out.push((0x80 | (cp & 0x3F)) as u8);
        } else {
            return Err(self.lex_error(self.line, "UTF-8 codepoint out of range in \\u{...}"));
        }
        Ok(())
    }

    fn read_escape_sequence(&mut self) -> Result<u8, CompileError> {
        let esc_line = self.line;
        let e = self.advance();
        let simple = match e {
            b'a' => Some(0x07),
            b'b' => Some(0x08),
            b'f' => Some(0x0C),
            b'n' => Some(b'\n'),
            b'r' => Some(b'\r'),
            b't' => Some(b'\t'),
            b'v' => Some(0x0B),
            b'\\' => Some(b'\\'),
            b'\'' => Some(b'\''),
            b'"' => Some(b'"'),
            b'`' => Some(b'`'),
            b'{' => Some(b'{'),
            b'}' => Some(b'}'),
            b'\n' => Some(b'\n'),
            _ => None,
        };
        if let Some(value) = simple {
            return Ok(value);
        }
        if is_digit(e) {
            let mut val: i32 = i32::from(e - b'0');
            if is_digit(self.cur()) {
                val = val * 10 + i32::from(self.advance() - b'0');
                if is_digit(self.cur()) {
                    val = val * 10 + i32::from(self.advance() - b'0');
                }
            }
            if val > 255 {
                return Err(self.lex_error(esc_line, "decimal escape sequence too large"));
            }
            return Ok(val as u8);
        }
        Err(self.lex_error(
            esc_line,
            format!("invalid escape sequence '\\{}'", char::from(e)),
        ))
    }

    /// Shared body of the `\` handling in quoted and interpolated strings.
    /// The caller has consumed the backslash and checked for end of input.
    /// `strict_u` selects the quoted-string `\u{...}` validation (the
    /// interpolated variants only validate in `append_utf8`, like the C++).
    fn lex_escape_body(&mut self, out: &mut Vec<u8>, strict_u: bool) -> Result<(), CompileError> {
        let next_ch = self.cur();
        if next_ch == b'z' {
            self.advance();
            self.skip_escape_whitespace();
            return Ok(());
        }
        if next_ch == b'x' {
            self.advance(); // consume 'x'
            if !is_hex_digit(self.cur()) || !is_hex_digit(self.look(1)) {
                return Err(self.lex_error(self.line, "hexadecimal escape expected two hex digits"));
            }
            let hi = hex_value(self.advance());
            let lo = hex_value(self.advance());
            out.push((hi << 4) | lo);
            return Ok(());
        }
        if next_ch == b'u' {
            self.advance(); // consume 'u'
            if !self.eat(b'{') {
                return Err(self.lex_error(
                    self.line,
                    if strict_u {
                        "missing '{' in \\u{...} escape"
                    } else {
                        "missing '{' in \\u{...}"
                    },
                ));
            }
            let mut cp: u32 = 0;
            let mut digits: u32 = 0;
            while !self.at_end() && self.cur() != b'}' {
                if self.cur() == b'_' {
                    self.advance();
                    continue;
                }
                if !is_hex_digit(self.cur()) {
                    return Err(self.lex_error(
                        self.line,
                        if strict_u {
                            "invalid hex digit in \\u{...} escape"
                        } else {
                            "invalid hex digit in \\u{...}"
                        },
                    ));
                }
                cp = (cp << 4) | u32::from(hex_value(self.advance()));
                digits += 1;
                if strict_u && (digits > 8 || cp > 0x10FFFF) {
                    return Err(self.lex_error(self.line, "UTF-8 escape value too large"));
                }
            }
            if digits == 0 || !self.eat(b'}') {
                return Err(self.lex_error(self.line, "malformed \\u{...} escape"));
            }
            self.append_utf8(out, cp)?;
            return Ok(());
        }
        out.push(self.read_escape_sequence()?);
        Ok(())
    }

    fn lex_quoted_string(
        &mut self,
        quote: u8,
        start_line: i32,
        start_col: i32,
    ) -> Result<Token, CompileError> {
        let mut out = Vec::new();
        while !self.at_end() {
            let c = self.cur();
            if c == quote {
                self.advance();
                return Ok(Token {
                    kind: TokKind::String,
                    lexeme: out,
                    num_val: 0.0,
                    line: start_line,
                    column: start_col,
                });
            }
            if c == b'\n' || c == b'\r' {
                return Err(self.lex_error(self.line, "unfinished string literal"));
            }
            if c == b'\\' {
                self.advance(); // consume '\'
                if self.at_end() {
                    return Err(self.lex_error(start_line, "unfinished string escape"));
                }
                self.lex_escape_body(&mut out, true)?;
                continue;
            }
            out.push(self.advance());
        }
        Err(self.lex_error(start_line, "unfinished string literal"))
    }

    fn lex_interp_start(&mut self, start_line: i32, start_col: i32) -> Result<Token, CompileError> {
        let mut out = Vec::new();
        while !self.at_end() {
            let c = self.cur();
            if c == b'`' {
                self.advance();
                return Ok(Token {
                    kind: TokKind::InterpSimple,
                    lexeme: out,
                    num_val: 0.0,
                    line: start_line,
                    column: start_col,
                });
            }
            if c == b'{' {
                self.advance();
                if self.cur() == b'{' {
                    return Err(self.lex_error(
                        self.line,
                        "double brace '{{' is not allowed in interpolated string",
                    ));
                }
                self.interp_stack.push(InterpState::default());
                return Ok(Token {
                    kind: TokKind::InterpBegin,
                    lexeme: out,
                    num_val: 0.0,
                    line: start_line,
                    column: start_col,
                });
            }
            if c == b'\n' || c == b'\r' {
                return Err(self.lex_error(self.line, "unfinished interpolated string"));
            }
            if c == b'\\' {
                self.advance();
                if self.at_end() {
                    return Err(
                        self.lex_error(start_line, "unfinished escape in interpolated string")
                    );
                }
                self.lex_escape_body(&mut out, false)?;
                continue;
            }
            out.push(self.advance());
        }
        Err(self.lex_error(start_line, "unfinished interpolated string"))
    }

    fn lex_interp_continuation(
        &mut self,
        start_line: i32,
        start_col: i32,
    ) -> Result<Token, CompileError> {
        let mut out = Vec::new();
        while !self.at_end() {
            let c = self.cur();
            if c == b'`' {
                self.advance();
                self.interp_stack.pop();
                return Ok(Token {
                    kind: TokKind::InterpEnd,
                    lexeme: out,
                    num_val: 0.0,
                    line: start_line,
                    column: start_col,
                });
            }
            if c == b'{' {
                self.advance();
                if self.cur() == b'{' {
                    return Err(self.lex_error(
                        self.line,
                        "double brace '{{' is not allowed in interpolated string",
                    ));
                }
                if let Some(state) = self.interp_stack.last_mut() {
                    state.brace_depth = 0;
                }
                return Ok(Token {
                    kind: TokKind::InterpMid,
                    lexeme: out,
                    num_val: 0.0,
                    line: start_line,
                    column: start_col,
                });
            }
            if c == b'\n' || c == b'\r' {
                return Err(self.lex_error(self.line, "unfinished interpolated string"));
            }
            if c == b'\\' {
                self.advance();
                if self.at_end() {
                    return Err(
                        self.lex_error(start_line, "unfinished escape in interpolated string")
                    );
                }
                self.lex_escape_body(&mut out, false)?;
                continue;
            }
            out.push(self.advance());
        }
        Err(self.lex_error(start_line, "unfinished interpolated string"))
    }

    fn lex_number(&mut self, start_line: i32, start_col: i32) -> Result<Token, CompileError> {
        let mut raw: Vec<u8> = Vec::new();

        if self.cur() == b'0' && matches!(self.look(1), b'x' | b'X') {
            raw.push(self.advance());
            raw.push(self.advance());
            let mut hex_clean: Vec<u8> = Vec::new();
            let mut has_dot = false;
            while !self.at_end() {
                let c = self.cur();
                if c == b'_' {
                    self.advance();
                    continue;
                }
                if is_hex_digit(c) {
                    raw.push(c);
                    hex_clean.push(c);
                    self.advance();
                } else if c == b'.' && !has_dot {
                    has_dot = true;
                    raw.push(c);
                    hex_clean.push(c);
                    self.advance();
                } else {
                    break;
                }
            }
            if hex_clean.is_empty() || hex_clean == b"." {
                return Err(self.lex_error(start_line, "malformed hexadecimal number"));
            }
            if matches!(self.cur(), b'p' | b'P') {
                let p_ch = self.advance();
                raw.push(p_ch);
                hex_clean.push(p_ch);
                if matches!(self.cur(), b'+' | b'-') {
                    let s_ch = self.advance();
                    raw.push(s_ch);
                    hex_clean.push(s_ch);
                }
                let mut exp_digits = 0u32;
                while !self.at_end() && (is_digit(self.cur()) || self.cur() == b'_') {
                    let d = self.advance();
                    raw.push(d);
                    if d != b'_' {
                        hex_clean.push(d);
                        exp_digits += 1;
                    }
                }
                if exp_digits == 0 {
                    return Err(
                        self.lex_error(start_line, "malformed binary exponent in hex number")
                    );
                }
            }
            if is_alpha(self.cur()) {
                return Err(self.lex_error(start_line, "malformed number literal"));
            }

            let val = if !has_dot && !hex_clean.iter().any(|&b| b == b'p' || b == b'P') {
                let mut uval: u64 = 0;
                for &hc in &hex_clean {
                    uval = uval.wrapping_mul(16).wrapping_add(u64::from(hex_value(hc)));
                }
                uval as f64
            } else {
                parse_hex_float(&hex_clean)
            };

            return Ok(Token {
                kind: TokKind::Number,
                lexeme: raw,
                num_val: val,
                line: start_line,
                column: start_col,
            });
        }

        if self.cur() == b'0' && matches!(self.look(1), b'b' | b'B') {
            raw.push(self.advance());
            raw.push(self.advance());
            let mut bval: u64 = 0;
            let mut bdigits = 0u32;
            while !self.at_end() {
                let c = self.cur();
                if c == b'_' {
                    raw.push(self.advance());
                    continue;
                }
                if c == b'0' || c == b'1' {
                    raw.push(self.advance());
                    bval = bval.wrapping_mul(2).wrapping_add(u64::from(c - b'0'));
                    bdigits += 1;
                } else {
                    break;
                }
            }
            if bdigits == 0 || is_alpha_num(self.cur()) {
                return Err(self.lex_error(start_line, "malformed binary number literal"));
            }
            return Ok(Token {
                kind: TokKind::Number,
                lexeme: raw,
                num_val: bval as f64,
                line: start_line,
                column: start_col,
            });
        }

        let mut clean = String::new();
        let mut seen_dot = false;
        while !self.at_end() {
            let c = self.cur();
            if c == b'_' {
                raw.push(self.advance());
                continue;
            }
            if is_digit(c) {
                raw.push(c);
                clean.push(char::from(c));
                self.advance();
            } else if c == b'.' && !seen_dot && self.look(1) != b'.' {
                seen_dot = true;
                raw.push(c);
                clean.push('.');
                self.advance();
            } else {
                break;
            }
        }

        if matches!(self.cur(), b'e' | b'E') {
            let e_ch = self.advance();
            raw.push(e_ch);
            clean.push(char::from(e_ch));
            if matches!(self.cur(), b'+' | b'-') {
                let s_ch = self.advance();
                raw.push(s_ch);
                clean.push(char::from(s_ch));
            }
            let mut exp_digits = 0u32;
            while !self.at_end() && (is_digit(self.cur()) || self.cur() == b'_') {
                let d = self.advance();
                raw.push(d);
                if d != b'_' {
                    clean.push(char::from(d));
                    exp_digits += 1;
                }
            }
            if exp_digits == 0 {
                return Err(self.lex_error(start_line, "malformed exponent in number literal"));
            }
        }

        if is_alpha(self.cur()) {
            return Err(self.lex_error(start_line, "malformed number literal"));
        }

        let val: f64 = match clean.parse::<f64>() {
            Ok(v) => v,
            Err(_) => return Err(self.lex_error(start_line, "malformed number literal")),
        };

        Ok(Token {
            kind: TokKind::Number,
            lexeme: raw,
            num_val: val,
            line: start_line,
            column: start_col,
        })
    }

    fn lex_identifier_or_keyword(&mut self, start_line: i32, start_col: i32) -> Token {
        let start_pos = self.pos;
        while !self.at_end() && is_alpha_num(self.cur()) {
            self.advance();
        }
        let id = &self.src[start_pos..self.pos];

        let kind = match std::str::from_utf8(id) {
            Ok("and") => TokKind::KwAnd,
            Ok("break") => TokKind::KwBreak,
            Ok("continue") => TokKind::KwContinue,
            Ok("do") => TokKind::KwDo,
            Ok("else") => TokKind::KwElse,
            Ok("elseif") => TokKind::KwElseif,
            Ok("end") => TokKind::KwEnd,
            Ok("export") => TokKind::KwExport,
            Ok("false") => TokKind::KwFalse,
            Ok("for") => TokKind::KwFor,
            Ok("function") => TokKind::KwFunction,
            Ok("if") => TokKind::KwIf,
            Ok("in") => TokKind::KwIn,
            Ok("local") => TokKind::KwLocal,
            Ok("nil") => TokKind::KwNil,
            Ok("not") => TokKind::KwNot,
            Ok("or") => TokKind::KwOr,
            Ok("repeat") => TokKind::KwRepeat,
            Ok("return") => TokKind::KwReturn,
            Ok("then") => TokKind::KwThen,
            Ok("true") => TokKind::KwTrue,
            Ok("type") => TokKind::KwType,
            Ok("typeof") => TokKind::KwTypeof,
            Ok("until") => TokKind::KwUntil,
            Ok("while") => TokKind::KwWhile,
            _ => TokKind::Ident,
        };

        let mut tok = Token::simple(kind, start_line, start_col);
        if matches!(
            kind,
            TokKind::Ident
                | TokKind::KwType
                | TokKind::KwTypeof
                | TokKind::KwExport
                | TokKind::KwContinue
        ) {
            tok.lexeme = id.to_vec();
        }
        tok
    }

    fn lex_token(&mut self) -> Result<Token, CompileError> {
        self.skip_whitespace_and_comments()?;
        let start_line = self.line;
        let start_col = self.col;

        if self.at_end() {
            return Ok(Token::simple(TokKind::Eof, start_line, start_col));
        }

        let c = self.cur();

        if is_alpha(c) {
            return Ok(self.lex_identifier_or_keyword(start_line, start_col));
        }

        if is_digit(c) || (c == b'.' && is_digit(self.look(1))) {
            return self.lex_number(start_line, start_col);
        }

        if c == b'\'' || c == b'"' {
            self.advance();
            return self.lex_quoted_string(c, start_line, start_col);
        }

        if c == b'`' {
            self.advance();
            return self.lex_interp_start(start_line, start_col);
        }

        if c == b'[' {
            if matches!(self.look(1), b'[' | b'=') {
                let mut long_str = Vec::new();
                if self.try_read_long_bracket(&mut long_str, false)? {
                    return Ok(Token {
                        kind: TokKind::String,
                        lexeme: long_str,
                        num_val: 0.0,
                        line: start_line,
                        column: start_col,
                    });
                }
            }
            self.advance();
            return Ok(Token::simple(TokKind::LBracket, start_line, start_col));
        }

        if c == b'{' {
            self.advance();
            if let Some(state) = self.interp_stack.last_mut() {
                state.brace_depth += 1;
            }
            return Ok(Token::simple(TokKind::LBrace, start_line, start_col));
        }

        if c == b'}' {
            self.advance();
            if let Some(state) = self.interp_stack.last_mut() {
                if state.brace_depth == 0 {
                    return self.lex_interp_continuation(start_line, start_col);
                }
                state.brace_depth -= 1;
            }
            return Ok(Token::simple(TokKind::RBrace, start_line, start_col));
        }

        self.advance(); // consume single char

        let kind = match c {
            b'(' => TokKind::LParen,
            b')' => TokKind::RParen,
            b']' => TokKind::RBracket,
            b';' => TokKind::Semi,
            b',' => TokKind::Comma,
            b'#' => TokKind::Hash,
            b'&' => TokKind::Amp,
            b'|' => TokKind::Pipe,
            b'?' => TokKind::Question,
            b'!' => TokKind::Bang,
            b'@' => TokKind::At,
            b'+' => {
                if self.eat(b'=') {
                    TokKind::PlusEq
                } else {
                    TokKind::Plus
                }
            }
            b'-' => {
                if self.eat(b'=') {
                    TokKind::MinusEq
                } else if self.eat(b'>') {
                    TokKind::ThinArrow
                } else {
                    TokKind::Minus
                }
            }
            b'*' => {
                if self.eat(b'=') {
                    TokKind::StarEq
                } else {
                    TokKind::Star
                }
            }
            b'/' => {
                if self.eat(b'/') {
                    if self.eat(b'=') {
                        TokKind::FloorDivEq
                    } else {
                        TokKind::FloorDiv
                    }
                } else if self.eat(b'=') {
                    TokKind::SlashEq
                } else {
                    TokKind::Slash
                }
            }
            b'%' => {
                if self.eat(b'=') {
                    TokKind::PercentEq
                } else {
                    TokKind::Percent
                }
            }
            b'^' => {
                if self.eat(b'=') {
                    TokKind::CaretEq
                } else {
                    TokKind::Caret
                }
            }
            b'=' => {
                if self.eat(b'=') {
                    TokKind::Eq
                } else {
                    TokKind::Assign
                }
            }
            b'~' => {
                if self.eat(b'=') {
                    TokKind::Neq
                } else {
                    return Err(self.lex_error(start_line, "unexpected '~' (expected '~=')"));
                }
            }
            b'<' => {
                if self.eat(b'=') {
                    TokKind::Le
                } else {
                    TokKind::Lt
                }
            }
            b'>' => {
                if self.eat(b'=') {
                    TokKind::Ge
                } else {
                    TokKind::Gt
                }
            }
            b':' => {
                if self.eat(b':') {
                    TokKind::ColonColon
                } else {
                    TokKind::Colon
                }
            }
            b'.' => {
                if self.eat(b'.') {
                    if self.eat(b'.') {
                        TokKind::Ellipsis
                    } else if self.eat(b'=') {
                        TokKind::ConcatEq
                    } else {
                        TokKind::Concat
                    }
                } else {
                    TokKind::Dot
                }
            }
            _ => {
                return Err(self.lex_error(
                    start_line,
                    format!("unexpected character '{}'", char::from(c)),
                ));
            }
        };
        Ok(Token::simple(kind, start_line, start_col))
    }

    /// Lex and return the next token, including [`TokKind::Eof`].
    pub fn next_token(&mut self) -> Result<Token, CompileError> {
        if let Some(token) = self.lookahead.pop_front() {
            return Ok(token);
        }
        self.lex_token()
    }

    /// Peek `lookahead` tokens ahead without consuming them.
    pub fn peek(&mut self, lookahead: usize) -> Result<&Token, CompileError> {
        while self.lookahead.len() <= lookahead {
            let token = self.lex_token()?;
            self.lookahead.push_back(token);
        }
        match self.lookahead.get(lookahead) {
            Some(token) => Ok(token),
            None => Err(CompileError::new(
                self.chunk.clone(),
                self.line,
                "internal error: lookahead index out of range",
            )),
        }
    }

    /// Tokenize the rest of the input, including the final [`TokKind::Eof`].
    pub fn tokenize_all(&mut self) -> Result<Vec<Token>, CompileError> {
        let mut out = Vec::new();
        loop {
            let token = self.next_token()?;
            let is_eof = token.kind == TokKind::Eof;
            out.push(token);
            if is_eof {
                break;
            }
        }
        Ok(out)
    }
}
