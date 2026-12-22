//! Conformance tests for the CLVM Luau lexer port.
//!
//! The cases named `lex_*` / `module1_*` mirror the lexer-related cases in
//! `CLVM/VM/src/tests_and_bench.cpp` with the same inputs; because this port
//! has no parser or VM, the expected results are the lexer-observable ones
//! (token kinds, lexemes, numeric values, line/column). The `err_*` cases come
//! from the error paths of `CLVM/Ast/src/clvm_lexer.cpp`.

use clvm_lexer::{token_kind_name, CompileError, Lexer, TokKind, Token};

fn lex_all(source: &str) -> Vec<Token> {
    Lexer::new(source)
        .tokenize_all()
        .expect("source should lex")
}

fn first(source: &str) -> Token {
    Lexer::new(source).next_token().expect("source should lex")
}

fn first_of(source: &str, kind: TokKind) -> Token {
    lex_all(source)
        .into_iter()
        .find(|t| t.kind == kind)
        .unwrap_or_else(|| panic!("source {source:?} has no {kind:?} token"))
}

fn lex_err(source: &str) -> CompileError {
    Lexer::new(source)
        .tokenize_all()
        .expect_err("source should be rejected")
}

fn kinds(source: &str) -> Vec<TokKind> {
    lex_all(source).into_iter().map(|t| t.kind).collect()
}

fn lexeme(token: &Token) -> String {
    String::from_utf8(token.lexeme.clone()).expect("test lexeme is UTF-8")
}

fn assert_number(source: &str, expected_lexeme: &str, expected_value: f64) {
    let token = first_of(source, TokKind::Number);
    assert_eq!(token.kind, TokKind::Number, "source {source:?}");
    assert_eq!(lexeme(&token), expected_lexeme, "source {source:?}");
    assert_eq!(token.num_val, expected_value, "source {source:?}");
}

fn assert_string(source: &str, expected: &str) {
    let token = first_of(source, TokKind::String);
    assert_eq!(token.kind, TokKind::String, "source {source:?}");
    assert_eq!(lexeme(&token), expected, "source {source:?}");
}

fn assert_error(source: &str, expected_line: i32, expected_message: &str) {
    let err = lex_err(source);
    assert_eq!(err.line, expected_line, "source {source:?}");
    assert_eq!(err.message, expected_message, "source {source:?}");
    assert_eq!(err.chunk, "=[string]", "source {source:?}");
}

// ---------------------------------------------------------------------------
// Direct unit tests copied from the C++ suite (Module 1: lexer)
// ---------------------------------------------------------------------------

#[test]
fn module1_lexer_token_stream() {
    let source = "-- header comment\n\
                  local x: number = 0x1A_2B + 0b1010_0101\n\
                  local s = `hello {x + 1} mid {x * 2} tail`\n\
                  x += 10; x //= 3; x ..= 'z'\n";
    let tokens = lex_all(source);
    let has = |kind: TokKind| tokens.iter().any(|t| t.kind == kind);
    assert!(!tokens.is_empty());
    assert_eq!(tokens.last().map(|t| t.kind), Some(TokKind::Eof));
    assert!(tokens.last().map(|t| t.line).unwrap_or(0) >= 4);
    assert!(has(TokKind::InterpBegin));
    assert!(has(TokKind::InterpMid));
    assert!(has(TokKind::InterpEnd));
    assert!(has(TokKind::FloorDivEq));
    assert!(has(TokKind::ConcatEq));
}

#[test]
fn module1_lexer_escapes() {
    let token = first("'\\x41\\u{42}\\067\\z   \n   D'");
    assert_eq!(token.kind, TokKind::String);
    assert_eq!(lexeme(&token), "ABCD");
}

#[test]
fn module1_lexer_long_brackets() {
    let token = first("--[===[ ignored ]==] still comment ]===]\n[==[raw ]=] text]==]");
    assert_eq!(token.kind, TokKind::String);
    assert_eq!(lexeme(&token), "raw ]=] text");
    assert_eq!(token.line, 2);
}

// ---------------------------------------------------------------------------
// Conformance cases: numbers
// ---------------------------------------------------------------------------

#[test]
fn lex_int() {
    let tokens = lex_all("return 42");
    assert_eq!(
        kinds("return 42"),
        vec![TokKind::KwReturn, TokKind::Number, TokKind::Eof]
    );
    assert_eq!(lexeme(&tokens[1]), "42");
    assert_eq!(tokens[1].num_val, 42.0);
}

#[test]
fn lex_neg_int() {
    let tokens = lex_all("return -12345");
    assert_eq!(
        tokens.iter().map(|t| t.kind).collect::<Vec<_>>(),
        vec![
            TokKind::KwReturn,
            TokKind::Minus,
            TokKind::Number,
            TokKind::Eof
        ]
    );
    assert_eq!(lexeme(&tokens[2]), "12345");
    assert_eq!(tokens[2].num_val, 12345.0);
}

#[test]
fn lex_float() {
    let tokens = lex_all("return 3.5 + 0.25");
    assert_eq!(tokens[1].num_val, 3.5);
    assert_eq!(tokens[3].num_val, 0.25);
    assert_eq!(lexeme(&tokens[1]), "3.5");
    assert_eq!(lexeme(&tokens[3]), "0.25");
}

#[test]
fn lex_leading_dot() {
    let tokens = lex_all("return .5 + .25");
    assert_eq!(lexeme(&tokens[1]), ".5");
    assert_eq!(tokens[1].num_val, 0.5);
    assert_eq!(lexeme(&tokens[3]), ".25");
    assert_eq!(tokens[3].num_val, 0.25);
}

#[test]
fn lex_sci_pos() {
    assert_number("return 1.5e3", "1.5e3", 1500.0);
}

#[test]
fn lex_sci_neg() {
    assert_number("return 2500e-2", "2500e-2", 25.0);
}

#[test]
fn lex_underscores_dec() {
    let tokens = lex_all("return 1_000_000 + 2_500");
    assert_eq!(lexeme(&tokens[1]), "1_000_000");
    assert_eq!(tokens[1].num_val, 1_000_000.0);
    assert_eq!(lexeme(&tokens[3]), "2_500");
    assert_eq!(tokens[3].num_val, 2_500.0);
}

#[test]
fn lex_hex_basic() {
    let tokens = lex_all("return 0xFF + 0x10");
    assert_eq!(tokens[1].num_val, 255.0);
    assert_eq!(tokens[3].num_val, 16.0);
    assert_eq!(lexeme(&tokens[1]), "0xFF");
}

#[test]
fn lex_hex_upper() {
    let tokens = lex_all("return 0XDEAD_BEEF > 0");
    assert_eq!(tokens[1].num_val, 3_735_928_559.0);
}

#[test]
fn lex_hex_underscore() {
    assert_number("return 0x10_00", "0x1000", 4096.0);
}

#[test]
fn lex_hex_frac_exp() {
    assert_number("return 0x1.8p1", "0x1.8p1", 3.0);
}

#[test]
fn lex_bin_basic() {
    assert_number("return 0b101010", "0b101010", 42.0);
}

#[test]
fn lex_bin_underscore() {
    assert_number("return 0B1111_0000", "0B1111_0000", 240.0);
}

/// The 15 generated `lex_num_series_*` cases from the C++ suite.
#[test]
fn lex_num_series() {
    for i in 1..=15u32 {
        let source = format!("return {} + 0x{} + 0b101", i * 111, i);
        let tokens = lex_all(&source);
        let expected_hex = f64::from((i / 10) * 16 + (i % 10));
        assert_eq!(tokens[1].num_val, f64::from(i * 111), "source {source:?}");
        assert_eq!(tokens[3].num_val, expected_hex, "source {source:?}");
        assert_eq!(tokens[5].num_val, 5.0, "source {source:?}");
    }
}

#[test]
fn number_trailing_dot() {
    assert_number("1.", "1.", 1.0);
    assert_number("0.", "0.", 0.0);
}

#[test]
fn number_trailing_underscore() {
    assert_number("1_", "1_", 1.0);
    // Hex raw text drops underscores; binary and decimal keep them.
    assert_number("0x1_", "0x1", 1.0);
    assert_number("0b1_", "0b1_", 1.0);
}

#[test]
fn number_dot_dot_is_concat() {
    let tokens = lex_all("1..2");
    assert_eq!(
        tokens.iter().map(|t| t.kind).collect::<Vec<_>>(),
        vec![
            TokKind::Number,
            TokKind::Concat,
            TokKind::Number,
            TokKind::Eof
        ]
    );
    assert_eq!(tokens[0].num_val, 1.0);
    assert_eq!(tokens[2].num_val, 2.0);
}

#[test]
fn number_exponent_underscores() {
    assert_number("1e1_0", "1e1_0", 1e10);
    assert_number("1E+2", "1E+2", 100.0);
    assert_number("1e-2", "1e-2", 0.01);
}

// ---------------------------------------------------------------------------
// Conformance cases: strings, escapes and long brackets
// ---------------------------------------------------------------------------

#[test]
fn lex_str_single() {
    assert_string("return 'hello world'", "hello world");
}

#[test]
fn lex_str_double() {
    assert_string("return \"luau vm\"", "luau vm");
}

#[test]
fn lex_str_escapes() {
    let token = first_of(r#"return #('\n\t\r\\\'\"\a\b\f\v')"#, TokKind::String);
    assert_eq!(token.kind, TokKind::String);
    assert_eq!(
        token.lexeme,
        b"\n\t\r\\'\"\x07\x08\x0c\x0b".to_vec(),
        "all simple escapes"
    );
    assert_eq!(token.lexeme.len(), 10);
}

#[test]
fn lex_str_hex_esc() {
    assert_string("return '\\x41\\x42\\x43'", "ABC");
}

#[test]
fn lex_str_dec_esc() {
    assert_string("return '\\065\\066\\067'", "ABC");
}

#[test]
fn lex_str_utf8_esc_ascii() {
    assert_string("return '\\u{48}\\u{69}'", "Hi");
}

#[test]
fn lex_str_utf8_esc_multibyte() {
    let token = first_of("return #('\\u{20AC}')", TokKind::String);
    assert_eq!(token.kind, TokKind::String);
    assert_eq!(token.lexeme, vec![0xE2, 0x82, 0xAC]);
    assert_eq!(token.lexeme.len(), 3);
}

#[test]
fn lex_str_utf8_esc_four_bytes() {
    let token = first_of("'\\u{1F600}'", TokKind::String);
    assert_eq!(token.lexeme, vec![0xF0, 0x9F, 0x98, 0x80]);
}

#[test]
fn lex_str_escape_line_continuation() {
    // A backslash before a newline is an escape that yields the newline.
    assert_string("'a\\\nb'", "a\nb");
    assert_string("'a\\\r\nb'", "a\nb");
}

#[test]
fn lex_str_z_escape() {
    assert_string("return 'abc\\z   \n   def'", "abcdef");
}

#[test]
fn lex_long_str_0() {
    assert_string("return [[hello\nworld]]", "hello\nworld");
}

#[test]
fn lex_long_str_1() {
    assert_string("return [=[a [[b]] c]=]", "a [[b]] c");
}

#[test]
fn lex_long_str_3() {
    assert_string("return [===[x]=]y]===]", "x]=]y");
}

#[test]
fn lex_long_str_leading_nl() {
    let token = first_of("return #[[\nabc]]", TokKind::String);
    assert_eq!(token.kind, TokKind::String);
    assert_eq!(lexeme(&token), "abc");
}

#[test]
fn long_string_empty() {
    assert_string("[[]]", "");
}

#[test]
fn long_string_crlf_normalized() {
    assert_string("[[a\r\nb]]", "a\nb");
}

#[test]
fn long_bracket_not_long() {
    let tokens = lex_all("[=x");
    assert_eq!(
        tokens.iter().map(|t| t.kind).collect::<Vec<_>>(),
        vec![
            TokKind::LBracket,
            TokKind::Assign,
            TokKind::Ident,
            TokKind::Eof
        ]
    );
    assert_eq!(lexeme(&tokens[2]), "x");
}

#[test]
fn comment_after_bracket_is_line_comment() {
    let tokens = lex_all("--[x\nlocal y = 1");
    assert_eq!(
        tokens.iter().map(|t| t.kind).collect::<Vec<_>>(),
        vec![
            TokKind::KwLocal,
            TokKind::Ident,
            TokKind::Assign,
            TokKind::Number,
            TokKind::Eof
        ]
    );
    assert_eq!(tokens[0].line, 2);
}

// ---------------------------------------------------------------------------
// Conformance cases: comments
// ---------------------------------------------------------------------------

#[test]
fn lex_comments_line() {
    let tokens = lex_all("-- comment\nlocal x = 10 -- trailing\nreturn x");
    assert_eq!(
        tokens.iter().map(|t| t.kind).collect::<Vec<_>>(),
        vec![
            TokKind::KwLocal,
            TokKind::Ident,
            TokKind::Assign,
            TokKind::Number,
            TokKind::KwReturn,
            TokKind::Ident,
            TokKind::Eof
        ]
    );
    assert_eq!(tokens[0].line, 2);
    assert_eq!(tokens[3].num_val, 10.0);
    assert_eq!(tokens[4].line, 3);
}

#[test]
fn lex_comments_long() {
    let tokens = lex_all("--[[ multi\nline ]] local y = 20 --[==[ end ]==] return y");
    assert_eq!(
        tokens.iter().map(|t| t.kind).collect::<Vec<_>>(),
        vec![
            TokKind::KwLocal,
            TokKind::Ident,
            TokKind::Assign,
            TokKind::Number,
            TokKind::KwReturn,
            TokKind::Ident,
            TokKind::Eof
        ]
    );
    assert_eq!(tokens[3].num_val, 20.0);
}

// ---------------------------------------------------------------------------
// Conformance cases: interpolated strings
// ---------------------------------------------------------------------------

#[test]
fn lex_interp_simple() {
    let tokens = lex_all("return `plain backtick`");
    assert_eq!(
        tokens.iter().map(|t| t.kind).collect::<Vec<_>>(),
        vec![TokKind::KwReturn, TokKind::InterpSimple, TokKind::Eof]
    );
    assert_eq!(lexeme(&tokens[1]), "plain backtick");
}

#[test]
fn lex_interp_one() {
    let tokens = lex_all("local x = 7 return `val={x}!`");
    assert_eq!(
        tokens.iter().map(|t| t.kind).collect::<Vec<_>>(),
        vec![
            TokKind::KwLocal,
            TokKind::Ident,
            TokKind::Assign,
            TokKind::Number,
            TokKind::KwReturn,
            TokKind::InterpBegin,
            TokKind::Ident,
            TokKind::InterpEnd,
            TokKind::Eof
        ]
    );
    assert_eq!(lexeme(&tokens[5]), "val=");
    assert_eq!(lexeme(&tokens[7]), "!");
}

#[test]
fn lex_interp_multi() {
    let tokens = lex_all("local a, b = 'luau', 100 return `{a}:{b + 23}`");
    assert_eq!(
        tokens.iter().map(|t| t.kind).collect::<Vec<_>>(),
        vec![
            TokKind::KwLocal,
            TokKind::Ident,
            TokKind::Comma,
            TokKind::Ident,
            TokKind::Assign,
            TokKind::String,
            TokKind::Comma,
            TokKind::Number,
            TokKind::KwReturn,
            TokKind::InterpBegin,
            TokKind::Ident,
            TokKind::InterpMid,
            TokKind::Ident,
            TokKind::Plus,
            TokKind::Number,
            TokKind::InterpEnd,
            TokKind::Eof
        ]
    );
    assert_eq!(lexeme(&tokens[9]), "");
    assert_eq!(lexeme(&tokens[11]), ":");
    assert_eq!(lexeme(&tokens[15]), "");
}

#[test]
fn lex_interp_nested_table() {
    let tokens = lex_all("local t = {k = 'ok'} return `res={t['k']}`");
    assert_eq!(
        tokens.iter().map(|t| t.kind).collect::<Vec<_>>(),
        vec![
            TokKind::KwLocal,
            TokKind::Ident,
            TokKind::Assign,
            TokKind::LBrace,
            TokKind::Ident,
            TokKind::Assign,
            TokKind::String,
            TokKind::RBrace,
            TokKind::KwReturn,
            TokKind::InterpBegin,
            TokKind::Ident,
            TokKind::LBracket,
            TokKind::String,
            TokKind::RBracket,
            TokKind::InterpEnd,
            TokKind::Eof
        ]
    );
    assert_eq!(lexeme(&tokens[9]), "res=");
}

#[test]
fn lex_interp_nested_interp() {
    let tokens = lex_all("local x = 5 return `outer {`inner {x * 2}`}`");
    assert_eq!(
        tokens.iter().map(|t| t.kind).collect::<Vec<_>>(),
        vec![
            TokKind::KwLocal,
            TokKind::Ident,
            TokKind::Assign,
            TokKind::Number,
            TokKind::KwReturn,
            TokKind::InterpBegin,
            TokKind::InterpBegin,
            TokKind::Ident,
            TokKind::Star,
            TokKind::Number,
            TokKind::InterpEnd,
            TokKind::InterpEnd,
            TokKind::Eof
        ]
    );
    assert_eq!(lexeme(&tokens[5]), "outer ");
    assert_eq!(lexeme(&tokens[6]), "inner ");
}

#[test]
fn interp_brace_depth_table() {
    let tokens = lex_all("`{ {a=1} }`");
    assert_eq!(
        tokens.iter().map(|t| t.kind).collect::<Vec<_>>(),
        vec![
            TokKind::InterpBegin,
            TokKind::LBrace,
            TokKind::Ident,
            TokKind::Assign,
            TokKind::Number,
            TokKind::RBrace,
            TokKind::InterpEnd,
            TokKind::Eof
        ]
    );
    assert_eq!(lexeme(&tokens[6]), "");
}

#[test]
fn rbracket_outside_interp() {
    assert_eq!(kinds("}"), vec![TokKind::RBrace, TokKind::Eof]);
}

// ---------------------------------------------------------------------------
// Conformance cases: keywords and punctuation
// ---------------------------------------------------------------------------

#[test]
fn lex_booleans() {
    let tokens = lex_all("return tostring(true) .. ',' .. tostring(false)");
    let all = tokens.iter().map(|t| t.kind).collect::<Vec<_>>();
    assert!(all.contains(&TokKind::KwTrue));
    assert!(all.contains(&TokKind::KwFalse));
    assert_eq!(
        all,
        vec![
            TokKind::KwReturn,
            TokKind::Ident,
            TokKind::LParen,
            TokKind::KwTrue,
            TokKind::RParen,
            TokKind::Concat,
            TokKind::String,
            TokKind::Concat,
            TokKind::Ident,
            TokKind::LParen,
            TokKind::KwFalse,
            TokKind::RParen,
            TokKind::Eof
        ]
    );
}

#[test]
fn lex_nil() {
    assert_eq!(
        kinds("return tostring(nil)"),
        vec![
            TokKind::KwReturn,
            TokKind::Ident,
            TokKind::LParen,
            TokKind::KwNil,
            TokKind::RParen,
            TokKind::Eof
        ]
    );
}

#[test]
fn lex_semi_separators() {
    let tokens = lex_all("local a = 1; local b = 2;; return a + b;");
    let semis = tokens.iter().filter(|t| t.kind == TokKind::Semi).count();
    assert_eq!(semis, 4);
    assert_eq!(tokens.last().map(|t| t.kind), Some(TokKind::Eof));
}

#[test]
fn all_operator_tokens() {
    let source = "+ - * / // % ^ # & | ? ! @ += -= *= /= //= %= ^= ..= \
                  == ~= < <= > >= = -> :: ( ) { } [ ] ; : , . .. ...";
    assert_eq!(
        kinds(source),
        vec![
            TokKind::Plus,
            TokKind::Minus,
            TokKind::Star,
            TokKind::Slash,
            TokKind::FloorDiv,
            TokKind::Percent,
            TokKind::Caret,
            TokKind::Hash,
            TokKind::Amp,
            TokKind::Pipe,
            TokKind::Question,
            TokKind::Bang,
            TokKind::At,
            TokKind::PlusEq,
            TokKind::MinusEq,
            TokKind::StarEq,
            TokKind::SlashEq,
            TokKind::FloorDivEq,
            TokKind::PercentEq,
            TokKind::CaretEq,
            TokKind::ConcatEq,
            TokKind::Eq,
            TokKind::Neq,
            TokKind::Lt,
            TokKind::Le,
            TokKind::Gt,
            TokKind::Ge,
            TokKind::Assign,
            TokKind::ThinArrow,
            TokKind::ColonColon,
            TokKind::LParen,
            TokKind::RParen,
            TokKind::LBrace,
            TokKind::RBrace,
            TokKind::LBracket,
            TokKind::RBracket,
            TokKind::Semi,
            TokKind::Colon,
            TokKind::Comma,
            TokKind::Dot,
            TokKind::Concat,
            TokKind::Ellipsis,
            TokKind::Eof
        ]
    );
}

#[test]
fn all_keywords_lex() {
    let table: &[(&str, TokKind)] = &[
        ("and", TokKind::KwAnd),
        ("break", TokKind::KwBreak),
        ("continue", TokKind::KwContinue),
        ("do", TokKind::KwDo),
        ("else", TokKind::KwElse),
        ("elseif", TokKind::KwElseif),
        ("end", TokKind::KwEnd),
        ("export", TokKind::KwExport),
        ("false", TokKind::KwFalse),
        ("for", TokKind::KwFor),
        ("function", TokKind::KwFunction),
        ("if", TokKind::KwIf),
        ("in", TokKind::KwIn),
        ("local", TokKind::KwLocal),
        ("nil", TokKind::KwNil),
        ("not", TokKind::KwNot),
        ("or", TokKind::KwOr),
        ("repeat", TokKind::KwRepeat),
        ("return", TokKind::KwReturn),
        ("then", TokKind::KwThen),
        ("true", TokKind::KwTrue),
        ("type", TokKind::KwType),
        ("typeof", TokKind::KwTypeof),
        ("until", TokKind::KwUntil),
        ("while", TokKind::KwWhile),
    ];
    for &(spelling, kind) in table {
        let token = first(spelling);
        assert_eq!(token.kind, kind, "{spelling}");
        assert!(token.is_keyword(), "{spelling}");
        // Only Ident, type, typeof, export and continue carry a lexeme.
        let keeps_lexeme = matches!(
            kind,
            TokKind::KwType | TokKind::KwTypeof | TokKind::KwExport | TokKind::KwContinue
        );
        if keeps_lexeme {
            assert_eq!(lexeme(&token), spelling, "{spelling}");
        } else {
            assert!(token.lexeme.is_empty(), "{spelling}");
        }
    }
}

// ---------------------------------------------------------------------------
// Lexer mechanics
// ---------------------------------------------------------------------------

#[test]
fn peek_is_stable_and_does_not_consume() {
    let mut lexer = Lexer::new("local x = 42");
    assert_eq!(lexer.peek(0).expect("peek").kind, TokKind::KwLocal);
    assert_eq!(lexer.peek(2).expect("peek").kind, TokKind::Assign);
    assert_eq!(lexer.peek(3).expect("peek").num_val, 42.0);
    assert_eq!(lexer.peek(0).expect("peek").kind, TokKind::KwLocal);
    assert_eq!(lexer.next_token().expect("next").kind, TokKind::KwLocal);
    assert_eq!(lexer.next_token().expect("next").kind, TokKind::Ident);
    assert_eq!(lexer.next_token().expect("next").kind, TokKind::Assign);
    assert_eq!(lexer.next_token().expect("next").num_val, 42.0);
}

#[test]
fn eof_is_sticky() {
    let mut lexer = Lexer::new("");
    let first_eof = lexer.next_token().expect("eof");
    assert_eq!(first_eof.kind, TokKind::Eof);
    assert_eq!(first_eof.line, 1);
    assert_eq!(first_eof.column, 1);
    let second_eof = lexer.next_token().expect("eof");
    assert_eq!(second_eof.kind, TokKind::Eof);
    assert_eq!(second_eof.line, 1);
    assert_eq!(second_eof.column, 1);
    let all = lexer.tokenize_all().expect("eof");
    assert_eq!(all.len(), 1);
    assert_eq!(all[0].kind, TokKind::Eof);
}

#[test]
fn line_and_column_tracking() {
    let tokens = lex_all("a\r\nb");
    assert_eq!(
        (tokens[0].kind, tokens[0].line, tokens[0].column),
        (TokKind::Ident, 1, 1)
    );
    assert_eq!(
        (tokens[1].kind, tokens[1].line, tokens[1].column),
        (TokKind::Ident, 2, 1)
    );

    let tokens = lex_all("ab cd");
    assert_eq!((tokens[0].line, tokens[0].column), (1, 1));
    assert_eq!((tokens[1].line, tokens[1].column), (1, 4));

    let mut lexer = Lexer::new("a\nb");
    assert_eq!(lexer.current_line(), 1);
    assert_eq!(lexer.current_column(), 1);
    lexer.next_token().expect("a");
    lexer.next_token().expect("b");
    assert_eq!(lexer.current_line(), 2);
    assert_eq!(lexer.chunk_name(), "=[string]");
}

#[test]
fn bom_is_stripped() {
    let tokens = lex_all("\u{FEFF}return 1");
    assert_eq!(tokens[0].kind, TokKind::KwReturn);
    assert_eq!((tokens[0].line, tokens[0].column), (1, 1));
}

#[test]
fn shebang_is_stripped() {
    let tokens = lex_all("#!lua\nreturn 1");
    assert_eq!(tokens[0].kind, TokKind::KwReturn);
    assert_eq!((tokens[0].line, tokens[0].column), (2, 1));
}

#[test]
fn chunk_name_is_reported() {
    let mut lexer = Lexer::with_chunk_name("'", "=custom");
    let err = lexer.tokenize_all().expect_err("unfinished string");
    assert_eq!(err.chunk, "=custom");
    assert_eq!(err.to_string(), "=custom:1: unfinished string literal");
}

#[test]
fn source_can_be_non_utf8_bytes() {
    let tokens = Lexer::from_bytes(vec![b'"', 0xFF, b'"'], "=[string]")
        .tokenize_all()
        .expect("byte string");
    assert_eq!(tokens[0].kind, TokKind::String);
    assert_eq!(tokens[0].lexeme, vec![0xFF]);
}

#[test]
fn token_predicates() {
    let token = first("local");
    assert!(token.is(TokKind::KwLocal));
    assert!(token.is_keyword());
    assert!(!token.is(TokKind::Ident));
    let token = first("x");
    assert!(!token.is_keyword());
    assert!(token.is(TokKind::Ident));
}

#[test]
fn token_kind_names_cover_every_variant() {
    let table: &[(TokKind, &str)] = &[
        (TokKind::Eof, "<eof>"),
        (TokKind::Ident, "<ident>"),
        (TokKind::Number, "<number>"),
        (TokKind::String, "<string>"),
        (TokKind::InterpSimple, "<interp_simple>"),
        (TokKind::InterpBegin, "<interp_begin>"),
        (TokKind::InterpMid, "<interp_mid>"),
        (TokKind::InterpEnd, "<interp_end>"),
        (TokKind::KwAnd, "and"),
        (TokKind::KwBreak, "break"),
        (TokKind::KwContinue, "continue"),
        (TokKind::KwDo, "do"),
        (TokKind::KwElse, "else"),
        (TokKind::KwElseif, "elseif"),
        (TokKind::KwEnd, "end"),
        (TokKind::KwExport, "export"),
        (TokKind::KwFalse, "false"),
        (TokKind::KwFor, "for"),
        (TokKind::KwFunction, "function"),
        (TokKind::KwIf, "if"),
        (TokKind::KwIn, "in"),
        (TokKind::KwLocal, "local"),
        (TokKind::KwNil, "nil"),
        (TokKind::KwNot, "not"),
        (TokKind::KwOr, "or"),
        (TokKind::KwRepeat, "repeat"),
        (TokKind::KwReturn, "return"),
        (TokKind::KwThen, "then"),
        (TokKind::KwTrue, "true"),
        (TokKind::KwType, "type"),
        (TokKind::KwTypeof, "typeof"),
        (TokKind::KwUntil, "until"),
        (TokKind::KwWhile, "while"),
        (TokKind::Plus, "+"),
        (TokKind::Minus, "-"),
        (TokKind::Star, "*"),
        (TokKind::Slash, "/"),
        (TokKind::FloorDiv, "//"),
        (TokKind::Percent, "%"),
        (TokKind::Caret, "^"),
        (TokKind::Hash, "#"),
        (TokKind::Amp, "&"),
        (TokKind::Pipe, "|"),
        (TokKind::Question, "?"),
        (TokKind::Bang, "!"),
        (TokKind::At, "@"),
        (TokKind::PlusEq, "+="),
        (TokKind::MinusEq, "-="),
        (TokKind::StarEq, "*="),
        (TokKind::SlashEq, "/="),
        (TokKind::FloorDivEq, "//="),
        (TokKind::PercentEq, "%="),
        (TokKind::CaretEq, "^="),
        (TokKind::ConcatEq, "..="),
        (TokKind::Eq, "=="),
        (TokKind::Neq, "~="),
        (TokKind::Lt, "<"),
        (TokKind::Le, "<="),
        (TokKind::Gt, ">"),
        (TokKind::Ge, ">="),
        (TokKind::Assign, "="),
        (TokKind::ThinArrow, "->"),
        (TokKind::ColonColon, "::"),
        (TokKind::LParen, "("),
        (TokKind::RParen, ")"),
        (TokKind::LBrace, "{"),
        (TokKind::RBrace, "}"),
        (TokKind::LBracket, "["),
        (TokKind::RBracket, "]"),
        (TokKind::Semi, ";"),
        (TokKind::Colon, ":"),
        (TokKind::Comma, ","),
        (TokKind::Dot, "."),
        (TokKind::Concat, ".."),
        (TokKind::Ellipsis, "..."),
    ];
    for &(kind, name) in table {
        assert_eq!(token_kind_name(kind), name, "{kind:?}");
    }
    // The keyword range is contiguous, exactly as in the C++ enum.
    let keywords: &[TokKind] = &[
        TokKind::KwAnd,
        TokKind::KwBreak,
        TokKind::KwContinue,
        TokKind::KwDo,
        TokKind::KwElse,
        TokKind::KwElseif,
        TokKind::KwEnd,
        TokKind::KwExport,
        TokKind::KwFalse,
        TokKind::KwFor,
        TokKind::KwFunction,
        TokKind::KwIf,
        TokKind::KwIn,
        TokKind::KwLocal,
        TokKind::KwNil,
        TokKind::KwNot,
        TokKind::KwOr,
        TokKind::KwRepeat,
        TokKind::KwReturn,
        TokKind::KwThen,
        TokKind::KwTrue,
        TokKind::KwType,
        TokKind::KwTypeof,
        TokKind::KwUntil,
        TokKind::KwWhile,
    ];
    for &kind in keywords {
        let token = Token {
            kind,
            ..Token::default()
        };
        assert!(token.is_keyword(), "{kind:?}");
    }
    for kind in [TokKind::Eof, TokKind::Ident, TokKind::Number, TokKind::Plus] {
        let token = Token {
            kind,
            ..Token::default()
        };
        assert!(!token.is_keyword(), "{kind:?}");
    }
}

// ---------------------------------------------------------------------------
// Error paths from clvm_lexer.cpp
// ---------------------------------------------------------------------------

#[test]
fn err_unfinished_string() {
    assert_error("'abc", 1, "unfinished string literal");
    assert_error("\"abc", 1, "unfinished string literal");
}

#[test]
fn err_unfinished_string_escape() {
    assert_error("'abc\\", 1, "unfinished string escape");
}

#[test]
fn err_unfinished_long_string() {
    assert_error("[[abc", 1, "unfinished long string");
    assert_error("[=[abc", 1, "unfinished long string");
}

#[test]
fn err_unfinished_long_comment() {
    assert_error("--[[abc", 1, "unfinished long comment");
    assert_error("--[==[abc", 1, "unfinished long comment");
}

#[test]
fn err_invalid_escape() {
    assert_error("'\\q'", 1, "invalid escape sequence '\\q'");
}

#[test]
fn err_decimal_escape_too_large() {
    assert_error("'\\256'", 1, "decimal escape sequence too large");
}

#[test]
fn err_hex_escape_short() {
    assert_error("'\\x4'", 1, "hexadecimal escape expected two hex digits");
    assert_error("'\\xG1'", 1, "hexadecimal escape expected two hex digits");
}

#[test]
fn err_unicode_missing_brace() {
    assert_error("'\\u42'", 1, "missing '{' in \\u{...} escape");
}

#[test]
fn err_unicode_invalid_digit() {
    assert_error("'\\u{4G}'", 1, "invalid hex digit in \\u{...} escape");
}

#[test]
fn err_unicode_too_large() {
    assert_error("'\\u{110000}'", 1, "UTF-8 escape value too large");
}

#[test]
fn err_unicode_too_many_digits() {
    assert_error("'\\u{000000001}'", 1, "UTF-8 escape value too large");
}

#[test]
fn err_unicode_empty() {
    assert_error("'\\u{}'", 1, "malformed \\u{...} escape");
}

#[test]
fn err_unicode_unterminated() {
    assert_error("'\\u{41", 1, "malformed \\u{...} escape");
}

#[test]
fn err_interp_unicode_out_of_range() {
    // The interpolated variants only validate the codepoint in appendUtf8.
    assert_error(
        "`\\u{110000}`",
        1,
        "UTF-8 codepoint out of range in \\u{...}",
    );
}

#[test]
fn err_interp_unicode_invalid_digit() {
    assert_error("`\\u{4G}`", 1, "invalid hex digit in \\u{...}");
}

#[test]
fn err_hex_malformed_empty() {
    assert_error("0x", 1, "malformed hexadecimal number");
}

#[test]
fn err_hex_malformed_dot() {
    assert_error("0x.", 1, "malformed hexadecimal number");
}

#[test]
fn err_hex_exponent_missing_digits() {
    assert_error("0x1p", 1, "malformed binary exponent in hex number");
    assert_error("0x1p+", 1, "malformed binary exponent in hex number");
}

#[test]
fn err_binary_no_digits() {
    assert_error("0b", 1, "malformed binary number literal");
}

#[test]
fn err_binary_malformed() {
    assert_error("0b102", 1, "malformed binary number literal");
    assert_error("0b1a", 1, "malformed binary number literal");
}

#[test]
fn err_exponent_missing_digits() {
    assert_error("1e", 1, "malformed exponent in number literal");
    assert_error("1e+", 1, "malformed exponent in number literal");
    assert_error("1e_", 1, "malformed exponent in number literal");
}

#[test]
fn err_number_trailing_alpha() {
    assert_error("123abc", 1, "malformed number literal");
    assert_error("0x1z", 1, "malformed number literal");
}

#[test]
fn err_tilde() {
    assert_error("~", 1, "unexpected '~' (expected '~=')");
    assert_error("~x", 1, "unexpected '~' (expected '~=')");
}

#[test]
fn err_unexpected_character() {
    assert_error("$", 1, "unexpected character '$'");
}

#[test]
fn err_double_brace_in_interp() {
    assert_error(
        "`a{{b}`",
        1,
        "double brace '{{' is not allowed in interpolated string",
    );
    assert_error(
        "`{x} a{{b}`",
        1,
        "double brace '{{' is not allowed in interpolated string",
    );
}

#[test]
fn err_unfinished_interp() {
    assert_error("`abc", 1, "unfinished interpolated string");
}

#[test]
fn err_unfinished_interp_escape() {
    assert_error("`a\\", 1, "unfinished escape in interpolated string");
}

#[test]
fn err_newline_in_strings() {
    let mut lexer = Lexer::new("'a\nb'");
    let err = lexer.tokenize_all().expect_err("newline in string");
    assert_eq!(err.line, 1);
    assert_eq!(err.message, "unfinished string literal");

    let mut lexer = Lexer::new("`a\nb`");
    let err = lexer.tokenize_all().expect_err("newline in interp");
    assert_eq!(err.line, 1);
    assert_eq!(err.message, "unfinished interpolated string");
}

#[test]
fn err_line_numbers_follow_source() {
    let mut lexer = Lexer::new("local a = 1\nlocal b = 2\n$\n");
    let err = lexer.tokenize_all().expect_err("bad char");
    assert_eq!(err.line, 3);
    assert_eq!(err.message, "unexpected character '$'");
}

// ---------------------------------------------------------------------------
// Additional hex-float branches (strtod path)
// ---------------------------------------------------------------------------

#[test]
fn hex_float_without_dot_with_exponent() {
    assert_number("0x1p3", "0x1p3", 8.0);
    assert_number("0x1P+3", "0x1P+3", 8.0);
    assert_number("0x1p-3", "0x1p-3", 0.125);
}

#[test]
fn hex_float_leading_dot() {
    assert_number("0x.8p1", "0x.8p1", 1.0);
    assert_number("0x.8", "0x.8", 0.5);
}

#[test]
fn hex_float_trailing_dot() {
    assert_number("0x1.", "0x1.", 1.0);
    assert_number("0x1.p2", "0x1.p2", 4.0);
}

#[test]
fn hex_float_max_finite() {
    assert_number("0x1.fffffffffffffp1023", "0x1.fffffffffffffp1023", f64::MAX);
}

#[test]
fn hex_float_subnormal_and_ties() {
    assert_number("0x1p-1074", "0x1p-1074", f64::from_bits(1));
    assert_number("0x1p-1075", "0x1p-1075", 0.0);
    assert_number("0x1.8p-1074", "0x1.8p-1074", f64::from_bits(2));
    assert_number("0x1.8p-1075", "0x1.8p-1075", f64::from_bits(1));
    assert_number(
        "0x0.0000000000001p-1022",
        "0x0.0000000000001p-1022",
        f64::from_bits(1),
    );
}

#[test]
fn hex_float_rounds_up_to_min_normal() {
    // Exactly halfway between the largest subnormal and the min normal; ties
    // to even rounds up to the min normal.
    assert_number(
        "0x1.fffffffffffffp-1023",
        "0x1.fffffffffffffp-1023",
        f64::MIN_POSITIVE,
    );
}

#[test]
fn hex_float_overflow() {
    assert_number("0x1p1024", "0x1p1024", f64::INFINITY);
}

#[test]
fn hex_integer_wraps_like_cpp_u64() {
    let token = first("0xFFFFFFFFFFFFFFFFF");
    assert_eq!(token.num_val, u64::MAX as f64);
}

#[test]
fn binary_integer_wraps_like_cpp_u64() {
    let source = format!("0b{}", "1".repeat(65));
    let token = first(&source);
    assert_eq!(token.num_val, u64::MAX as f64);
}
