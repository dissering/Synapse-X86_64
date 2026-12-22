//! End-to-end tests for the string, bit32, utf8, os, buffer, vector and debug
//! libraries registered by `str_ext::open_string_and_ext_libs`.

use clvm_core::Value;
use clvm_stdlib::open_standard_libraries;
use clvm_vm::HostVM;

/// Run `source` on a fresh VM with the standard library open.
fn eval(source: &str) -> (HostVM, Vec<Value>) {
    let mut vm = HostVM::new();
    open_standard_libraries(vm.state_mut());
    let res = vm.eval_string(source, "=test", &[]);
    assert!(res.ok, "eval failed for `{source}`: {}", res.error_message);
    (vm, res.values)
}

/// First result rendered as text.
fn eval_str(source: &str) -> String {
    let (vm, vals) = eval(source);
    let v = *vals.first().expect("a result");
    match v {
        Value::String(r) => {
            String::from_utf8_lossy(vm.state().string_bytes(r).unwrap()).into_owned()
        }
        Value::Number(n) => clvm_core::format_number(n),
        Value::Nil => "nil".to_string(),
        Value::Boolean(b) => b.to_string(),
        other => vm.state().plain_to_string(other),
    }
}

/// First result as raw bytes (for binary string results).
fn eval_bytes(source: &str) -> Vec<u8> {
    let (vm, vals) = eval(source);
    match vals.first() {
        Some(Value::String(r)) => vm.state().string_bytes(*r).unwrap().to_vec(),
        other => panic!("expected a string from `{source}`, got {other:?}"),
    }
}

/// First result as a number.
fn eval_num(source: &str) -> f64 {
    let (_vm, vals) = eval(source);
    match vals.first() {
        Some(Value::Number(n)) => *n,
        other => panic!("expected a number from `{source}`, got {other:?}"),
    }
}

/// Run `source` expecting a runtime error; return its message.
fn eval_err(source: &str) -> String {
    let mut vm = HostVM::new();
    open_standard_libraries(vm.state_mut());
    let res = vm.eval_string(source, "=test", &[]);
    assert!(!res.ok, "expected an error from `{source}`");
    // `runtimeError` prefixes "<source>:<line>: " at level 1.
    let msg = res.error_message;
    if let Some(pos) = msg.find(": ") {
        let head = &msg[..pos];
        if head
            .rsplit(':')
            .next()
            .is_some_and(|line| !line.is_empty() && line.bytes().all(|b| b.is_ascii_digit()))
        {
            return msg[pos + 2..].to_string();
        }
    }
    msg
}

// ============================================================================
// string library
// ============================================================================

#[test]
fn string_basics() {
    assert_eq!(eval_num(r#"return string.len("hello")"#), 5.0);
    assert_eq!(eval_num(r#"return string.len(12345)"#), 5.0);
    assert_eq!(eval_str(r#"return string.upper("aBc")"#), "ABC");
    assert_eq!(eval_str(r#"return string.lower("aBc")"#), "abc");
    assert_eq!(eval_str(r#"return string.reverse("abc")"#), "cba");
    assert_eq!(eval_str(r#"return string.sub("abcdef", 2, 4)"#), "bcd");
    assert_eq!(eval_str(r#"return string.sub("abcdef", -3)"#), "def");
    assert_eq!(eval_str(r#"return string.sub("abcdef", 4, 2)"#), "");
    assert_eq!(eval_str(r#"return string.sub("abcdef", 0, 100)"#), "abcdef");
}

#[test]
fn string_byte_char() {
    assert_eq!(eval_num(r#"return string.byte("A")"#), 65.0);
    assert_eq!(eval_num(r#"return string.byte("abc", 2)"#), 98.0);
    assert_eq!(eval_num(r#"return string.byte("abc", -1)"#), 99.0);
    assert_eq!(eval_str(r#"return string.char(72, 105)"#), "Hi");
    assert_eq!(
        eval_err(r#"return string.char(256)"#),
        "bad argument #1 to 'string.char' (invalid value)"
    );
    // Multiple byte results.
    let (_vm, vals) = eval(r#"return string.byte("abc", 1, 3)"#);
    let nums: Vec<f64> = vals
        .iter()
        .map(|v| match v {
            Value::Number(n) => *n,
            _ => panic!("expected numbers"),
        })
        .collect();
    assert_eq!(nums, vec![97.0, 98.0, 99.0]);
}

#[test]
fn string_rep_split() {
    assert_eq!(eval_str(r#"return string.rep("ab", 3)"#), "ababab");
    assert_eq!(eval_str(r#"return string.rep("ab", 3, "-")"#), "ab-ab-ab");
    assert_eq!(eval_str(r#"return string.rep("ab", 0)"#), "");
    assert_eq!(
        eval_err(r#"return string.rep("ab", 1.5)"#),
        "bad argument #2 to 'string.rep' (number has no integer representation)"
    );
    assert_eq!(
        eval_err(r#"return string.rep("ab", 1e18)"#),
        "resulting string too large"
    );
    assert_eq!(eval_num(r#"return #string.split("a,b,c")"#), 3.0);
    assert_eq!(eval_str(r#"return string.split("a,b,c")[2]"#), "b");
    assert_eq!(eval_str(r#"return string.split("a|b", "|")[1]"#), "a");
    assert_eq!(eval_num(r#"return #string.split("abc", "")"#), 3.0);
    assert_eq!(eval_str(r#"return string.split("abc", "")[2]"#), "b");
    assert_eq!(eval_num(r#"return #string.split("")"#), 1.0);
}

#[test]
fn string_find_plain_and_pattern() {
    assert_eq!(eval_num(r#"return (string.find("hello", "ll"))"#), 3.0);
    assert_eq!(
        eval_num(r#"return (select(2, string.find("hello", "ll")))"#),
        4.0
    );
    assert_eq!(eval_str(r#"return string.find("hello", "zz")"#), "nil");
    assert_eq!(eval_num(r#"return (string.find("hello", "l", 4))"#), 4.0);
    // Pattern path.
    assert_eq!(eval_num(r#"return (string.find("abc123", "%d+"))"#), 4.0);
    assert_eq!(
        eval_num(r#"return (select(2, string.find("abc123", "%d+")))"#),
        6.0
    );
    // Captures appended after the two positions.
    assert_eq!(
        eval_str(r#"return (select(3, string.find("key=val", "(%w+)=(%w+)")))"#),
        "key"
    );
    assert_eq!(
        eval_str(r#"return (select(4, string.find("key=val", "(%w+)=(%w+)")))"#),
        "val"
    );
    // Anchored.
    assert_eq!(eval_str(r#"return string.find("abc", "^b")"#), "nil");
    assert_eq!(eval_num(r#"return (string.find("abc", "^ab"))"#), 1.0);
    // Empty pattern.
    assert_eq!(eval_num(r#"return (string.find("abc", ""))"#), 1.0);
    assert_eq!(
        eval_num(r#"return (select(2, string.find("abc", "")))"#),
        0.0
    );
}

#[test]
fn string_match() {
    assert_eq!(
        eval_str(r#"return string.match("hello 42 world", "%d+")"#),
        "42"
    );
    assert_eq!(eval_str(r#"return string.match("abc", "(a)(b)(c)")"#), "a");
    assert_eq!(
        eval_str(r#"return select(3, string.match("abc", "(a)(b)(c)"))"#),
        "c"
    );
    assert_eq!(eval_str(r#"return string.match("abc", "()b()")"#), "2");
    assert_eq!(eval_str(r#"return string.match("abc", "^b")"#), "nil");
    assert_eq!(eval_str(r#"return string.match("x", ".-")"#), "");
    assert_eq!(eval_str(r#"return string.match("[]]", "%[(.*)%]")"#), "]");
}

#[test]
fn string_pattern_engine() {
    // Classes, sets, ranges and balanced matches.
    assert_eq!(eval_str(r#"return string.match("abc", "[a-c]+")"#), "abc");
    assert_eq!(eval_str(r#"return string.match("abc", "[^a]+")"#), "bc");
    assert_eq!(
        eval_str(r#"return string.match("(a(b)c)", "%b()")"#),
        "(a(b)c)"
    );
    assert_eq!(eval_str(r#"return string.match("hello", "()ll()")"#), "3");
    assert_eq!(eval_str(r#"return string.match("aaa", "a-")"#), "");
    assert_eq!(
        eval_str(r#"return string.match("abcabc", "(abc)%1")"#),
        "abc"
    );
    assert_eq!(eval_str(r#"return string.match("abc", ".-$")"#), "abc");
    assert_eq!(eval_str(r#"return string.match("  x", "%s*x")"#), "  x");
    // %f frontier.
    assert_eq!(
        eval_str(r#"return string.match("THE (quick) fox", "%f[%a]%a+")"#),
        "THE"
    );
    // Dot, complement sets and upper-case classes.
    assert_eq!(eval_str(r#"return string.match("a1", "a.")"#), "a1");
    assert_eq!(eval_str(r#"return string.match("a1", "%A")"#), "1");
}

#[test]
fn string_pattern_errors() {
    assert_eq!(
        eval_err(r#"return string.find("a", "%")"#),
        "malformed pattern (ends with '%')"
    );
    assert_eq!(
        eval_err(r#"return string.find("a", "[abc")"#),
        "malformed pattern (missing ']')"
    );
    assert_eq!(
        eval_err(r#"return string.find("a", "%b")"#),
        "malformed pattern (missing arguments to '%b')"
    );
    assert_eq!(
        eval_err(r#"return string.find("a", "%f")"#),
        "missing '[' after '%f' in pattern"
    );
    assert_eq!(
        eval_err(r#"return string.match("a", "%2")"#),
        "invalid capture index %2"
    );
    assert_eq!(
        eval_err(r#"return string.match("a", "(a")"#),
        "unfinished capture"
    );
}

#[test]
fn string_gmatch() {
    assert_eq!(
        eval_str(
            r#"
            local out = {}
            for w in string.gmatch("one two three", "%a+") do out[#out + 1] = w end
            return table.concat(out, "|")
            "#
        ),
        "one|two|three"
    );
    assert_eq!(
        eval_str(
            r#"
            local out = {}
            for k, v in string.gmatch("a=1,b=2", "(%w+)=(%w+)") do out[#out + 1] = k .. v end
            return table.concat(out, ",")
            "#
        ),
        "a1,b2"
    );
    // Empty matches still advance the cursor.
    assert_eq!(
        eval_num(
            r#"
            local n = 0
            for _ in string.gmatch("abc", "") do n = n + 1 end
            return n
            "#
        ),
        4.0
    );
}

#[test]
fn string_gsub() {
    assert_eq!(
        eval_str(r#"return string.gsub("hello", "l", "L")"#),
        "heLLo"
    );
    assert_eq!(
        eval_num(r#"return (select(2, string.gsub("hello", "l", "L")))"#),
        2.0
    );
    assert_eq!(
        eval_str(r#"return (string.gsub("abc", "%w", "%0%0"))"#),
        "aabbcc"
    );
    assert_eq!(
        eval_str(r#"return (string.gsub("abc", "(a)", "[%1]"))"#),
        "[a]bc"
    );
    assert_eq!(
        eval_str(r#"return (string.gsub("abc", "%w", function(c) return string.upper(c) end))"#),
        "ABC"
    );
    assert_eq!(
        eval_str(r#"return (string.gsub("a b", "%w", {a = "A", b = "B"}))"#),
        "A B"
    );
    assert_eq!(
        eval_str(r#"return (string.gsub("abc", ".", {x = 1}))"#),
        "abc"
    );
    assert_eq!(
        eval_str(r#"return (string.gsub("abc", "", "-"))"#),
        "-a-b-c-"
    );
    assert_eq!(
        eval_num(r#"return (select(2, string.gsub("aaa", "a", "b", 2)))"#),
        2.0
    );
    assert_eq!(eval_str(r#"return (string.gsub("aaa", "^a", "b"))"#), "baa");
    assert_eq!(
        eval_err(r#"return string.gsub("a", "a", "%")"#),
        "invalid use of '%' in replacement string"
    );
    assert_eq!(
        eval_err(r#"return string.gsub("a", "a", "%q")"#),
        "invalid use of '%' in replacement string"
    );
    assert_eq!(
        eval_err(r#"return string.gsub("a", "a")"#),
        "missing argument #3 to 'string.gsub'"
    );
    assert_eq!(
        eval_err(r#"return string.gsub("a", "a", true)"#),
        "bad argument #3 to 'string.gsub' (string/function/table expected)"
    );
}

#[test]
fn string_format_numbers() {
    assert_eq!(eval_str(r#"return string.format("%d", 42)"#), "42");
    assert_eq!(eval_str(r#"return string.format("%i", -7)"#), "-7");
    assert_eq!(eval_str(r#"return string.format("%5d", 42)"#), "   42");
    assert_eq!(eval_str(r#"return string.format("%-5d|", 42)"#), "42   |");
    assert_eq!(eval_str(r#"return string.format("%05d", 42)"#), "00042");
    assert_eq!(eval_str(r#"return string.format("%+d", 42)"#), "+42");
    assert_eq!(eval_str(r#"return string.format("% d", 42)"#), " 42");
    assert_eq!(eval_str(r#"return string.format("%.3d", 7)"#), "007");
    assert_eq!(eval_str(r#"return string.format("%8.3d", 7)"#), "     007");
    assert_eq!(eval_str(r#"return string.format("%x", 255)"#), "ff");
    assert_eq!(eval_str(r#"return string.format("%X", 255)"#), "FF");
    assert_eq!(eval_str(r#"return string.format("%#x", 255)"#), "0xff");
    assert_eq!(eval_str(r#"return string.format("%#o", 8)"#), "010");
    assert_eq!(eval_str(r#"return string.format("%o", 8)"#), "10");
    assert_eq!(eval_str(r#"return string.format("%u", 3)"#), "3");
    assert_eq!(eval_str(r#"return string.format("%d", "12")"#), "12");
    assert_eq!(eval_str(r#"return string.format("%d", 3.9)"#), "3");
    assert_eq!(eval_str(r#"return string.format("%d", -3.9)"#), "-3");
}

#[test]
fn string_format_floats() {
    assert_eq!(eval_str(r#"return string.format("%f", 1.5)"#), "1.500000");
    assert_eq!(eval_str(r#"return string.format("%.2f", 1.005)"#), "1.00");
    assert_eq!(eval_str(r#"return string.format("%.2f", 2.675)"#), "2.67");
    assert_eq!(
        eval_str(r#"return string.format("%8.2f", 1.5)"#),
        "    1.50"
    );
    assert_eq!(
        eval_str(r#"return string.format("%-8.2f|", 1.5)"#),
        "1.50    |"
    );
    assert_eq!(
        eval_str(r#"return string.format("%08.2f", 1.5)"#),
        "00001.50"
    );
    assert_eq!(
        eval_str(r#"return string.format("%e", 1234.5)"#),
        "1.234500e+03"
    );
    assert_eq!(
        eval_str(r#"return string.format("%.2e", 0.000123)"#),
        "1.23e-04"
    );
    assert_eq!(
        eval_str(r#"return string.format("%E", 1234.5)"#),
        "1.234500E+03"
    );
    assert_eq!(eval_str(r#"return string.format("%g", 1234.5)"#), "1234.5");
    assert_eq!(
        eval_str(r#"return string.format("%g", 100000.0)"#),
        "100000"
    );
    assert_eq!(
        eval_str(r#"return string.format("%g", 1000000.0)"#),
        "1e+06"
    );
    assert_eq!(
        eval_str(r#"return string.format("%.3g", 0.0001234)"#),
        "0.000123"
    );
    assert_eq!(eval_str(r#"return string.format("%G", 1e20)"#), "1E+20");
    assert_eq!(eval_str(r#"return string.format("%g", 0.5)"#), "0.5");
}

#[test]
fn string_format_misc() {
    assert_eq!(eval_str(r#"return string.format("%s", "hi")"#), "hi");
    assert_eq!(eval_str(r#"return string.format("%s", 42)"#), "42");
    assert_eq!(eval_str(r#"return string.format("%s", true)"#), "true");
    assert_eq!(
        eval_str(r#"return string.format("%10s|", "hi")"#),
        "        hi|"
    );
    assert_eq!(
        eval_str(r#"return string.format("%-10s|", "hi")"#),
        "hi        |"
    );
    assert_eq!(eval_str(r#"return string.format("%.1s", "hi")"#), "h");
    assert_eq!(eval_str(r#"return string.format("%c", 65)"#), "A");
    assert_eq!(
        eval_str(r#"return string.format("%q", "a\"b\nc")"#),
        "\"a\\\"b\\\nc\""
    );
    assert_eq!(
        eval_str(r#"return string.format("%q", "a\0b")"#),
        "\"a\\000b\""
    );
    assert_eq!(eval_str(r#"return string.format("%%")"#), "%");
    assert_eq!(eval_str(r#"return string.format("a%%b")"#), "a%b");
    assert_eq!(
        eval_err(r#"return string.format("%d")"#),
        "missing argument to 'string.format'"
    );
    assert_eq!(
        eval_err(r#"return string.format("%")"#),
        "invalid format string (unfinished specifier)"
    );
    assert_eq!(
        eval_err(r#"return string.format("%y", 1)"#),
        "invalid option '%y' to 'format'"
    );
}

#[test]
fn string_pack_unpack() {
    assert_eq!(
        eval_bytes(r#"return string.pack("i4", 1)"#),
        b"\x01\x00\x00\x00"
    );
    assert_eq!(
        eval_num(r#"return (string.unpack("i4", string.pack("i4", -2)))"#),
        -2.0
    );
    assert_eq!(
        eval_num(r#"return (string.unpack("<i2", string.pack("<i2", 258)))"#),
        258.0
    );
    assert_eq!(
        eval_num(r#"return (string.unpack(">i2", string.pack(">i2", 258)))"#),
        258.0
    );
    assert_eq!(eval_bytes(r#"return string.pack(">i2", 258)"#), b"\x01\x02");
    assert_eq!(eval_bytes(r#"return string.pack("<i2", 258)"#), b"\x02\x01");
    assert_eq!(eval_num(r#"return string.packsize("i4i2")"#), 6.0);
    assert_eq!(eval_num(r#"return string.packsize("<dj")"#), 16.0);
    assert_eq!(eval_num(r#"return string.packsize("c5")"#), 5.0);
    // Unpack returns the final position as well.
    assert_eq!(
        eval_num(r#"return (select(2, string.unpack("i4", string.pack("i4", 7))))"#),
        5.0
    );
    assert_eq!(
        eval_bytes(r#"return (string.unpack("z", "hi\0rest"))"#),
        b"hi"
    );
    assert_eq!(
        eval_num(r#"return (select(2, string.unpack("s", string.pack("s", "abc"))))"#),
        8.0
    );
    assert_eq!(
        eval_err(r#"return string.unpack("i4", "ab")"#),
        "data string too short in 'string.unpack'"
    );
    assert_eq!(
        eval_err(r#"return string.unpack("z", "abc")"#),
        "unfinished string for format 'z'"
    );
    assert_eq!(
        eval_err(r#"return string.pack("q", 1)"#),
        "invalid format option 'q' in string.pack"
    );
    assert_eq!(
        eval_err(r#"return string.packsize("s")"#),
        "variable-length format in 'string.packsize'"
    );
}

// ============================================================================
// bit32
// ============================================================================

#[test]
fn bit32_ops() {
    assert_eq!(eval_num(r#"return bit32.bnot(0)"#), 4294967295.0);
    assert_eq!(eval_num(r#"return bit32.band(0xF0, 0x3C)"#), 0x30 as f64);
    assert_eq!(eval_num(r#"return bit32.bor(1, 2, 4)"#), 7.0);
    assert_eq!(eval_num(r#"return bit32.bxor(5, 3)"#), 6.0);
    assert_eq!(eval_str(r#"return bit32.btest(1, 3)"#), "true");
    assert_eq!(eval_str(r#"return bit32.btest(1, 2)"#), "false");
    assert_eq!(eval_num(r#"return bit32.lshift(1, 4)"#), 16.0);
    assert_eq!(eval_num(r#"return bit32.rshift(16, 4)"#), 1.0);
    assert_eq!(eval_num(r#"return bit32.lshift(1, -4)"#), 0.0);
    assert_eq!(eval_num(r#"return bit32.rshift(1, 33)"#), 0.0);
    assert_eq!(
        eval_num(r#"return bit32.arshift(0x80000000, 1)"#),
        3221225472.0
    );
    assert_eq!(
        eval_num(r#"return bit32.arshift(0x80000000, 31)"#),
        4294967295.0
    );
    assert_eq!(eval_num(r#"return bit32.lrotate(1, 1)"#), 2.0);
    assert_eq!(eval_num(r#"return bit32.rrotate(1, 1)"#), 2147483648.0);
    assert_eq!(eval_num(r#"return bit32.extract(0xF0, 4, 4)"#), 15.0);
    assert_eq!(eval_num(r#"return bit32.replace(0, 0xF, 4, 4)"#), 240.0);
    assert_eq!(eval_num(r#"return bit32.countlz(1)"#), 31.0);
    assert_eq!(eval_num(r#"return bit32.countrz(8)"#), 3.0);
    assert_eq!(
        eval_num(r#"return bit32.byteswap(0x12345678)"#),
        0x78563412 as f64
    );
    assert_eq!(
        eval_err(r#"return bit32.extract(0, 31, 2)"#),
        "bit32.extract field/width out of range"
    );
    assert_eq!(
        eval_err(r#"return bit32.replace(0, 0, 0, 33)"#),
        "bit32.replace field/width out of range"
    );
}

// ============================================================================
// utf8
// ============================================================================

#[test]
fn utf8_ops() {
    assert_eq!(
        eval_bytes(r#"return utf8.char(65, 0x20AC)"#),
        b"A\xE2\x82\xAC"
    );
    assert_eq!(eval_num(r#"return utf8.len("h\u{e9}llo")"#), 5.0);
    assert_eq!(eval_str(r#"return utf8.len("h\255llo")"#), "nil");
    assert_eq!(eval_num(r#"return select(2, utf8.len("h\255llo"))"#), 2.0);
    assert_eq!(eval_num(r#"return utf8.codepoint("\u{20AC}")"#), 8364.0);
    assert_eq!(
        eval_num(r#"return select(2, utf8.codepoint("ab", 1, 2))"#),
        98.0
    );
    assert_eq!(eval_num(r#"return utf8.offset("h\u{e9}llo", 2)"#), 2.0);
    assert_eq!(eval_num(r#"return utf8.offset("h\u{e9}llo", -1)"#), 6.0);
    assert_eq!(eval_num(r#"return utf8.offset("h\u{e9}llo", 0, 3)"#), 2.0);
    assert_eq!(eval_str(r#"return utf8.offset("abc", 9)"#), "nil");
    assert_eq!(
        eval_err(r#"return utf8.codepoint("\255")"#),
        "invalid UTF-8 code"
    );
    assert_eq!(
        eval_bytes(r#"return utf8.charpattern"#),
        b"[\x00-\x7F\xC2-\xF4][\x80-\xBF]*"
    );
    // utf8.codes iterates (position, codepoint).
    assert_eq!(
        eval_str(
            r#"
            local out = {}
            for p, cp in utf8.codes("a\u{20AC}") do out[#out + 1] = p .. ":" .. cp end
            return table.concat(out, ",")
            "#
        ),
        "1:97,2:8364"
    );
}

// ============================================================================
// os
// ============================================================================

#[test]
fn os_ops() {
    assert_eq!(eval_num(r#"return os.difftime(10, 3)"#), 7.0);
    assert_eq!(eval_num(r#"return os.difftime(10)"#), 10.0);
    assert_eq!(
        eval_str(r#"return os.date("!%Y-%m-%d %H:%M:%S", 0)"#),
        "1970-01-01 00:00:00"
    );
    assert_eq!(
        eval_str(r#"return os.date("!%a %A %b %B", 0)"#),
        "Thu Thursday Jan January"
    );
    assert_eq!(eval_str(r#"return os.date("!%j %p %y", 0)"#), "001 AM 70");
    assert_eq!(
        eval_str(r#"return os.date("!%c", 0)"#),
        "Thu Jan  1 00:00:00 1970"
    );
    assert_eq!(eval_str(r#"return os.date("!*t", 86400).day"#), "2");
    assert_eq!(eval_num(r#"return os.date("!*t", 86400).month"#), 1.0);
    assert_eq!(eval_num(r#"return os.date("!*t", 86400).year"#), 1970.0);
    assert_eq!(eval_num(r#"return os.date("!*t", 86400).hour"#), 0.0);
    assert_eq!(eval_num(r#"return os.date("!*t", 86400).wday"#), 6.0);
    // os.time over a date table round-trips through the local zone.
    assert_eq!(
        eval_num(r#"return os.time(os.date("*t", 946684800))"#),
        946_684_800.0
    );
    assert_eq!(
        eval_err(r#"return os.time{}"#),
        "field 'year' missing in date table"
    );
    assert!(eval_num(r#"return os.clock()"#) >= 0.0);
    assert!(eval_num(r#"return os.time()"#) > 1_700_000_000.0);
}

// ============================================================================
// buffer
// ============================================================================

#[test]
fn buffer_ops() {
    assert_eq!(
        eval_num(r#"local b = buffer.create(8); return buffer.len(b)"#),
        8.0
    );
    assert_eq!(
        eval_str(r#"local b = buffer.fromstring("hi"); return buffer.tostring(b)"#),
        "hi"
    );
    assert_eq!(
        eval_num(
            r#"
            local b = buffer.create(8)
            buffer.writei32(b, 0, -123456)
            return buffer.readi32(b, 0)
            "#
        ),
        -123456.0
    );
    assert_eq!(
        eval_num(
            r#"local b = buffer.create(4); buffer.writeu8(b, 1, 200); return buffer.readu8(b, 1)"#
        ),
        200.0
    );
    assert_eq!(
        eval_num(
            r#"local b = buffer.create(8); buffer.writef64(b, 0, 1.5); return buffer.readf64(b, 0)"#
        ),
        1.5
    );
    assert_eq!(
        eval_str(
            r#"local b = buffer.create(4); buffer.writestring(b, 0, "abcd"); return buffer.readstring(b, 1, 2)"#
        ),
        "bc"
    );
    assert_eq!(
        eval_str(r#"local b = buffer.create(4); buffer.fill(b, 0, 65); return buffer.tostring(b)"#),
        "AAAA"
    );
    assert_eq!(
        eval_bytes(
            r#"
            local a = buffer.fromstring("abcd")
            local b = buffer.create(4)
            buffer.copy(b, 0, a, 1, 2)
            return buffer.tostring(b)
            "#
        ),
        b"bc\x00\x00"
    );
    assert_eq!(
        eval_num(
            r#"local b = buffer.create(4); buffer.writebits(b, 0, 8, 0xA5); return buffer.readbits(b, 0, 8)"#
        ),
        0xA5 as f64
    );
    assert_eq!(
        eval_num(
            r#"local b = buffer.create(12); buffer.writevectorf32x3(b, 0, vector.create(1, 2, 3)); return buffer.readvectorf32x3(b, 0).z"#
        ),
        3.0
    );
    assert_eq!(
        eval_err(r#"local b = buffer.create(1); return buffer.readu8(b, 1)"#),
        "buffer access out of bounds in 'buffer.readu8'"
    );
    assert_eq!(
        eval_err(r#"return buffer.len(1)"#),
        "bad argument #1 to 'buffer.len' (buffer expected)"
    );
    assert_eq!(
        eval_err(r#"return buffer.create(-1)"#),
        "bad argument #1 to 'buffer.create' (size out of range)"
    );
}

// ============================================================================
// vector
// ============================================================================

#[test]
fn vector_ops() {
    assert_eq!(eval_num(r#"return vector.create(3, 4, 0).magnitude"#), 5.0);
    assert_eq!(
        eval_num(r#"return vector.magnitude(vector.create(3, 4, 0))"#),
        5.0
    );
    assert_eq!(
        eval_num(r#"return vector.dot(vector.create(1, 2, 3), vector.create(4, 5, 6))"#),
        32.0
    );
    assert_eq!(
        eval_num(r#"return vector.cross(vector.create(1, 0, 0), vector.create(0, 1, 0)).z"#),
        1.0
    );
    assert_eq!(
        eval_num(r#"return vector.normalize(vector.create(3, 4, 0)).x"#),
        0.6f32 as f64
    );
    assert_eq!(
        eval_num(r#"return vector.angle(vector.create(1, 0, 0), vector.create(0, 1, 0))"#),
        std::f64::consts::FRAC_PI_2
    );
    assert_eq!(
        eval_num(r#"return vector.min(vector.create(1, 5, 3), vector.create(2, 4, 6)).y"#),
        4.0
    );
    assert_eq!(
        eval_num(r#"return vector.max(vector.create(1, 5, 3), vector.create(2, 4, 6)).x"#),
        2.0
    );
    assert_eq!(
        eval_num(
            r#"return vector.clamp(vector.create(5, 5, 5), vector.create(0, 0, 0), vector.create(1, 1, 1)).x"#
        ),
        1.0
    );
    assert_eq!(
        eval_num(r#"return vector.lerp(vector.create(0, 0, 0), vector.create(10, 20, 30), 0.5).y"#),
        10.0
    );
    assert_eq!(eval_str(r#"return typeof(vector.zero)"#), "vector");
    assert_eq!(eval_str(r#"return typeof(Vector3.one)"#), "vector");
    assert_eq!(
        eval_err(r#"return vector.dot(1, 2)"#),
        "bad argument #1 to 'vector.dot' (vector expected)"
    );
}

// ============================================================================
// debug
// ============================================================================

#[test]
fn debug_metatables() {
    assert_eq!(eval_str(r#"return type(debug.getmetatable("x"))"#), "table");
    assert_eq!(eval_str(r#"return type(debug.getmetatable(1))"#), "nil");
    assert_eq!(
        eval_str(
            r#"
            debug.setmetatable("", {__index = function() return "mm" end})
            return ("x").foo
            "#
        ),
        "mm"
    );
}

#[test]
fn debug_info_and_registry() {
    assert_eq!(eval_str(r#"return debug.info(1, "s")"#), "test");
    assert_eq!(eval_str(r#"return type(debug.info(1, "l"))"#), "number");
    assert_eq!(eval_str(r#"return type(debug.info(1, "n"))"#), "string");
    assert_eq!(eval_str(r#"return debug.info(1, "a")"#), "0");
    assert_eq!(
        eval_err(r#"return debug.info()"#),
        "missing argument #1 to 'info'"
    );
    assert_eq!(
        eval_err(r#"return debug.info(1, "z")"#),
        "invalid argument #2 to 'info' (invalid option)"
    );
    assert_eq!(
        eval_err(r#"return debug.info(1, "ss")"#),
        "invalid argument #2 to 'info' (duplicate option)"
    );
    assert_eq!(eval_str(r#"return type(debug.getregistry())"#), "table");
    assert_eq!(eval_str(r#"return debug.getinfo(1).source"#), "test");
    assert_eq!(eval_str(r#"return debug.getinfo(print).what"#), "C");
    assert_eq!(eval_str(r#"return debug.getinfo(print).name"#), "print");
}

#[test]
fn debug_upvalues_and_constants() {
    // A closure with two upvalues.
    assert_eq!(
        eval_str(
            r#"
            local x, y = 10, 20
            local function f() return x + y end
            local entries = {}
            for _, name, val in debug.upvalues(f) do entries[#entries + 1] = name .. "=" .. val end
            table.sort(entries)
            return table.concat(entries, ",")
            "#
        ),
        "x=10,y=20"
    );
    assert_eq!(
        eval_num(
            r#"
            local x = 5
            local function f() return x end
            debug.setupvalue(f, 1, 42)
            return f()
            "#
        ),
        42.0
    );
    assert_eq!(
        eval_num(
            r#"
            local function f() return "abc" end
            local found = 0
            for _, v in ipairs(debug.getconstants(f)) do
                if v == "abc" then found = found + 1 end
            end
            return found
            "#
        ),
        1.0
    );
    assert_eq!(
        eval_str(
            r#"
            local function f() return "abc" end
            local consts = debug.getconstants(f)
            for i, v in ipairs(consts) do
                if v == "abc" then debug.setconstant(f, i, "xyz") end
            end
            return f()
            "#
        ),
        "xyz"
    );
    assert_eq!(
        eval_err(r#"return debug.setconstant(print, 1, 1)"#),
        "cannot set constants of a C function"
    );
}

#[test]
fn debug_protos() {
    assert_eq!(
        eval_num(
            r#"
            local function outer()
                local function inner() return 1 end
                return inner
            end
            return #debug.getprotos(outer)
            "#
        ),
        1.0
    );
    assert_eq!(
        eval_str(
            r#"
            local function outer()
                local function inner() return 1 end
                return inner
            end
            local p = debug.getproto(outer, 1)
            return typeof(p)
            "#
        ),
        "ProtoProxy"
    );
    assert_eq!(
        eval_num(
            r#"
            local function outer()
                local function inner() return 1 end
                return inner
            end
            local t = debug.getproto(outer, 1, true)
            return #t
            "#
        ),
        1.0
    );
    assert_eq!(
        eval_str(
            r#"
            local function outer()
                local function inner() return 1 end
                return inner
            end
            local p = debug.getproto(outer, 1)
            return type(p.CodeHash)
            "#
        ),
        "number"
    );
}

#[test]
fn debug_stack_and_hooks() {
    assert_eq!(
        eval_str(
            r#"
            local function f() return debug.getstack(1) end
            local t = f()
            return type(t)
            "#
        ),
        "table"
    );
    assert_eq!(
        eval_err(r#"return debug.getstack(999)"#),
        "invalid level in 'debug.getstack'"
    );
    assert_eq!(
        eval_str(
            r#"
            local function f() debug.setstack(1, 1, "zzz") return 1 end
            return type(f())
            "#
        ),
        "number"
    );
    assert_eq!(
        eval_str(
            r#"debug.sethook(print, "l", 5); local f, m, c = debug.gethook(); debug.sethook(); return m .. c"#
        ),
        "l5"
    );
    assert_eq!(
        eval_str(
            r#"debug.sethook(); local f, m, c = debug.gethook(); return tostring(f) .. m .. c"#
        ),
        "nil0"
    );
    assert_eq!(
        eval_str(r#"return debug.traceback("boom"):sub(1, 13)"#),
        "boom\nstack tr"
    );
}
