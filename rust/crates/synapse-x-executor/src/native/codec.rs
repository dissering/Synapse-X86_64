// Byte codecs that used to run as Lua compute in the environment prelude:
// base64 and the LZ4 block format. The guest keeps only validation and
// dispatch; every byte of the work happens here.

use std::arch::asm;
use std::ffi::c_char;

use guest::layout::{LS_BASE, LS_TOP, TAG_NUMBER, TAG_STRING, TSTRING_DATA, TSTRING_LEN,
    TVALUE_STRIDE};
use guest::memory::{plausible_ptr, read_ptr, read_raw, read_u32, write_ptr, write_raw};

const PUSH_CCLOSURE_RVA: usize = 0x236_554f;
const SET_FIELD_RVA: usize = 0x236_4694;
const LUA_GLOBALSINDEX: i32 = -10002;
// The Lua versions were bounded only by memory. Keep a gate so a corrupted
// length word cannot make the host copy gigabytes.
const MAX_TEXT_BYTES: usize = 64 * 1024 * 1024;
const MAX_CODEC_BYTES: usize = 4 * 1024 * 1024;

const BASE64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

struct FsRestore(usize);
impl FsRestore {
    fn new() -> Self {
        let mut base = 0;
        unsafe { asm!("rdfsbase {}", out(reg) base, options(nostack, preserves_flags)); }
        if base == 0 { base = elixir_win::guard::expected_guest_fs(); }
        Self(base)
    }
}
impl Drop for FsRestore {
    fn drop(&mut self) {
        unsafe { asm!("wrfsbase {}", in(reg) self.0, options(nostack, preserves_flags)); }
    }
}

fn string_argument(lua_state: usize, index: usize) -> Option<Vec<u8>> {
    let base = read_ptr(lua_state + LS_BASE).filter(|&p| plausible_ptr(p))?;
    let top = read_ptr(lua_state + LS_TOP)?;
    let cell = base.checked_add(index.checked_sub(1)?.checked_mul(TVALUE_STRIDE)?)?;
    if top < cell + TVALUE_STRIDE || read_u32(cell + 12)? != TAG_STRING { return None; }
    let string = read_ptr(cell).filter(|&p| plausible_ptr(p))?;
    let length = read_u32(string + TSTRING_LEN)? as usize;
    if length > MAX_TEXT_BYTES { return None; }
    if length == 0 { return Some(Vec::new()); }
    let mut bytes = vec![0u8; length];
    read_raw(string + TSTRING_DATA, &mut bytes).then_some(bytes)
}

fn optional_size_argument(lua_state: usize, index: usize) -> Result<Option<usize>, String> {
    let invalid = || "lz4decompress expects an integer size between 0 and 4 MiB".to_string();
    let base = read_ptr(lua_state + LS_BASE).filter(|&p| plausible_ptr(p)).ok_or_else(invalid)?;
    let top = read_ptr(lua_state + LS_TOP).ok_or_else(invalid)?;
    let cell = base + (index - 1) * TVALUE_STRIDE;
    if top < cell + TVALUE_STRIDE { return Ok(None); }
    let tag = read_u32(cell + 12).ok_or_else(invalid)?;
    if tag != TAG_NUMBER { return Err(invalid()); }
    let bits = read_ptr(cell).ok_or_else(invalid)?;
    let value = f64::from_bits(bits as u64);
    if !(0.0..=MAX_CODEC_BYTES as f64).contains(&value) || value.fract() != 0.0 {
        return Err(invalid());
    }
    Ok(Some(value as usize))
}

fn push_bytes(lua_state: usize, value: &[u8]) -> i32 {
    crate::native::fs::push_bytes(lua_state, value)
}

fn push_nil(lua_state: usize) -> bool {
    let Some(top) = read_ptr(lua_state + LS_TOP) else { return false; };
    write_raw(top, &[0u8; TVALUE_STRIDE]) && write_ptr(lua_state + LS_TOP, top + TVALUE_STRIDE)
}

fn push_outcome(lua_state: usize, result: Result<Vec<u8>, String>) -> i32 {
    match result {
        Ok(bytes) => push_bytes(lua_state, &bytes),
        Err(message) => {
            if !push_nil(lua_state) { return 0; }
            if push_bytes(lua_state, message.as_bytes()) == 1 { 2 } else { 1 }
        },
    }
}

fn is_space(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\n' | 0x0b | 0x0c | b'\r')
}

fn base64_value(byte: u8) -> Option<u8> {
    match byte {
        b'A'..=b'Z' => Some(byte - b'A'),
        b'a'..=b'z' => Some(byte - b'a' + 26),
        b'0'..=b'9' => Some(byte - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    }
}

pub(crate) fn base64_encode(data: &[u8]) -> Vec<u8> {
    let mut output = Vec::with_capacity(data.len().div_ceil(3) * 4);
    for group in data.chunks(3) {
        let a = u32::from(group[0]);
        let b = group.get(1).map(|&value| u32::from(value));
        let c = group.get(2).map(|&value| u32::from(value));
        let value = a * 65536 + b.unwrap_or(0) * 256 + c.unwrap_or(0);
        output.push(BASE64[(value / 262144) as usize % 64]);
        output.push(BASE64[(value / 4096) as usize % 64]);
        output.push(if b.is_some() { BASE64[(value / 64) as usize % 64] } else { b'=' });
        output.push(if c.is_some() { BASE64[value as usize % 64] } else { b'=' });
    }
    output
}

pub(crate) fn base64_decode(data: &[u8]) -> Result<Vec<u8>, String> {
    let filtered: Vec<u8> = data.iter().copied().filter(|byte| !is_space(*byte)).collect();
    let mut body_length = 0;
    while body_length < filtered.len() && base64_value(filtered[body_length]).is_some() {
        body_length += 1;
    }
    let padding = filtered.len() - body_length;
    if padding > 2 || filtered[body_length..].iter().any(|byte| *byte != b'=') {
        return Err("invalid base64 characters or padding".into());
    }
    let remainder = body_length % 4;
    if remainder == 1 { return Err("invalid base64 length".into()); }
    if padding > 0 && (filtered.len() % 4 != 0 || padding != (4 - remainder) % 4) {
        return Err("invalid base64 padding".into());
    }
    if remainder == 2 || remainder == 3 {
        let last = base64_value(filtered[body_length - 1]).unwrap_or(0);
        let divisor = if remainder == 2 { 16 } else { 4 };
        if last % divisor != 0 { return Err("invalid base64 trailing bits".into()); }
    }
    let mut output = Vec::with_capacity(body_length / 4 * 3 + 2);
    let mut accumulator: u64 = 0;
    let mut bits = 0u32;
    for &byte in &filtered {
        if byte == b'=' { break; }
        let Some(value) = base64_value(byte) else { continue; };
        accumulator = accumulator * 64 + u64::from(value);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            output.push(((accumulator >> bits) & 0xff) as u8);
            accumulator &= (1 << bits) - 1;
        }
    }
    Ok(output)
}

fn extra_length(output: &mut Vec<u8>, mut remaining: usize) {
    while remaining >= 255 {
        output.push(255);
        remaining -= 255;
    }
    output.push(remaining as u8);
}

fn word(data: &[u8], position: usize) -> u32 {
    u32::from(data[position])
        | u32::from(data[position + 1]) << 8
        | u32::from(data[position + 2]) << 16
        | u32::from(data[position + 3]) << 24
}

fn bucket(key: u32) -> usize {
    (((key % 65536) * 251) ^ ((key / 65536) * 4051)) as usize % 65536
}

pub(crate) fn lz4_compress(data: &[u8]) -> Result<Vec<u8>, String> {
    let length = data.len();
    if length > MAX_CODEC_BYTES { return Err("LZ4 input exceeds 4 MiB".into()); }
    let mut output = Vec::new();
    let mut recent = vec![None::<usize>; 65536];
    let mut anchor = 0usize;
    let mut position = 0usize;
    while position + 11 < length {
        let key = word(data, position);
        let slot = bucket(key);
        let candidate = recent[slot];
        recent[slot] = Some(position);
        let matched = candidate.is_some_and(|candidate| {
            position - candidate <= 65535 && word(data, candidate) == key
        });
        if !matched {
            position += 1;
            continue;
        }
        let candidate = candidate.unwrap_or(position);
        let mut match_length = 4;
        while position + match_length + 6 <= length
            && data[candidate + match_length] == data[position + match_length] {
            match_length += 1;
        }
        let literals = position - anchor;
        let match_code = match_length - 4;
        output.push((literals.min(15) * 16 + match_code.min(15)) as u8);
        if literals >= 15 { extra_length(&mut output, literals - 15); }
        output.extend_from_slice(&data[anchor..position]);
        let offset = position - candidate;
        output.push((offset % 256) as u8);
        output.push((offset / 256) as u8);
        if match_code >= 15 { extra_length(&mut output, match_code - 15); }
        position += match_length;
        anchor = position;
        if position + 11 < length {
            for prior in [position - 2, position - 1] {
                let prior_key = word(data, prior);
                recent[bucket(prior_key)] = Some(prior);
            }
        }
    }
    let literals = length - anchor;
    output.push((literals.min(15) * 16) as u8);
    if literals >= 15 { extra_length(&mut output, literals - 15); }
    output.extend_from_slice(&data[anchor..]);
    Ok(output)
}

pub(crate) fn lz4_decompress(data: &[u8], size: Option<usize>) -> Result<Vec<u8>, String> {
    let input_length = data.len();
    if input_length == 0 { return Err("truncated LZ4 block".into()); }
    if input_length > MAX_CODEC_BYTES + MAX_CODEC_BYTES / 255 + 16 {
        return Err("LZ4 input exceeds block limit".into());
    }
    let limit = size.unwrap_or(MAX_CODEC_BYTES);
    let mut output = vec![0u8; limit];
    let mut written = 0usize;
    let mut position = 0usize;
    while position < input_length {
        let token = data[position];
        position += 1;
        let mut literal_length = usize::from(token / 16);
        if literal_length == 15 {
            loop {
                if position >= input_length { return Err("truncated LZ4 literal length".into()); }
                let extra = data[position];
                position += 1;
                literal_length += usize::from(extra);
                if extra != 255 { break; }
            }
        }
        if position + literal_length > input_length {
            return Err("truncated LZ4 literals".into());
        }
        if literal_length > limit - written {
            return Err("LZ4 output exceeds requested size".into());
        }
        output[written..written + literal_length]
            .copy_from_slice(&data[position..position + literal_length]);
        written += literal_length;
        position += literal_length;
        if position >= input_length { break; }
        if position + 1 >= input_length {
            return Err("truncated LZ4 match offset".into());
        }
        let offset = usize::from(data[position]) + usize::from(data[position + 1]) * 256;
        position += 2;
        if offset == 0 || offset > written { return Err("invalid LZ4 match offset".into()); }
        let mut match_length = usize::from(token % 16) + 4;
        if token % 16 == 15 {
            loop {
                if position >= input_length { return Err("truncated LZ4 match length".into()); }
                let extra = data[position];
                position += 1;
                match_length += usize::from(extra);
                if extra != 255 { break; }
            }
        }
        if match_length > limit - written {
            return Err("LZ4 output exceeds requested size".into());
        }
        let source = written - offset;
        let mut source = source;
        while match_length > 0 {
            // Overlapping runs repeat the bytes just written; copy one at a
            // time so offset < match_length expands like the Lua buffer.copy.
            let count = (written - source).min(match_length);
            for _ in 0..count {
                output[written] = output[source];
                written += 1;
                source += 1;
            }
            match_length -= count;
        }
        if position >= input_length {
            return Err("LZ4 block is missing final literals".into());
        }
    }
    if size.is_some_and(|size| written != size) {
        return Err("LZ4 decompressed size mismatch".into());
    }
    output.truncate(written);
    Ok(output)
}

unsafe extern "sysv64" fn base64_encode_raw(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let Some(data) = string_argument(lua_state, 1) else {
        return push_outcome(lua_state, Err("base64encode expects a string".into()));
    };
    push_bytes(lua_state, &base64_encode(&data))
}

unsafe extern "sysv64" fn base64_decode_raw(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let Some(data) = string_argument(lua_state, 1) else {
        return push_outcome(lua_state, Err("base64decode expects a string".into()));
    };
    push_outcome(lua_state, base64_decode(&data))
}

unsafe extern "sysv64" fn lz4_compress_raw(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let Some(data) = string_argument(lua_state, 1) else {
        return push_outcome(lua_state, Err("lz4compress expects a string".into()));
    };
    push_outcome(lua_state, lz4_compress(&data))
}

unsafe extern "sysv64" fn lz4_decompress_raw(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let Some(data) = string_argument(lua_state, 1) else {
        return push_outcome(lua_state, Err("lz4decompress expects a string".into()));
    };
    let size = match optional_size_argument(lua_state, 2) {
        Ok(size) => size,
        Err(message) => return push_outcome(lua_state, Err(message)),
    };
    push_outcome(lua_state, lz4_decompress(&data, size))
}

pub fn register() -> Result<(), String> {
    let snapshot = guest::exec::ready_snapshot()?;
    guest::exec::with_guest_fs(|| unsafe {
        let push: unsafe extern "sysv64" fn(usize, unsafe extern "sysv64" fn(usize) -> i32,
            *const c_char, i32, usize) = std::mem::transmute(snapshot.image_base + PUSH_CCLOSURE_RVA);
        let set: unsafe extern "sysv64" fn(usize, i32, *const c_char) =
            std::mem::transmute(snapshot.image_base + SET_FIELD_RVA);
        for (name, callback) in [
            (c"__synx_base64_encode_raw", base64_encode_raw as unsafe extern "sysv64" fn(usize) -> i32),
            (c"__synx_base64_decode_raw", base64_decode_raw),
            (c"__synx_lz4_compress_raw", lz4_compress_raw),
            (c"__synx_lz4_decompress_raw", lz4_decompress_raw),
        ] {
            push(snapshot.lua_state, callback, name.as_ptr(), 0, 0);
            set(snapshot.lua_state, LUA_GLOBALSINDEX, name.as_ptr());
        }
        Ok(())
    })
}

/// Base64 forwards that prefer the native codec.
///
/// Startup stage `base64_api`; the shared prelude state is in scope.
pub(crate) const PRELUDE_BASE64_SOURCE: &str = r#"publish("base64encode", function(data)
    assert(type(data) == "string", "base64encode expects a string")
    if synx.has("base64encode") then
        return synx.native("base64encode", data)
    end
    local encoded, reason = __synx_base64_encode_raw(data)
    if encoded == nil then error(reason, 2) end
    return encoded
end)

publish("base64decode", function(data)
    assert(type(data) == "string", "base64decode expects a string")
    if synx.has("base64decode") then
        return synx.native("base64decode", data)
    end
    local decoded, reason = __synx_base64_decode_raw(data)
    if decoded == nil then error(reason, 2) end
    return decoded
end)"#;

/// LZ4 forwards that prefer the native codec.
///
/// Startup stage `lz4_api`; the shared prelude state is in scope.
pub(crate) const PRELUDE_LZ4_SOURCE: &str = r#"publish("lz4compress", function(data)
    if synx.has("lz4compress") then
        return synx.native("lz4compress", data)
    end
    assert(type(data) == "string", "lz4compress expects a string")
    local compressed, reason = __synx_lz4_compress_raw(data)
    if compressed == nil then error(reason, 2) end
    return compressed
end)

publish("lz4decompress", function(data, size)
    if synx.has("lz4decompress") then
        return synx.native("lz4decompress", data, size)
    end
    assert(type(data) == "string", "lz4decompress expects a string")
    local decompressed, reason = __synx_lz4_decompress_raw(data, size)
    if decompressed == nil then error(reason, 2) end
    return decompressed
end)"#;

#[cfg(test)]
mod tests {
    use super::*;

    fn decode_text(data: &str) -> Result<String, String> {
        base64_decode(data.as_bytes()).map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
    }

    #[test]
    fn base64_matches_rfc4648_vectors() {
        for (plain, encoded) in [("", ""), ("f", "Zg=="), ("fo", "Zm8="), ("foo", "Zm9v"),
            ("foob", "Zm9vYg=="), ("fooba", "Zm9vYmE="), ("foobar", "Zm9vYmFy")] {
            assert_eq!(base64_encode(plain.as_bytes()), encoded.as_bytes(), "{plain}");
            assert_eq!(decode_text(encoded).unwrap(), plain, "{encoded}");
        }
    }

    #[test]
    fn base64_covers_every_byte_value() {
        let all: Vec<u8> = (0..=255u8).collect();
        let encoded = base64_encode(&all);
        assert_eq!(base64_decode(&encoded).unwrap(), all);
        for length in 0..64 {
            let sample: Vec<u8> = (0..length).map(|index| (index * 37 % 256) as u8).collect();
            assert_eq!(base64_decode(&base64_encode(&sample)).unwrap(), sample, "{length}");
        }
    }

    #[test]
    fn base64_decode_ignores_whitespace_and_checks_padding() {
        assert_eq!(decode_text(" Z m 9 v\n\t").unwrap(), "foo");
        assert_eq!(decode_text("Zm9vYg==\r\n").unwrap(), "foob");
        assert_eq!(decode_text("Zg==").unwrap(), "f");
        assert_eq!(decode_text("Zg").unwrap(), "f");
        assert_eq!(decode_text("").unwrap(), "");
        assert_eq!(decode_text("Zg=").unwrap_err(), "invalid base64 padding");
        assert_eq!(decode_text("Zg===").unwrap_err(), "invalid base64 characters or padding");
        assert_eq!(decode_text("Zg==x").unwrap_err(), "invalid base64 characters or padding");
        assert_eq!(decode_text("Z").unwrap_err(), "invalid base64 length");
        assert_eq!(decode_text("Zh").unwrap_err(), "invalid base64 trailing bits");
        assert_eq!(decode_text("Zm9").unwrap_err(), "invalid base64 trailing bits");
        assert_eq!(decode_text("Zm9v_").unwrap_err(), "invalid base64 characters or padding");
        assert_eq!(decode_text("Z===").unwrap_err(), "invalid base64 characters or padding");
    }

    #[test]
    fn lz4_roundtrips_representative_inputs() {
        let mut samples: Vec<Vec<u8>> = vec![
            Vec::new(), b"a".to_vec(), b"ab".to_vec(), b"abc".to_vec(),
            b"hello hello hello hello hello hello".to_vec(),
            b"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".to_vec(),
            (0..=255u8).collect(),
            (0..4096).map(|index| (index % 251) as u8).collect(),
        ];
        let mut seed = 0x1234_5678u32;
        for length in [13, 64, 1000, 65536] {
            let mut random = Vec::with_capacity(length);
            for _ in 0..length {
                seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
                random.push((seed >> 16) as u8);
            }
            samples.push(random);
        }
        for sample in samples {
            let compressed = lz4_compress(&sample).unwrap();
            assert!(compressed.len() <= sample.len() + sample.len() / 255 + 16);
            assert_eq!(lz4_decompress(&compressed, Some(sample.len())).unwrap(), sample);
            assert_eq!(lz4_decompress(&compressed, None).unwrap(), sample);
        }
    }

    #[test]
    fn lz4_decompresses_a_hand_built_block() {
        // token 0x40: four literals, match length 4, offset 4 repeats "abcd".
        let block = [0x40u8, b'a', b'b', b'c', b'd', 4, 0, 0x00];
        assert_eq!(lz4_decompress(&block, Some(8)).unwrap(), b"abcdabcd");
        let overlap = [0x14u8, b'x', 1, 0, 0x00];
        assert_eq!(lz4_decompress(&overlap, None).unwrap(), vec![b'x'; 9]);
    }

    #[test]
    fn lz4_rejects_malformed_blocks() {
        assert_eq!(lz4_decompress(&[], None).unwrap_err(), "truncated LZ4 block");
        assert_eq!(lz4_decompress(&[0x10], None).unwrap_err(), "truncated LZ4 literals");
        assert_eq!(lz4_decompress(&[0xf0], None).unwrap_err(), "truncated LZ4 literal length");
        assert_eq!(lz4_decompress(&[0x00, b'x'], None).unwrap_err(), "truncated LZ4 match offset");
        assert_eq!(lz4_decompress(&[0x10, b'a', 1], None).unwrap_err(), "truncated LZ4 match offset");
        assert_eq!(lz4_decompress(&[0x10, b'a', 0, 0], None).unwrap_err(), "invalid LZ4 match offset");
        assert_eq!(lz4_decompress(&[0x10, b'a', 5, 0], None).unwrap_err(), "invalid LZ4 match offset");
        assert_eq!(lz4_decompress(&[0x1f, b'a', 1, 0], None).unwrap_err(), "truncated LZ4 match length");
        assert_eq!(lz4_decompress(&[0x10, b'a', 1, 0, 0xf0], None).unwrap_err(),
            "truncated LZ4 literal length");
        assert_eq!(lz4_decompress(&[0x20, b'a', b'b'], Some(4)).unwrap_err(),
            "LZ4 decompressed size mismatch");
        assert_eq!(lz4_decompress(&[0x20, b'a', b'b', 1, 0, 0x00], Some(2)).unwrap_err(),
            "LZ4 output exceeds requested size");
        assert_eq!(lz4_decompress(&[0x40, b'a', b'b', b'c', b'd', 4, 0], None).unwrap_err(),
            "LZ4 block is missing final literals");
        assert_eq!(lz4_compress(&vec![0u8; MAX_CODEC_BYTES + 1]).unwrap_err(),
            "LZ4 input exceeds 4 MiB");
    }
}
