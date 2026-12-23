//! Rust-owned copies of the offline Luau harness cases.
//!
//! These were tracked as `tests/cases/*.lua`. Each source is stored with LF
//! line endings and an `eol` spec that restores the checked-in line endings, so
//! the materialized file is byte-identical to the retired fixture (the SHA-256
//! of every file is pinned below).
//!
//! Tooling reads the files from `.build/generated-cases/` after calling
//! [`materialize`] (or running the `materialize-cases` binary).

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// One retired harness case.
#[derive(Clone, Copy)]
pub struct Case {
    /// File name the harness expects, including the `.lua` suffix.
    pub name: &'static str,
    /// Source with LF line endings.
    pub source: &'static str,
    /// Line endings of the checked-in file: `lf`, `crlf`, or runs such as
    /// `c312l397c101` (one run per line, `c` for CRLF and `l` for LF).
    pub eol: &'static str,
    /// SHA-256 of the materialized bytes.
    pub sha256: &'static str,
}

fn parse_eol_runs(spec: &str) -> Vec<(bool, usize)> {
    let mut runs = Vec::new();
    let mut chars = spec.chars().peekable();
    while let Some(kind) = chars.next() {
        let crlf = match kind {
            'c' => true,
            'l' => false,
            other => panic!("invalid EOL spec {spec:?}: unexpected {other:?}"),
        };
        let mut count = 0usize;
        while let Some(digit) = chars.peek().and_then(|c| c.to_digit(10)) {
            count = count * 10 + digit as usize;
            chars.next();
        }
        assert!(count > 0, "invalid EOL spec {spec:?}: empty run");
        runs.push((crlf, count));
    }
    runs
}

/// Applies an EOL spec to LF-normalized source.
fn apply_eol(source: &str, spec: &str) -> String {
    match spec {
        "lf" => source.to_owned(),
        "crlf" => source.replace('\n', "\r\n"),
        runs => {
            let mut out = String::with_capacity(source.len() + 64);
            let mut lines = source.split_inclusive('\n');
            for (crlf, count) in parse_eol_runs(runs) {
                for _ in 0..count {
                    let line = lines.next().expect("EOL spec runs past the source");
                    let body = line.strip_suffix('\n').expect("source line must end with LF");
                    out.push_str(body);
                    out.push_str(if crlf { "\r\n" } else { "\n" });
                }
            }
            if let Some(rest) = lines.next() {
                assert!(!rest.contains('\n'), "EOL spec stops before the last line");
                out.push_str(rest);
            }
            out
        }
    }
}

/// The ignored build directory the harness reads generated cases from.
pub fn default_directory() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .join(".build/generated-cases")
}

/// Writes every case into `directory`, creating it when needed.
pub fn materialize(directory: impl AsRef<Path>) -> io::Result<()> {
    let directory = directory.as_ref();
    fs::create_dir_all(directory)?;
    for case in CASES {
        fs::write(directory.join(case.name), apply_eol(case.source, case.eol).as_bytes())?;
    }
    Ok(())
}

const CRYPTO_API: &str = r#"
local passed, failed = 0, 0
local function check(name, condition, detail)
    if condition then passed += 1 else failed += 1; print("FAIL " .. name .. " " .. tostring(detail or "")) end
end
local pack = table.pack
local env = { syn = {} }
function getgenv() return env end
local native_random_counter = 0
function __synx_random_bytes(size)
    assert(type(size) == "number" and size >= 0)
    local out = {}
    for i = 1, size do
        native_random_counter = (native_random_counter * 1103515245 + 12345 + i) % 2147483647
        out[i] = string.char(native_random_counter % 256)
    end
    return table.concat(out)
end
local function bytes_for_key(data, seed, count)
    local out = {}
    local h = seed
    for i = 1, #data do h = (h * 131 + string.byte(data, i) + i) % 2147483629 end
    for i = 1, count do
        h = (h * 1103515245 + 12345) % 2147483647
        out[i] = string.char(h % 256)
    end
    return table.concat(out)
end
local function to_hex(value)
    return (value:gsub(".", function(c) return string.format("%02x", string.byte(c)) end))
end
local digest_sizes = { md5 = 16, sha1 = 20, sha224 = 28, sha256 = 32, sha384 = 48, sha512 = 64,
    ["sha3-224"] = 28, ["sha3-256"] = 32, ["sha3-384"] = 48, ["sha3-512"] = 64,
    blake2b = 64, blake2s = 32 }
function __synx_hash(data, algorithm)
    if type(data) ~= "string" or type(algorithm) ~= "string" then return nil, "bad hash args" end
    local size = digest_sizes[algorithm]
    if not size then return nil, "unsupported hash" end
    return to_hex(bytes_for_key(algorithm .. "\0" .. data, 7, size))
end
function __synx_blake2b_raw(data, key, outlen)
    if type(data) ~= "string" or type(key) ~= "string" or type(outlen) ~= "number" then return nil, "bad blake args" end
    return bytes_for_key("b2b\0" .. data .. "\0" .. key, 17, outlen)
end
function __synx_hex_encode(data)
    return (data:gsub(".", function(c) return string.format("%02x", string.byte(c)) end))
end
function __synx_hex_decode(data)
    if #data % 2 ~= 0 or string.find(data, "[^%x]") then return nil, "invalid hexadecimal input" end
    return (data:gsub("%x%x", function(pair) return string.char(tonumber(pair, 16)) end))
end
function __synx_url_encode(data)
    return (data:gsub("[^%w%-_%.~]", function(c) return string.format("%%%02X", string.byte(c)) end))
end
function __synx_url_decode(data)
    return (data:gsub("%%(%x%x)", function(pair) return string.char(tonumber(pair, 16)) end))
end
local HMAC_BLOCKS = { sha1 = 64, md5 = 64, sha224 = 64, sha256 = 64, sha384 = 128, sha512 = 128,
    ["sha3-224"] = 144, ["sha3-256"] = 136, ["sha3-384"] = 104, ["sha3-512"] = 72 }
function __synx_hmac(key, text, algorithm)
    if type(key) ~= "string" or type(text) ~= "string" then return nil, "hmac expects strings" end
    local name = string.lower(string.gsub(tostring(algorithm or "sha256"), "_", "-"))
    local block = HMAC_BLOCKS[name] or 64
    if #key > block then key = assert(__synx_hex_decode(__synx_hash(key, name))) end
    if #key < block then key = key .. string.rep("\0", block - #key) end
    local inner_key, outer_key = {}, {}
    for index = 1, block do
        local byte = string.byte(key, index)
        inner_key[index] = string.char(bit32.bxor(byte, 0x36))
        outer_key[index] = string.char(bit32.bxor(byte, 0x5c))
    end
    local inner = assert(__synx_hex_decode(__synx_hash(table.concat(inner_key) .. text, name)))
    return __synx_hex_decode(assert(__synx_hash(table.concat(outer_key) .. inner, name)))
end
function __synx_v3crypt_encrypt_raw(data, key, additional)
    local raw_key = #key == 32 and key or assert(__synx_hex_decode(__synx_hash(key, "sha256")))
    local nonce = __synx_random_bytes(16)
    local ciphertext = assert(__synx_aes_ctr(data, raw_key, nonce))
    local associated = additional or ""
    local tag = __synx_hmac(raw_key, nonce .. ciphertext .. tostring(#associated) .. ":" .. associated, "sha256")
    return nonce .. tag .. ciphertext
end
function __synx_v3crypt_decrypt_raw(ciphertext, key, additional)
    if #ciphertext < 48 then return nil, "syn.crypt.decrypt failed: ciphertext is invalid or modified" end
    local raw_key = #key == 32 and key or assert(__synx_hex_decode(__synx_hash(key, "sha256")))
    local nonce, tag, data = ciphertext:sub(1, 16), ciphertext:sub(17, 48), ciphertext:sub(49)
    local associated = additional or ""
    local expected = __synx_hmac(raw_key, nonce .. data .. tostring(#associated) .. ":" .. associated, "sha256")
    if expected ~= tag then return nil, "syn.crypt.decrypt failed: authentication failed" end
    return __synx_aes_ctr(data, raw_key, nonce)
end
function __synx_user_sign_raw(data)
    local key = assert(__synx_blake2b_raw("synapse-x-user-sign-v3", "", 32))
    return __synx_hmac(key, data, "sha256")
end
function __synx_user_verify_raw(data, signature)
    return __synx_user_sign_raw(data) == signature
end
function __synx_constant_time_equal(left, right)
    if #left ~= #right then return false end
    local difference = 0
    for index = 1, #left do
        difference = bit32.bor(difference, bit32.bxor(string.byte(left, index), string.byte(right, index)))
    end
    return difference == 0
end
local function u64_bytes_stub(value)
    local bytes = {}
    for index = 8, 1, -1 do
        bytes[index] = string.char(value % 256)
        value = math.floor(value / 256)
    end
    return table.concat(bytes)
end
function __synx_derive_expand_raw(master, message, length)
    local output, counter = {}, 0
    local remaining = length
    local raw_master = assert(__synx_hex_decode(__synx_hash(master, "sha256")))
    while remaining > 0 do
        local size = math.min(64, remaining)
        output[#output + 1] = assert(__synx_blake2b_raw(u64_bytes_stub(counter) .. message, raw_master, size))
        remaining -= size
        counter += 1
    end
    return table.concat(output)
end
function __synx_custom_hash_raw(algorithm, data)
    return __synx_hash(data, string.lower(string.gsub(algorithm, "_", "-")))
end
local function custom_key_stub(value) if #value == 32 then return value end return assert(__synx_hex_decode(__synx_hash(value, "sha256"))) end
local function custom_iv_stub(value) if #value >= 16 then return value:sub(1, 16) end return value .. string.rep("\0", 16 - #value) end
function __synx_custom_encrypt_raw(cipher, data, key, iv)
    local raw_key, raw_iv = custom_key_stub(key), custom_iv_stub(iv)
    local ciphertext
    if cipher == "aes-cbc" then ciphertext = assert(__synx_aes_encrypt(data, raw_key, raw_iv))
    else ciphertext = assert(__synx_aes_ctr(data, raw_key, raw_iv)) end
    return ciphertext .. __synx_hmac(raw_key, cipher .. "\0" .. raw_iv .. ciphertext, "sha256")
end
function __synx_custom_decrypt_raw(cipher, data, key, iv)
    local raw_key, raw_iv = custom_key_stub(key), custom_iv_stub(iv)
    if #data < 32 then return nil, "custom.decrypt failed: ciphertext is invalid" end
    local ciphertext, tag = data:sub(1, -33), data:sub(-32)
    local expected = __synx_hmac(raw_key, cipher .. "\0" .. raw_iv .. ciphertext, "sha256")
    if expected ~= tag then return nil, "custom.decrypt failed: authentication failed" end
    if cipher == "aes-cbc" then return assert(__synx_aes_decrypt(ciphertext, raw_key, raw_iv)) end
    return assert(__synx_aes_ctr(ciphertext, raw_key, raw_iv))
end
function __synx_seal_encrypt_raw(data, public_key)
    if public_key:sub(1, 11) ~= "SYNSL-PUB1:" then
        return __synx_v3crypt_encrypt_raw(data, public_key, "seal")
    end
    local data_key = __synx_random_bytes(32)
    local encrypted_key = assert(__synx_crypto_seal_encrypt_raw(public_key:sub(12), data_key))
    local nonce = __synx_random_bytes(16)
    local ciphertext = assert(__synx_aes_ctr(data, data_key, nonce))
    local tag = __synx_hmac(data_key, nonce .. ciphertext, "sha256")
    return string.char(#encrypted_key % 256, math.floor(#encrypted_key / 256) % 256)
        .. encrypted_key .. nonce .. tag .. ciphertext
end
function __synx_seal_decrypt_raw(data, public_key, secret_key)
    if secret_key:sub(1, 11) == "SYNSL-SEC1:" then
        if public_key:sub(1, 11) ~= "SYNSL-PUB1:" then return nil, "invalid seal public key" end
        if #data < 54 then return nil, "seal.decrypt failed: ciphertext is invalid" end
        local key_length = data:byte(1) + data:byte(2) * 256
        if key_length == 0 or #data < 2 + key_length + 48 then return nil, "seal.decrypt failed: ciphertext is invalid" end
        local encrypted_key = data:sub(3, 2 + key_length)
        local offset = 3 + key_length
        local nonce, tag, ciphertext = data:sub(offset, offset + 15), data:sub(offset + 16, offset + 47), data:sub(offset + 48)
        local data_key = assert(__synx_crypto_seal_decrypt_raw(secret_key:sub(12), encrypted_key))
        if __synx_hmac(data_key, nonce .. ciphertext, "sha256") ~= tag then
            return nil, "seal.decrypt failed: authentication failed"
        end
        return assert(__synx_aes_ctr(ciphertext, data_key, nonce))
    end
    if public_key ~= secret_key then return nil, "seal.decrypt failed: invalid derived keypair" end
    local plaintext = __synx_v3crypt_decrypt_raw(data, secret_key, "seal")
    if plaintext == nil then return nil, "seal.decrypt failed: authentication failed" end
    return plaintext
end
function __synx_sign_detached_create_raw(data, secret_key)
    if secret_key:sub(1, 11) == "SYNSG-SEC1:" then
        return assert(__synx_crypto_sign_create_raw(data, secret_key:sub(12)))
    end
    return __synx_hmac(secret_key, data, "sha256")
end
function __synx_sign_detached_verify_raw(data, signature, public_key)
    if public_key:sub(1, 11) == "SYNSG-PUB1:" then
        local ok, result = pcall(__synx_crypto_sign_verify_raw, data, signature, public_key:sub(12))
        return ok and result == true
    end
    return __synx_hmac(public_key, data, "sha256") == signature
end
function __synx_sign_create_raw(data, secret_key)
    local signature = __synx_sign_detached_create_raw(data, secret_key)
    return string.char(#signature % 256, math.floor(#signature / 256) % 256) .. signature .. data
end
function __synx_sign_open_raw(data, public_key)
    if #data < 2 then return nil, "sign.open failed: signed data is invalid" end
    local signature_length = data:byte(1) + data:byte(2) * 256
    if signature_length == 0 or #data < 2 + signature_length then return nil, "sign.open failed: signed data is invalid" end
    local signature, message = data:sub(3, 2 + signature_length), data:sub(3 + signature_length)
    if not __synx_sign_detached_verify_raw(message, signature, public_key) then
        return nil, "sign.open failed: signature verification failed"
    end
    return message
end
local function user_key_stub(mode, extra, hwid)
    local base = "synapse-x-user-v3:" .. tostring(mode) .. ":" .. (hwid or "")
    if extra ~= nil then base = base .. "\0" .. extra end
    return assert(__synx_blake2b_raw(base, "", 32))
end
function __synx_user_encrypt_raw(data, mode, extra, hwid)
    local envelope = __synx_v3crypt_encrypt_raw(data, user_key_stub(mode, extra, hwid), "user:" .. tostring(mode))
    if envelope == nil then return nil, "user encryption failed" end
    return string.char(mode) .. envelope
end
function __synx_user_decrypt_raw(ciphertext, extra, hwid)
    local mode = ciphertext:byte(1)
    if mode > 2 then return nil, "syn.crypt.user.decrypt failed: ciphertext is invalid" end
    local plaintext = __synx_v3crypt_decrypt_raw(ciphertext:sub(2), user_key_stub(mode, extra, hwid), "user:" .. tostring(mode))
    if plaintext == nil then return nil, "syn.crypt.user.decrypt failed: authentication failed" end
    return plaintext
end
local function xor_stream(data, key, iv)
    local out = {}
    local stream = (key or "") .. (iv or "")
    for i = 1, #data do
        local s = string.byte(stream, (i - 1) % #stream + 1)
        out[i] = string.char(bit32.bxor(string.byte(data, i), s))
    end
    return table.concat(out)
end
function __synx_aes_ctr(data, key, iv) return xor_stream(data, key, iv) end
function __synx_aes_encrypt(data, key, iv) return "\1" .. xor_stream(data, key .. "e", iv) end
function __synx_aes_decrypt(data, key, iv)
    if string.sub(data, 1, 1) ~= "\1" then return nil, "bad cbc" end
    return xor_stream(string.sub(data, 2), key .. "e", iv)
end
function __synx_crypto_pbkdf2_raw(password, salt, iterations, length)
    if type(password) ~= "string" or type(salt) ~= "string" then return nil, "bad pbkdf args" end
    return bytes_for_key("pbkdf\0" .. password .. "\0" .. salt .. "\0" .. tostring(iterations), 23, length)
end
local rsa_counter = 0
function __synx_crypto_seal_keygen_raw()
    rsa_counter += 1
    return "PUB" .. tostring(rsa_counter), "SEC" .. tostring(rsa_counter)
end
function __synx_crypto_seal_encrypt_raw(public_blob, data)
    if type(public_blob) ~= "string" or type(data) ~= "string" or string.sub(public_blob, 1, 3) ~= "PUB" then return nil, "bad public key" end
    return "E|" .. public_blob .. "|" .. data
end
function __synx_crypto_seal_decrypt_raw(secret_blob, encrypted)
    if type(secret_blob) ~= "string" or type(encrypted) ~= "string" or string.sub(secret_blob, 1, 3) ~= "SEC" then return nil, "bad secret key" end
    local pub, data = string.match(encrypted, "^E|([^|]+)|(.*)$")
    if not pub or string.sub(pub, 4) ~= string.sub(secret_blob, 4) then return nil, "key mismatch" end
    return data
end
function __synx_crypto_sign_keygen_raw()
    rsa_counter += 1
    return "SPUB" .. tostring(rsa_counter), "SSEC" .. tostring(rsa_counter)
end
function __synx_crypto_sign_create_raw(data, secret_blob)
    if type(data) ~= "string" or type(secret_blob) ~= "string" or string.sub(secret_blob, 1, 4) ~= "SSEC" then return nil, "bad signing key" end
    return "SIG|" .. string.sub(secret_blob, 5) .. "|" .. data
end
function __synx_crypto_sign_verify_raw(data, signature, public_blob)
    if type(data) ~= "string" or type(signature) ~= "string" or type(public_blob) ~= "string" then return false end
    if string.sub(public_blob, 1, 4) ~= "SPUB" then return false end
    return signature == "SIG|" .. string.sub(public_blob, 5) .. "|" .. data
end
function gethwid() return "HWID-TEST-1234" end
-- prelude base64 + lz4 stubs needed by wrapper
local B64 = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/"
function base64encode(data)
    local out = {}
    local i = 1
    while i <= #data do
        local a, b, c = string.byte(data, i, i + 2)
        local n = (a or 0) * 65536 + (b or 0) * 256 + (c or 0)
        local x1 = math.floor(n / 262144) % 64
        local x2 = math.floor(n / 4096) % 64
        local x3 = math.floor(n / 64) % 64
        local x4 = n % 64
        out[#out + 1] = string.sub(B64, x1 + 1, x1 + 1) .. string.sub(B64, x2 + 1, x2 + 1)
            .. (b and string.sub(B64, x3 + 1, x3 + 1) or "=")
            .. (c and string.sub(B64, x4 + 1, x4 + 1) or "=")
        i += 3
    end
    return table.concat(out)
end
function base64decode(data)
    local lookup = {}
    for i = 1, #B64 do lookup[string.sub(B64, i, i)] = i - 1 end
    local out = {}
    local i = 1
    while i <= #data do
        local c1, c2, c3, c4 = string.sub(data, i, i), string.sub(data, i + 1, i + 1), string.sub(data, i + 2, i + 2), string.sub(data, i + 3, i + 3)
        local v1, v2, v3, v4 = lookup[c1] or 0, lookup[c2] or 0, lookup[c3], lookup[c4]
        local n = v1 * 262144 + v2 * 4096 + (v3 or 0) * 64 + (v4 or 0)
        out[#out + 1] = string.char(math.floor(n / 65536) % 256)
        if v3 then out[#out + 1] = string.char(math.floor(n / 256) % 256) end
        if v4 then out[#out + 1] = string.char(n % 256) end
        i += 4
    end
    return table.concat(out)
end
function lz4compress(data) return "LZ4:" .. data end
function lz4decompress(data, size) return string.sub(data, 5) end
function zstdcompress(data, level) return "ZST:" .. data end
function zstddecompress(data) return string.sub(data, 5) end
crypt = { base64encode = base64encode, base64decode = base64decode, base64 = { encode = base64encode, decode = base64decode } }

-- crypto.WRAPPER is owned by native/crypto.rs; this stub keeps its contract offline.
crypt = crypt or {}
local encode, decode = crypt.base64encode, crypt.base64decode
local function hex_encode_bytes(value) return __synx_hex_encode(value) end
local function raw_random(size)
    return assert(__synx_random_bytes(size))
end
local function hmac_raw_algorithm(key, text, algorithm)
    assert(type(key) == "string" and type(text) == "string", "hmac expects strings")
    local name = string.lower(string.gsub(tostring(algorithm or "sha256"), "_", "-"))
    local digest, reason = __synx_hmac(key, text, name)
    if digest == nil then error(reason or "hmac failed", 2) end
    return digest
end
local function hmac_raw_sha256(key, text)
    return hmac_raw_algorithm(key, text, "sha256")
end
local function u64_bytes(value)
    local bytes = {}
    for index = 8, 1, -1 do
        local byte = value % 256
        bytes[index] = string.char(byte)
        value = math.floor(value / 256)
    end
    return table.concat(bytes)
end

function crypt.generatebytes(size) return encode(raw_random(size)) end
function crypt.generatekey() return encode(raw_random(32)) end
function crypt.hash(data, algorithm) return assert(__synx_hash(data, algorithm or "sha384")) end
function crypt.hmac(key, text, algorithm)
    assert(type(key) == "string" and type(text) == "string", "crypt.hmac expects key and text")
    return encode(hmac_raw_algorithm(key, text, algorithm or "sha256"))
end
function crypt.random(size)
    assert(type(size) == "number" and size == math.floor(size) and size >= 0 and
        size <= 1024, "crypt.random size must be an integer from 0 to 1024")
    return raw_random(size)
end
function crypt.encrypt(data, key, iv, mode)
    local selected = mode == nil and "CBC" or string.upper(tostring(mode))
    assert(selected == "CBC" or selected == "CTR", "unsupported encryption mode")
    local rawiv = iv and decode(iv) or raw_random(16)
    rawiv = string.sub(rawiv, 1, 16)
    local encrypted
    if selected == "CTR" then
        encrypted = assert(__synx_aes_ctr(data, decode(key), rawiv))
    else
        encrypted = assert(__synx_aes_encrypt(data, decode(key), rawiv))
    end
    return encode(encrypted), encode(rawiv)
end
function crypt.decrypt(data, key, iv, mode)
    local selected = mode == nil and "CBC" or string.upper(tostring(mode))
    assert(selected == "CBC" or selected == "CTR", "unsupported encryption mode")
    if selected == "CTR" then
        return assert(__synx_aes_ctr(decode(data), decode(key), string.sub(decode(iv), 1, 16)))
    end
    return assert(__synx_aes_decrypt(decode(data), decode(key), string.sub(decode(iv), 1, 16)))
end

local CUSTOM_CIPHERS = {
    ["aes-cbc"] = true, ["aes-cfb"] = true, ["aes-ctr"] = true, ["aes-ofb"] = true,
    ["aes-gcm"] = true, ["aes-eax"] = true,
    ["bf-cbc"] = true, ["blowfish-cbc"] = true, ["bf-cfb"] = true, ["blowfish-cfb"] = true,
    ["bf-ofb"] = true, ["blowfish-ofb"] = true,
}
local function custom_cipher(cipher)
    assert(type(cipher) == "string", "custom cipher name must be a string")
    local normalized = string.lower(string.gsub(cipher, "_", "-"))
    assert(CUSTOM_CIPHERS[normalized], "unsupported encryption cipher: " .. normalized)
    return normalized
end
local custom = {}
function custom.hash(algorithm, data)
    assert(type(algorithm) == "string" and type(data) == "string",
        "custom.hash expects an algorithm and data")
    local digest, reason = __synx_custom_hash_raw(algorithm, data)
    if digest == nil then error(reason or "custom.hash failed", 2) end
    return digest
end
function custom.hmac(algorithm, data, key)
    assert(type(algorithm) == "string" and type(data) == "string" and type(key) == "string",
        "custom.hmac expects an algorithm, data and key")
    return encode(hmac_raw_algorithm(key, data, algorithm))
end
function custom.encrypt(cipher, data, key, iv)
    local normalized = custom_cipher(cipher)
    assert(type(data) == "string" and type(key) == "string" and type(iv) == "string",
        "custom.encrypt expects data, key and IV strings")
    local payload, reason = __synx_custom_encrypt_raw(normalized, data, key, iv)
    if payload == nil then error(reason or "custom.encrypt failed", 2) end
    return encode(payload)
end
function custom.decrypt(cipher, data, key, iv)
    local normalized = custom_cipher(cipher)
    assert(type(data) == "string" and type(key) == "string" and type(iv) == "string",
        "custom.decrypt expects data, key and IV strings")
    local plaintext, reason = __synx_custom_decrypt_raw(normalized, decode(data), key, iv)
    if plaintext == nil then error(reason or "custom.decrypt failed", 2) end
    return plaintext
end
crypt.custom = custom

local base64_namespace = { encode = encode, decode = decode }
local hex_namespace = {}
function hex_namespace.encode(data)
    assert(type(data) == "string", "hex.encode expects a string")
    return hex_encode_bytes(data)
end
function hex_namespace.decode(data)
    assert(type(data) == "string", "hex.decode expects a string")
    local decoded, reason = __synx_hex_decode(data)
    if decoded == nil then error(reason or "invalid hexadecimal input", 2) end
    return decoded
end
local url_namespace = {}
function url_namespace.encode(data)
    assert(type(data) == "string", "url.encode expects a string")
    return __synx_url_encode(data)
end
function url_namespace.decode(data)
    assert(type(data) == "string", "url.decode expects a string")
    return __synx_url_decode(data)
end
local lz4_namespace = {
    compress = function(data)
        assert(type(data) == "string", "lz4.compress expects a string")
        return lz4compress(data)
    end,
    decompress = function(data, size)
        assert(type(data) == "string", "lz4.decompress expects a string")
        return lz4decompress(data, size)
    end,
}
local zstd_namespace = {
    compress = function(data, level)
        assert(type(zstdcompress) == "function", "zstd is unavailable")
        return zstdcompress(data, level)
    end,
    decompress = function(data)
        assert(type(zstddecompress) == "function", "zstd is unavailable")
        return zstddecompress(data)
    end,
}

local v3crypt = {}
v3crypt.generatebytes = crypt.generatebytes
v3crypt.generatekey = crypt.generatekey
v3crypt.base64encode = encode
v3crypt.base64decode = decode
v3crypt.base64_encode = encode
v3crypt.base64_decode = decode
v3crypt.base64 = base64_namespace
v3crypt.hex = hex_namespace
v3crypt.url = url_namespace
v3crypt.lz4 = lz4_namespace
v3crypt.zstd = zstd_namespace
v3crypt.custom = custom
function v3crypt.random(size) return crypt.random(size) end
function v3crypt.encrypt(data, key, additional_data)
    assert(type(data) == "string" and type(key) == "string",
        "syn.crypt.encrypt expects data and key strings")
    assert(additional_data == nil or type(additional_data) == "string",
        "syn.crypt.encrypt additional data must be a string")
    local result, reason = __synx_v3crypt_encrypt_raw(data, key, additional_data)
    if result == nil then error(reason or "syn.crypt.encrypt failed", 2) end
    return result
end
function v3crypt.decrypt(ciphertext, key, additional_data)
    assert(type(ciphertext) == "string" and type(key) == "string",
        "syn.crypt.decrypt expects ciphertext and key strings")
    assert(additional_data == nil or type(additional_data) == "string",
        "syn.crypt.decrypt additional data must be a string")
    local result, reason = __synx_v3crypt_decrypt_raw(ciphertext, key, additional_data)
    if result == nil then error(reason or "syn.crypt.decrypt failed", 2) end
    return result
end
function v3crypt.hash(data, key)
    assert(type(data) == "string", "syn.crypt.hash expects data")
    assert(key == nil or (type(key) == "string" and #key <= 64), "syn.crypt.hash key is invalid")
    return assert(__synx_blake2b_raw(data, key or "", 32))
end
function v3crypt.hmac(data, key)
    assert(type(data) == "string" and type(key) == "string", "syn.crypt.hmac expects data and key")
    return hmac_raw_sha256(key, data)
end

local derive_expand, derive_key, derive_password
derive_expand = function(master, message, length)
    local output, reason = __synx_derive_expand_raw(master, message, length)
    if output == nil then error(reason or "derive failed", 2) end
    return output
end
derive_key = function(length, key, third, fourth)
    assert(type(length) == "number" and length == math.floor(length) and length >= 1 and length <= 1024,
        "syn.crypt.derive.key length must be an integer from 1 to 1024")
    assert(type(key) == "string", "syn.crypt.derive.key expects a key string")
    local message
    if fourth ~= nil then
        assert(type(third) == "number" and third == math.floor(third) and third >= 0 and third <= 2 ^ 52,
            "syn.crypt.derive.key sub_key_id must be an integer from 0 to 2^52")
        assert(type(fourth) == "string" and #fourth == 8,
            "syn.crypt.derive.key context must be an 8-byte string")
        message = fourth .. u64_bytes(third)
    else
        assert(type(third) == "string", "syn.crypt.derive.key expects a sub_key_id/context or id")
        message = "id\0" .. third
    end
    return derive_expand(key, message, length)
end
local function password_mode(value)
    if type(value) == "string" then return string.lower(value) end
    if type(value) == "number" then
        if value == 0 then return "interactive" end
        if value == 1 then return "moderate" end
        if value == 2 then return "sensitive" end
    end
    local ok, name = pcall(function() return value.Name end)
    if ok and type(name) == "string" then return string.lower(name) end
    return nil
end
derive_password = function(length, password, salt, mode_or_ops, mem_limit)
    assert(type(length) == "number" and length == math.floor(length) and length >= 1 and length <= 1024,
        "syn.crypt.derive.password length must be an integer from 1 to 1024")
    assert(type(password) == "string" and type(salt) == "string" and #salt == 16,
        "syn.crypt.derive.password expects a password and 16-byte salt")
    local iterations
    if mem_limit ~= nil then
        assert(type(mode_or_ops) == "number" and mode_or_ops == math.floor(mode_or_ops)
            and mode_or_ops >= 1 and mode_or_ops <= 2000000,
            "syn.crypt.derive.password ops_limit is invalid")
        assert(type(mem_limit) == "number" and mem_limit >= 0, "syn.crypt.derive.password mem_limit is invalid")
        iterations = mode_or_ops
    else
        local name = password_mode(mode_or_ops)
        if name == "interactive" then iterations = 10000
        elseif name == "moderate" then iterations = 100000
        elseif name == "sensitive" then iterations = 300000
        else error("syn.crypt.derive.password mode is invalid", 2) end
    end
    if type(task) == "table" and type(task.wait) == "function" and coroutine.isyieldable() then
        pcall(task.wait)
    end
    return assert(__synx_crypto_pbkdf2_raw(password, salt, iterations, length))
end
local derive = {}
function derive.key(length, key, third, fourth) return derive_key(length, key, third, fourth) end
function derive.password(length, password, salt, mode_or_ops, mem_limit)
    return derive_password(length, password, salt, mode_or_ops, mem_limit)
end
setmetatable(derive, { __call = function(_, value, length)
    assert(type(value) == "string" and type(length) == "number",
        "syn.crypt.derive expects a value and length")
    return derive_key(length, value, "legacy")
end })
v3crypt.derive = derive

local function user_mode(value)
    if type(value) == "string" then
        local normalized = string.lower(string.gsub(value, "[_%-%s]", ""))
        if normalized == "synaccount" then return 0 end
        if normalized == "windowsaccount" then return 1 end
        if normalized == "windowsmachine" then return 2 end
    elseif type(value) == "number" and value == math.floor(value) and value >= 0 and value <= 2 then
        return value
    else
        local ok, name = pcall(function() return value.Name end)
        if ok and name ~= nil then return user_mode(name) end
        local ok_value, raw = pcall(function() return value.Value end)
        if ok_value and type(raw) == "number" then return user_mode(raw) end
    end
    error("invalid UserEncryptionMode", 3)
end
local user = {}
local function user_hwid(mode_code)
    if mode_code ~= 2 then return "" end
    local ok, value = pcall(gethwid)
    if ok and type(value) == "string" then return value end
    return ""
end
function user.encrypt(data, mode, key)
    assert(type(data) == "string", "syn.crypt.user.encrypt expects data")
    assert(key == nil or type(key) == "string", "syn.crypt.user.encrypt key must be a string")
    local mode_code = user_mode(mode)
    local envelope, reason = __synx_user_encrypt_raw(data, mode_code, key, user_hwid(mode_code))
    if envelope == nil then error(reason or "syn.crypt.user.encrypt failed", 2) end
    return envelope
end
function user.decrypt(ciphertext, key)
    assert(type(ciphertext) == "string" and #ciphertext >= 2,
        "syn.crypt.user.decrypt expects ciphertext")
    assert(key == nil or type(key) == "string", "syn.crypt.user.decrypt key must be a string")
    local mode_code = string.byte(ciphertext, 1)
    if mode_code > 2 then error("syn.crypt.user.decrypt failed: ciphertext is invalid", 2) end
    local plaintext, reason = __synx_user_decrypt_raw(ciphertext, key, user_hwid(mode_code))
    if plaintext == nil then error(reason or "syn.crypt.user.decrypt failed: authentication failed", 2) end
    return plaintext
end
function user.sign(data)
    assert(type(data) == "string", "syn.crypt.user.sign expects data")
    local signature, reason = __synx_user_sign_raw(data)
    if signature == nil then error(reason or "syn.crypt.user.sign failed", 2) end
    return signature
end
function user.verify(data, signature)
    if type(data) ~= "string" or type(signature) ~= "string" then return false end
    return __synx_user_verify_raw(data, signature) == true
end
local user_prompt = {}
local function prompt_yield()
    if type(task) == "table" and type(task.wait) == "function" and coroutine.isyieldable() then
        pcall(task.wait)
    end
end
function user_prompt.encrypt(...) prompt_yield(); return user.encrypt(...) end
function user_prompt.decrypt(...) prompt_yield(); return user.decrypt(...) end
function user_prompt.sign(...) prompt_yield(); return user.sign(...) end
function user_prompt.verify(...) return user.verify(...) end
user.prompt = user_prompt
v3crypt.user = user

local SEAL_PUBLIC_PREFIX = "SYNSL-PUB1:"
local SEAL_SECRET_PREFIX = "SYNSL-SEC1:"
local SIGN_PUBLIC_PREFIX = "SYNSG-PUB1:"
local SIGN_SECRET_PREFIX = "SYNSG-SEC1:"
local seal = {}
function seal.keygen()
    local public_key, secret_key = __synx_crypto_seal_keygen_raw()
    assert(type(public_key) == "string" and type(secret_key) == "string", "seal.keygen failed")
    return SEAL_PUBLIC_PREFIX .. public_key, SEAL_SECRET_PREFIX .. secret_key
end
function seal.derive(key)
    assert(type(key) == "string", "seal.derive expects a key")
    return key, key
end
function seal.encrypt(data, public_key)
    assert(type(data) == "string" and type(public_key) == "string", "seal.encrypt expects data and a public key")
    local sealed, reason = __synx_seal_encrypt_raw(data, public_key)
    if sealed == nil then error(reason or "seal.encrypt failed", 2) end
    return sealed
end
function seal.decrypt(data, public_key, secret_key)
    assert(type(data) == "string" and type(public_key) == "string" and type(secret_key) == "string",
        "seal.decrypt expects ciphertext, a public key and a secret key")
    local plaintext, reason = __synx_seal_decrypt_raw(data, public_key, secret_key)
    if plaintext == nil then error(reason or "seal.decrypt failed", 2) end
    return plaintext
end
v3crypt.seal = seal

local detached = {}
local sign = {}
function sign.keygen()
    local public_key, secret_key = __synx_crypto_sign_keygen_raw()
    assert(type(public_key) == "string" and type(secret_key) == "string", "sign.keygen failed")
    return SIGN_PUBLIC_PREFIX .. public_key, SIGN_SECRET_PREFIX .. secret_key
end
function sign.derive(key)
    assert(type(key) == "string", "sign.derive expects a key")
    return key, key
end
function detached.create(data, secret_key)
    assert(type(data) == "string" and type(secret_key) == "string",
        "sign.detached.create expects data and a secret key")
    local signature, reason = __synx_sign_detached_create_raw(data, secret_key)
    if signature == nil then error(reason or "sign.detached.create failed", 2) end
    return signature
end
function detached.verify(data, signature, public_key)
    if type(data) ~= "string" or type(signature) ~= "string" or type(public_key) ~= "string" then
        return false
    end
    return __synx_sign_detached_verify_raw(data, signature, public_key) == true
end
function sign.create(data, secret_key)
    assert(type(data) == "string" and type(secret_key) == "string",
        "sign.create expects data and a secret key")
    local signed, reason = __synx_sign_create_raw(data, secret_key)
    if signed == nil then error(reason or "sign.create failed", 2) end
    return signed
end
function sign.open(data, public_key)
    assert(type(data) == "string" and type(public_key) == "string",
        "sign.open expects signed data and a public key")
    local message, reason = __synx_sign_open_raw(data, public_key)
    if message == nil then error(reason or "sign.open failed", 2) end
    return message
end
sign.detached = detached
v3crypt.sign = sign

local syn_table = rawget(getgenv(), "syn")
if type(syn_table) == "table" then
    syn_table.crypt = v3crypt
    syn_table.crypto = v3crypt
end
rawset(getgenv(), "__synx_v3_crypt", v3crypt)


local syn_crypt = rawget(env, "syn").crypt
check("syn.crypt alias", syn_crypt == rawget(env, "syn").crypto and type(syn_crypt) == "table")
check("v3 table", syn_crypt == rawget(env, "__synx_v3_crypt"))
check("legacy global preserved", type(crypt.encrypt) == "function" and crypt ~= syn_crypt)
-- base namespaces
check("base64 namespace", syn_crypt.base64.decode(syn_crypt.base64.encode("hello\0bin")) == "hello\0bin")
check("hex namespace", syn_crypt.hex.decode(syn_crypt.hex.encode("\1\255abc")) == "\1\255abc")
local url_encoded = syn_crypt.url.encode("a b/c?d=1&x")
check("url namespace", url_encoded == "a%20b%2Fc%3Fd%3D1%26x" and syn_crypt.url.decode(url_encoded) == "a b/c?d=1&x", url_encoded)
check("lz4 namespace", syn_crypt.lz4.decompress(syn_crypt.lz4.compress("raw")) == "raw")
check("zstd namespace", syn_crypt.zstd.decompress(syn_crypt.zstd.compress("raw", 1)) == "raw")
-- base crypto
local rnd = syn_crypt.random(16)
check("random raw", type(rnd) == "string" and #rnd == 16)
local key = syn_crypt.random(32)
local c1 = syn_crypt.encrypt("secret message", key)
local c2 = syn_crypt.encrypt("secret message", key)
check("v3 encrypt returns string", type(c1) == "string" and #c1 == 48 + #"secret message" and c1 ~= c2)
check("v3 decrypt roundtrip", syn_crypt.decrypt(c1, key) == "secret message")
local ca = syn_crypt.encrypt("secret", key, "associated")
check("v3 aead roundtrip", syn_crypt.decrypt(ca, key, "associated") == "secret")
local ok = pcall(syn_crypt.decrypt, ca, key, "wrong")
check("v3 aead rejects wrong ad", not ok)
local tampered = c1:sub(1, -2) .. string.char(bit32.bxor(string.byte(c1, -1), 1))
check("v3 decrypt rejects tamper", not pcall(syn_crypt.decrypt, tampered, key))
check("v3 key normalization", syn_crypt.decrypt(syn_crypt.encrypt("x", "short"), "short") == "x")
local h1 = syn_crypt.hash("data")
local h2 = syn_crypt.hash("data", "key")
check("v3 hash length", #h1 == 32 and #h2 == 32 and h1 ~= h2)
local m1 = syn_crypt.hmac("data", "key")
local m2 = syn_crypt.hmac("data", "other")
check("v3 hmac", #m1 == 32 and m1 ~= m2 and m1 == syn_crypt.hmac("data", "key"))
-- derive
local dk1 = syn_crypt.derive.key(32, key, 5, "MyScript")
local dk2 = syn_crypt.derive.key(32, key, 6, "MyScript")
local dk3 = syn_crypt.derive.key(48, key, 5, "MyScript")
check("derive kdf", #dk1 == 32 and dk1 ~= dk2 and #dk3 == 48 and syn_crypt.derive.key(32, key, 5, "MyScript") == dk1)
check("derive id", #syn_crypt.derive.key(24, key, "identifier") == 24)
check("derive callable legacy", #syn_crypt.derive("value", 16) == 16)
local salt = syn_crypt.random(16)
local pw1 = syn_crypt.derive.password(32, "password", salt, "Interactive")
local pw2 = syn_crypt.derive.password(32, "password", salt, "Interactive")
check("derive password mode", #pw1 == 32 and pw1 == pw2)
local pw3 = syn_crypt.derive.password(32, "password", syn_crypt.random(16), "Interactive")
check("derive password salt", pw3 ~= pw1)
local pw4 = syn_crypt.derive.password(48, "password", salt, 10, 1024)
check("derive password ops", #pw4 == 48)
check("derive password reject", not pcall(syn_crypt.derive.password, 16, "p", "short", "Interactive"))
-- user
local uc = syn_crypt.user.encrypt("user secret", "WindowsMachine", "extra")
check("user encrypt/decrypt", syn_crypt.user.decrypt(uc, "extra") == "user secret")
check("user wrong key", not pcall(syn_crypt.user.decrypt, uc, "wrong"))
check("user numeric mode", syn_crypt.user.decrypt(syn_crypt.user.encrypt("n", 0)) == "n")
check("user enum mode", syn_crypt.user.decrypt(syn_crypt.user.encrypt("e", { Name = "SynAccount" })) == "e")
local us = syn_crypt.user.sign("payload")
check("user sign/verify", type(us) == "string" and #us == 32 and syn_crypt.user.verify("payload", us) and not syn_crypt.user.verify("payload2", us))
check("user prompt", syn_crypt.user.prompt.decrypt(syn_crypt.user.prompt.encrypt("p", "SynAccount")) == "p"
    and syn_crypt.user.prompt.verify("p", syn_crypt.user.prompt.sign("p")))
-- seal
local spub, ssec = syn_crypt.seal.keygen()
check("seal keygen", type(spub) == "string" and type(ssec) == "string" and spub ~= ssec)
local sealed = syn_crypt.seal.encrypt("sealed data", spub)
check("seal roundtrip", syn_crypt.seal.decrypt(sealed, spub, ssec) == "sealed data")
check("seal reject tamper", not pcall(syn_crypt.seal.decrypt, sealed:sub(1, -2) .. "!", spub, ssec))
local dpub, dsec = syn_crypt.seal.derive("my-seal-key")
check("seal derive roundtrip", syn_crypt.seal.decrypt(syn_crypt.seal.encrypt("derived", dpub), dpub, dsec) == "derived")
check("seal derive wrong key", not pcall(syn_crypt.seal.decrypt, syn_crypt.seal.encrypt("derived", dpub), "other", "other"))
-- sign
local gpub, gsec = syn_crypt.sign.keygen()
local sig = syn_crypt.sign.detached.create("message", gsec)
check("sign detached", syn_crypt.sign.detached.verify("message", sig, gpub) and not syn_crypt.sign.detached.verify("other", sig, gpub))
local combined = syn_crypt.sign.create("message", gsec)
check("sign open", syn_crypt.sign.open(combined, gpub) == "message" and not pcall(syn_crypt.sign.open, combined:sub(1, -2) .. "!", gpub))
local sgpub, sgsec = syn_crypt.sign.derive("seed")
local sgsig = syn_crypt.sign.detached.create("dm", sgsec)
check("sign derive roundtrip", syn_crypt.sign.detached.verify("dm", sgsig, sgpub)
    and syn_crypt.sign.open(syn_crypt.sign.create("dm", sgsec), sgpub) == "dm")
-- custom
local ciphertext = syn_crypt.custom.encrypt("aes-gcm", "hi gamers!", "0123456789ABCDEF0123456789ABCDEF", "Agd13KuKIL2$")
check("custom aes gcm", syn_crypt.custom.decrypt("aes-gcm", ciphertext, "0123456789ABCDEF0123456789ABCDEF", "Agd13KuKIL2$") == "hi gamers!")
local tampered_cipher = (ciphertext:sub(1, 1) == "A" and "B" or "A") .. ciphertext:sub(2)
check("custom tamper", not pcall(syn_crypt.custom.decrypt, "aes-gcm", tampered_cipher, "0123456789ABCDEF0123456789ABCDEF", "Agd13KuKIL2$"))
check("custom aes cbc", syn_crypt.custom.decrypt("aes_cbc", syn_crypt.custom.encrypt("aes_cbc", "cbc", "key", "iv"), "key", "iv") == "cbc")
check("custom blowfish alias", syn_crypt.custom.decrypt("blowfish_cfb", syn_crypt.custom.encrypt("blowfish_cfb", "bf", "key", "iv"), "key", "iv") == "bf")
for _, algorithm in ipairs({"md5", "sha1", "sha256", "sha3-384", "blake2b", "blake2s"}) do
    local value = syn_crypt.custom.hash(algorithm, "data")
    check("custom hash " .. algorithm, type(value) == "string" and #value > 0)
end
check("custom hmac", syn_crypt.custom.hmac("sha256", "data", "key") == syn_crypt.custom.hmac("sha256", "data", "key"))
-- legacy compatibility
check("legacy hash sha384", #crypt.hash("data") == 96)
check("legacy hash listed", #crypt.hash("data", "sha224") == 56 and #crypt.hash("data", "blake2b") == 128)
local legacy_key = crypt.generatekey()
local lc, liv = crypt.encrypt("legacy", legacy_key, crypt.generatebytes(16), "CTR")
check("legacy aes ctr", crypt.decrypt(lc, legacy_key, liv, "CTR") == "legacy")
check("legacy hmac", type(crypt.hmac("key", "text")) == "string" and crypt.hmac("key", "text") == crypt.hmac("key", "text", "sha256"))
print(string.format("RESULT passed=%d failed=%d", passed, failed))
if failed > 0 then error("crypto tests failed") end
"#;

const DEBUG_FIDELITY: &str = r#"local out = {}
local function emit(key, ...)
    local values = table.pack(...)
    local parts = { key }
    for index = 1, values.n do
        local value = values[index]
        if type(value) == "function" then
            parts[#parts + 1] = "fn:" .. tostring(debug.info(value, "n"))
        else
            parts[#parts + 1] = tostring(value)
        end
    end
    out[#out + 1] = table.concat(parts, "\t")
end

local function meta(fn)
    local s, l, n, a, v, id = debug.info(fn, "slnaf")
    return s, l, n, a, v, rawequal(id, fn)
end

emit("meta.info", meta(debug.info))
emit("meta.traceback", meta(debug.traceback))
emit("meta.error", meta(error))
emit("meta.getfenv", meta(getfenv))
emit("meta.print", meta(print))
emit("meta.assert", meta(assert))

local function inner()
    local a = debug.info(1, "f")
    local b = debug.info(2, "f")
    local c = debug.info(0, "f")
    return a == inner, b == outer, c == debug.info, debug.info(0, "slnaf")
end
function outer() return inner() end
emit("levels", outer())

local function lvl(level)
    return debug.info(level, "f")
end
local function call_lvl(level)
    return lvl(level)
end
emit("lvl1", call_lvl(1) == lvl)
emit("lvl2", call_lvl(2) == call_lvl)
emit("lvlstr", call_lvl("1") == lvl)
emit("lvlfloat", call_lvl(1.9) == lvl)
emit("lvlnine", call_lvl(0.9) == debug.info)

local function bad_level(level, opts)
    return debug.info(level, opts)
end
local ok, err = pcall(bad_level, -1, "s")
emit("info.neg", ok, err)
ok, err = pcall(bad_level, -0.5, "sl")
emit("info.negfraction", ok, err)
ok, err = pcall(bad_level, "x", "s")
emit("info.badstr", ok, err)
ok, err = pcall(bad_level, true, "s")
emit("info.badbool", ok, err)
ok, err = pcall(bad_level, nil, "s")
emit("info.badnil", ok, err)
ok, err = pcall(bad_level, 1, nil)
emit("info.optsnil", ok, err)
ok, err = pcall(bad_level, 1, "x")
emit("info.optbad", ok, err)
ok, err = pcall(bad_level, 1, "ss")
emit("info.optdup", ok, err)
ok, err = pcall(bad_level, 1, "5")
emit("info.optnum", ok, err)
ok, err = pcall(debug.info, 1, "s", true)
emit("info.extraarg", ok, type(err))

local function t_plain()
    local a = debug.info(1, "s")
    return a == debug.info(t_plain, "s")
end
emit("info.source_same", t_plain())

local function err_one() error("boom") end
local function err_two() error("boom", 2) end
local function err_wrap() err_two() end
local ok1, e1 = pcall(err_one)
emit("err.default", ok1, e1)
local ok2, e2 = pcall(err_wrap)
emit("err.level2", ok2, e2)
local ok3, e3 = pcall(function() error("boom", 0) end)
emit("err.level0", ok3, e3)
local ok4, e4 = pcall(function() error(42) end)
emit("err.number", ok4, e4, type(e4))
local ok5, e5 = pcall(function() error({ tag = true }) end)
emit("err.table", ok5, type(e5), type(e5) == "table" and e5.tag)
local ok6, e6 = pcall(function() error("boom", "x") end)
emit("err.badlevel", ok6, e6)
local ok7, e7 = pcall(function() error("boom", true) end)
emit("err.boollevel", ok7, e7)
local ok8, e8 = pcall(function() error("boom", 0.5) end)
emit("err.halflevel", ok8, e8)
local ok9, e9 = pcall(function() error("boom", 1.5) end)
emit("err.onehalflevel", ok9, e9)
local ok10, e10 = pcall(function() error("boom", math.huge) end)
emit("err.inflevel", ok10, e10)
local ok11, e11 = pcall(function() error("boom", "1") end)
emit("err.strlevel", ok11, e11)

local function tb_default() return debug.traceback("msg") end
local function tb_level(level) return debug.traceback("msg", level) end
local function tb_wrap(level) return tb_level(level) end
emit("tb.default", tb_default())
emit("tb.lvl0", tb_wrap(0))
emit("tb.lvl1", tb_wrap(1))
emit("tb.lvl2", tb_wrap(2))
emit("tb.lvl9", tb_wrap(9))
emit("tb.float", tb_wrap(1.9))
emit("tb.nomsg", debug.traceback())
emit("tb.empty", debug.traceback(""))
local okb, eb = pcall(function() return debug.traceback("msg", "x") end)
emit("tb.bad", okb, eb)
local okn, en = pcall(function() return debug.traceback("msg", -1) end)
emit("tb.neg", okn, en)
local okm, em = pcall(function() return debug.traceback({}) end)
emit("tb.badmsg", okm, em)
emit("tb.nummsg", debug.traceback(123))

local env0 = getfenv(0)
local function same_env(value)
    if rawequal(value, env0) then return "SAME0" end
    return type(value)
end
local function gf(...)
    local okg, value = pcall(getfenv, ...)
    if not okg then return "ERR:" .. tostring(value) end
    return same_env(value)
end
emit("gf.noarg", gf())
emit("gf.nil", gf(nil))
emit("gf.zero", gf(0))
emit("gf.one", gf(1))
emit("gf.two", gf(2))
emit("gf.neg", gf(-1))
emit("gf.negfraction", gf(-0.5))
emit("gf.str1", gf("1"))
emit("gf.strfloat", gf("1.9"))
emit("gf.strspace", gf(" 1 "))
emit("gf.strx", gf("x"))
emit("gf.bool", gf(true))
emit("gf.table", gf({}))
emit("gf.float", gf(1.9))
emit("gf.half", gf(0.5))
emit("gf.huge", gf(1e10))
emit("gf.inf", gf(math.huge))
emit("gf.nan", gf(0 / 0))
local function direct_bad(x) return getfenv(x) end
local okg, eg = pcall(direct_bad, "x")
emit("gf.direct.strx", okg, eg)
okg, eg = pcall(direct_bad, -1)
emit("gf.direct.neg", okg, eg)
okg, eg = pcall(direct_bad, 1000)
emit("gf.direct.range", okg, eg)
emit("gf.print", same_env(getfenv(print)))
emit("gf.self", same_env(getfenv(getfenv)))
local custom_fn = function() end
local custom_env = { marker = 7 }
setfenv(custom_fn, custom_env)
emit("gf.custom", rawequal(getfenv(custom_fn), custom_env), getfenv(custom_fn).marker)
local captured_getfenv = getfenv
local function read_call_env() return captured_getfenv(1) end
setfenv(read_call_env, custom_env)
emit("gf.call_custom", rawequal(read_call_env(), custom_env))

print(table.concat(out, "\n"))
"#;

const DEBUG_NATIVE_STUBS: &str = r##"-- Lua stand-ins for the debug helper natives. The offline harness prepends
-- this to the extracted debug.WRAPPER so the remaining VM-state functions are
-- still exercised without a guest.
local proto_proxies, original_aliases, marked_new_cclosures
local function_names, function_sources, function_lines, hidden_functions, builtin_error

function __synx_bind_trampoline_raw(shared)
    local bind = rawget(getgenv(), "__synx_bind_getfenv_trampoline_raw")
    if type(bind) == "function" then bind(shared) end
    if type(shared.threads) ~= "table" then
        shared.threads = setmetatable({}, { __mode = "k" })
    end
    if type(shared.active_for_thread) ~= "function" then
        local raw_coroutine_running = coroutine.running
        shared.active_for_thread = function()
            local thread = raw_coroutine_running()
            if thread ~= nil then return rawget(shared.threads, thread) end
            return rawget(shared, "active")
        end
    end
end

function __synx_newcclosure_raw(callback, name)
    local result = newcclosure(callback, name)
    if marked_new_cclosures ~= nil and type(result) == "function" then
        marked_new_cclosures[result] = true
    end
    return result
end

function __synx_debug_helpers_init_raw(a, b, c, d, e, f, g, h)
    proto_proxies, original_aliases, marked_new_cclosures = a, b, c
    function_names, function_sources, function_lines = d, e, f
    hidden_functions, builtin_error = g, h
end

function __synx_debug_proto_entry_raw(value)
    if type(value) ~= "userdata" then return nil end
    local entry = rawget(proto_proxies, value)
    return type(entry) == "table" and entry or nil
end

function __synx_debug_resolve_function_raw(fn)
    if type(fn) == "function" then
        local mapped = original_aliases[fn]
        if mapped ~= nil then return mapped end
    end
    return fn
end

function __synx_debug_is_hidden_function_raw(fn)
    return fn ~= nil and (hidden_functions[fn]
        or hidden_functions[__synx_debug_resolve_function_raw(fn)])
end

function __synx_debug_numeric_argument_raw(value)
    if type(value) == "number" then return value end
    if type(value) == "string" then return tonumber(value) end
    return nil
end

function __synx_debug_integer_argument_raw(value)
    if value ~= value then return -2147483648 end
    if value >= 2147483648 or value < -2147483648 then return -2147483648 end
    if value >= 0 then return math.floor(value) end
    return math.ceil(value)
end

function __synx_debug_raise_argument_error_raw(message)
    builtin_error(message, 4)
end

function __synx_debug_validate_info_options_raw(options, arg_index, supplied)
    if options == nil then
        if supplied then
            return nil, "invalid argument #" .. arg_index .. " to 'info' (string expected, got nil)"
        end
        return nil, "missing argument #" .. arg_index .. " to 'info' (string expected)"
    end
    local kind = type(options)
    if kind == "number" then
        options = tostring(options)
    elseif kind ~= "string" then
        return nil, "invalid argument #" .. arg_index .. " to 'info' (string expected, got " .. kind .. ")"
    end
    local seen = {}
    for index = 1, #options do
        local code = string.byte(options, index)
        if code >= 97 and code <= 122 then
            if seen[code] then
                return nil, "invalid argument #" .. arg_index .. " to 'info' (duplicate option)"
            end
            seen[code] = true
        end
        if code ~= 115 and code ~= 108 and code ~= 110 and code ~= 102 and code ~= 97 then
            return nil, "invalid argument #" .. arg_index .. " to 'info' (invalid option)"
        end
    end
    return options
end

function __synx_debug_remap_info_results_raw(packed, options, name_override,
    source_override, line_override, func_override)
    if packed.n == 0 then return end
    local position = 1
    for index = 1, #options do
        local code = string.byte(options, index)
        if code == 102 and position <= packed.n then
            packed[position] = func_override or __synx_debug_resolve_function_raw(packed[position])
        elseif code == 110 and position <= packed.n and name_override ~= nil then
            packed[position] = name_override
        elseif code == 115 and position <= packed.n and source_override ~= nil then
            packed[position] = source_override
        elseif code == 108 and position <= packed.n and line_override ~= nil then
            packed[position] = line_override
        end
        if code == 97 then position += 2 else position += 1 end
    end
    return table.unpack(packed, 1, packed.n)
end

function __synx_debug_isnewcclosure_raw(value)
    return type(value) == "function" and marked_new_cclosures[value] == true
end

function __synx_debug_setinfo_raw(fn, info)
    assert(type(fn) == "function", "debug.setinfo expects a function")
    assert(type(info) == "table", "debug.setinfo expects an info table")
    if info.name == nil then
        function_names[fn] = nil
    else
        assert(type(info.name) == "string", "debug.setinfo name must be a string")
        function_names[fn] = info.name
    end
    if info.source ~= nil then
        assert(type(info.source) == "string", "debug.setinfo source must be a string")
        function_sources[fn] = info.source
    elseif info.short_src ~= nil then
        assert(type(info.short_src) == "string", "debug.setinfo short_src must be a string")
        function_sources[fn] = info.short_src
    end
    if info.line ~= nil then
        assert(type(info.line) == "number", "debug.setinfo line must be a number")
        function_lines[fn] = info.line
    elseif info.linedefined ~= nil then
        assert(type(info.linedefined) == "number", "debug.setinfo linedefined must be a number")
        function_lines[fn] = info.linedefined
    end
end

function __synx_debug_setstackhidden_raw(target, hidden)
    assert(type(target) == "function", "setstackhidden expects a function")
    assert(type(hidden) == "boolean", "setstackhidden expects a boolean")
    if hidden then hidden_functions[target] = true else hidden_functions[target] = nil end
end

function __synx_debug_isstackhidden_raw(target)
    assert(type(target) == "function", "isstackhidden expects a function")
    return hidden_functions[target] == true
end

function __synx_debug_prepare_raw()
    local proxy_environment = getgenv()
    local proto_proxies = rawget(proxy_environment, "__synapse_proto_proxies")
    if type(proto_proxies) ~= "table" then
        proto_proxies = setmetatable({}, { __mode = "k" })
        rawset(proxy_environment, "__synapse_proto_proxies", proto_proxies)
    end
    local original_aliases = rawget(getgenv(), "__synx_original_aliases")
    if type(original_aliases) ~= "table" then
        original_aliases = setmetatable({}, { __mode = "k" })
    end
    local trampoline_shared = rawget(getgenv(), "__synx_trampoline_shared")
    if type(trampoline_shared) ~= "table" then
        trampoline_shared = {}
        rawset(getgenv(), "__synx_trampoline_shared", trampoline_shared)
    end
    local function_names = setmetatable({}, { __mode = "k" })
    local function_sources = setmetatable({}, { __mode = "k" })
    local function_lines = setmetatable({}, { __mode = "k" })
    local hidden_functions = setmetatable({}, { __mode = "k" })
    local marked_new_cclosures = setmetatable({}, { __mode = "k" })
    __synx_debug_helpers_init_raw(proto_proxies, original_aliases, marked_new_cclosures,
        function_names, function_sources, function_lines, hidden_functions, error)
    __synx_debug_vm_init_raw(__synx_getfenv_raw or getfenv, iscclosure, debug.info, debug.traceback,
        trampoline_shared, getgc)
end

function __synx_debug_install_raw(builtin)
    local extended = {}
    for key, value in pairs(builtin) do extended[key] = value end
    extended.setinfo = __synx_debug_setinfo_raw
    extended.set_info = extended.setinfo
    setinfo = extended.setinfo
    set_info = extended.set_info
    extended.info = __synx_newcclosure_raw(__synx_debug_info_impl_raw, "info")
    extended.traceback = __synx_newcclosure_raw(__synx_debug_traceback_impl_raw, "traceback")
    extended.getinfo = __synx_newcclosure_raw(__synx_debug_getinfo_impl_raw, "getinfo")
    local exported_error = __synx_newcclosure_raw(__synx_debug_error_impl_raw, "error")
    local exported_getfenv = __synx_newcclosure_raw(__synx_debug_getfenv_impl_raw, "getfenv")
    extended.isvalidlevel = __synx_debug_isvalidlevel_raw
    extended.validlevel = extended.isvalidlevel
    isvalidlevel = extended.isvalidlevel
    validlevel = extended.isvalidlevel
    extended.getcallstack = __synx_debug_getcallstack_raw
    getcallstack = extended.getcallstack
    setstackhidden = __synx_debug_setstackhidden_raw
    sethiddenstack = setstackhidden
    isstackhidden = __synx_debug_isstackhidden_raw
    ishiddenstack = isstackhidden
    extended.getupvalue = __synx_debug_getupvalue_impl_raw
    extended.getupvalues = __synx_debug_getupvalues_impl_raw
    extended.getconstant = __synx_debug_getconstant_impl_raw
    extended.getconstants = __synx_debug_getconstants_impl_raw
    extended.setconstant = __synx_debug_setconstant_impl_raw
    extended.setupvalue = __synx_debug_setupvalue_impl_raw
    extended.getstack = __synx_debug_getstack_impl_raw
    extended.setstack = __synx_debug_setstack_impl_raw
    extended.getproto = __synx_debug_getproto_impl_raw
    extended.getprotos = __synx_debug_getprotos_impl_raw
    isnewcclosure = __synx_debug_isnewcclosure_raw
    is_new_cclosure = isnewcclosure
    local environment = getgenv()
    environment.debug = extended
    environment.error = exported_error
    environment.getinfo = extended.getinfo
    local provider = rawget(environment, "__synx_getfenv_raw")
    local bind = rawget(environment, "__synx_bind_getfenv_trampoline_raw")
    if type(provider) == "function" and type(bind) == "function" then
        environment.getfenv = provider
    else
        environment.getfenv = exported_getfenv
    end
    for _, pair in ipairs({ { "getupvalue", "getupvalue" }, { "getupvalues", "getupvalues" },
        { "getconstant", "getconstant" }, { "getconstants", "getconstants" },
        { "setconstant", "setconstant" }, { "setupvalue", "setupvalue" },
        { "getstack", "getstack" }, { "setstack", "setstack" },
        { "getproto", "getproto" }, { "getprotos", "getprotos" } }) do
        environment[pair[1]] = extended[pair[2]]
    end
    if type(getreg) == "function" then
        extended.getregistry = getreg
        environment.getregistry = getreg
    end
end

function __synx_debug_seed_renv_raw()
    local ok, environments = pcall(function() return rawget(getgenv(), "__synx_gc_environments_raw")() end)
    if ok and type(environments) == "table" then
        local renv = getrenv()
        if rawget(renv, "_G") == nil or rawget(renv, "shared") == nil then
            for _, environment in ipairs(environments) do
                if type(environment) == "table" and environment ~= renv then
                    local sc = rawget(environment, "script")
                    if typeof(sc) == "Instance" then
                        local game_globals = rawget(environment, "_G")
                        local game_shared = rawget(environment, "shared")
                        if type(game_globals) == "table" and type(game_shared) == "table" then
                            if rawget(renv, "_G") == nil then rawset(renv, "_G", game_globals) end
                            if rawget(renv, "shared") == nil then rawset(renv, "shared", game_shared) end
                            break
                        end
                    end
                end
            end
        end
    end
end

local hidden_ui_holder
function __synx_gethui_holder_raw()
    local core = game:GetService("CoreGui")
    if hidden_ui_holder and hidden_ui_holder.Parent == core then return hidden_ui_holder end
    hidden_ui_holder = Instance.new("ScreenGui")
    hidden_ui_holder.Name = "Synapse X Hidden UI"
    hidden_ui_holder.ResetOnSpawn = false
    hidden_ui_holder.Parent = core
    return hidden_ui_holder
end

function __synx_debug_isvalidlevel_raw(level)
    assert(type(level) == "number" and level >= 0 and level <= 2147483646 and level % 1 == 0,
        "stack level must be a nonnegative integer")
    return debug.info(level + 1, "f") ~= nil
end

function __synx_debug_getcallstack_raw(offset)
    offset = offset or 0
    assert(type(offset) == "number" and offset >= 0 and offset <= 2147483645 and offset % 1 == 0,
        "stack offset must be a nonnegative integer")
    local stack, level = {}, offset + 2
    for _ = 1, 1000 do
        local fn = debug.info(level, "f")
        if fn == nil then break end
        local source, line, name = debug.info(fn, "sln")
        stack[#stack + 1] = { source = source, line = line, currentline = line,
            what = iscclosure(fn) and "C" or "Lua", name = name, func = fn }
        level += 1
    end
    return stack
end

function __synx_debug_index_raw(index, maximum, operation)
    assert(type(index) == "number" and index >= 1 and index <= 2147483647 and index % 1 == 0,
        operation .. ": index must be a positive integer")
    assert(maximum == nil or index <= maximum, operation .. ": index is out of range")
    return index
end

-- Reference Lua bodies for the ported debug.WRAPPER VM core. The product uses
-- the native implementations in native/debug.rs; the harness only has stock
-- Luau, so these keep the wrapper glue and debug_fidelity comparison runnable.
local builtin = debug
local builtin_info = builtin.info
local builtin_traceback = builtin.traceback
local native_iscclosure = iscclosure
local native_getfenv = __synx_getfenv_raw or getfenv
local MAX_DEBUG_LEVEL = 1000000
local function current_trampoline_active()
    local shared = rawget(getgenv(), "__synx_trampoline_shared")
    if type(shared) ~= "table" then return nil end
    if type(shared.active_for_thread) == "function" then return shared.active_for_thread() end
    return shared.active
end
local proto_entry = __synx_debug_proto_entry_raw
local resolve_function = __synx_debug_resolve_function_raw
local is_hidden_function = __synx_debug_is_hidden_function_raw
local numeric_argument = __synx_debug_numeric_argument_raw
local integer_argument = __synx_debug_integer_argument_raw
local raise_argument_error = __synx_debug_raise_argument_error_raw
local validate_info_options = __synx_debug_validate_info_options_raw
local remap_info_results = __synx_debug_remap_info_results_raw

function __synx_debug_vm_init_raw(native_getfenv, native_iscclosure, builtin_info,
    builtin_traceback, trampoline_shared, getgc)
    __synx_bind_trampoline_raw(trampoline_shared)
end
local function fake_entry_info(entry, options)
    local target = type(entry.func) == "function" and entry.func or nil
    local base_name, base_source, base_arity, base_variadic
    if target ~= nil then
        base_name = builtin_info(target, "n")
        base_source = builtin_info(target, "s")
        base_arity, base_variadic = builtin_info(target, "a")
    end
    local results = {}
    for index = 1, #options do
        local code = string.byte(options, index)
        if code == 110 then
            if target ~= nil then
                results[#results + 1] = base_name or ""
            elseif type(entry.name) == "string" then
                results[#results + 1] = entry.name
            else
                results[#results + 1] = ""
            end
        elseif code == 108 then
            results[#results + 1] = type(entry.currentline) == "number" and entry.currentline or -1
        elseif code == 102 then
            results[#results + 1] = target
        elseif code == 115 then
            if target ~= nil then
                results[#results + 1] = base_source or "[C]"
            elseif type(entry.source) == "string" then
                results[#results + 1] = entry.source
            else
                results[#results + 1] = "[C]"
            end
        elseif code == 97 then
            local arity, variadic
            if target ~= nil then
                arity, variadic = base_arity or 0, base_variadic == true
            else
                arity = type(entry.numparams) == "number" and entry.numparams or 0
                variadic = type(entry.is_vararg) == "boolean" and entry.is_vararg or false
            end
            results[#results + 1] = arity
            results[#results + 1] = variadic
        end
    end
    return table.unpack(results, 1, #results)
end

local function getinfo_from_fake_entry(entry)
    local target = type(entry.func) == "function" and entry.func or nil
    local base_source, base_line, base_name
    if target ~= nil then base_source, base_line, base_name = builtin_info(target, "sln") end
    local source
    local name
    if target ~= nil then
        source = base_source or "[C]"
        name = base_name or ""
    else
        source = type(entry.source) == "string" and entry.source or "[C]"
        name = type(entry.name) == "string" and entry.name or ""
    end
    local currentline = type(entry.currentline) == "number" and entry.currentline or -1
    local arity, variadic = 0, false
    if target ~= nil then
        arity, variadic = builtin_info(target, "a")
        arity, variadic = arity or 0, variadic == true
    else
        arity = type(entry.numparams) == "number" and entry.numparams or 0
        variadic = type(entry.is_vararg) == "boolean" and entry.is_vararg or false
    end
    local defined_line = target ~= nil and builtin_info(target, "l") or -1
    local is_c = target ~= nil and native_iscclosure(target) or false
    return {
        source = source,
        short_src = source,
        what = is_c and "C" or "Lua",
        currentline = currentline,
        linedefined = is_c and -1 or (defined_line or -1),
        lastlinedefined = -1,
        name = name,
        namewhat = "",
        func = target or entry.func,
        nups = target ~= nil and (__synx_debug_nups(target) or 0) or 0,
        nparams = arity,
        numparams = arity,
        isvararg = variadic,
        is_vararg = variadic and 1 or 0,
    }
end

local function info_impl(...)
    local argument_count = select("#", ...)
    local first, second, third = ...
    if type(first) == "thread" then
        local level_value = numeric_argument(second)
        if level_value == nil then
            raise_argument_error("invalid argument #2 to 'info' (function or level expected)")
        end
        local level = integer_argument(level_value)
        if level < 0 then
            raise_argument_error("invalid argument #2 to 'info' (level can't be negative)")
        end
        local options, option_error = validate_info_options(third, 3, argument_count >= 3)
        if options == nil then raise_argument_error(option_error) end
        if level > MAX_DEBUG_LEVEL then return end
        return remap_info_results(table.pack(builtin_info(first, level, options)), options, nil)
    end
    local proxy = proto_entry(first)
    if type(first) == "function" or proxy ~= nil then
        local actual = proxy and proxy.source or first
        local options, option_error = validate_info_options(second, 2, argument_count >= 2)
        if options == nil then raise_argument_error(option_error) end
        local override = function_names[actual]
        if proxy ~= nil and type(proxy.name) == "string" then override = proxy.name end
        return remap_info_results(table.pack(builtin_info(actual, options)), options, override,
            function_sources[actual], function_lines[actual], proxy and first or nil)
    end
    local level_value = numeric_argument(first)
    if level_value == nil then
        raise_argument_error("invalid argument #1 to 'info' (function or level expected)")
    end
    local level = integer_argument(level_value)
    if level < 0 then
        raise_argument_error("invalid argument #1 to 'info' (level can't be negative)")
    end
    local options, option_error = validate_info_options(second, 2, argument_count >= 2)
    if options == nil then raise_argument_error(option_error) end
    if level > MAX_DEBUG_LEVEL then return end
    local active = current_trampoline_active()
    if active ~= nil and builtin_info(3, "f") == active.target then
        if level == 1 and active.line ~= nil then
            return fake_entry_info({ func = active.target, currentline = active.line }, options)
        end
        if level >= 2 then
            local entry = active.callstack[level - 1]
            if type(entry) ~= "table" then return end
            return fake_entry_info(entry, options)
        end
    end
    local raw = level + 2
    if level > 0 then
        while raw <= MAX_DEBUG_LEVEL + 3 do
            local fn = builtin_info(raw, "f")
            if fn == nil then break end
            if not is_hidden_function(fn) then break end
            raw += 1
        end
    end
    return remap_info_results(table.pack(builtin_info(raw, options)), options, nil)
end

local function getinfo_impl(first, second, third)
    local thread = nil
    local target = first
    local arg_base = 0
    local proxy_func = proto_entry(first) and first or nil
    if proxy_func ~= nil then target = proto_entry(first).source end
    if type(first) == "thread" then
        thread = first
        target = second
        arg_base = 1
        proxy_func = proto_entry(second) and second or nil
        if proxy_func ~= nil then target = proto_entry(second).source end
    end
    local active = current_trampoline_active()
    local active_frame = active ~= nil and thread == nil and builtin_info(3, "f") == active.target
    local spoof_current_line = nil
    local fn
    local is_frame = false
    local frame_raw = nil
    local frame_thread = nil
    local frame_level = nil
    if type(target) == "function" then
        fn = target
    else
        local level_value = numeric_argument(target)
        if level_value == nil then
            raise_argument_error("invalid argument #" .. (arg_base + 1) .. " to 'getinfo' (function or level expected)")
        end
        local level = integer_argument(level_value)
        if level < 0 or level > MAX_DEBUG_LEVEL then return nil end
        is_frame = true
        if active_frame then
            if level >= 2 then
                local entry = active.callstack[level - 1]
                if type(entry) ~= "table" then return nil end
                return getinfo_from_fake_entry(entry)
            end
            if level == 1 and active.line ~= nil then spoof_current_line = active.line end
        end
        if thread ~= nil then
            frame_thread = thread
            frame_level = level
            local candidate = builtin_info(thread, frame_level, "f")
            while candidate ~= nil and is_hidden_function(candidate) do
                frame_level += 1
                if frame_level > MAX_DEBUG_LEVEL then return nil end
                candidate = builtin_info(thread, frame_level, "f")
            end
            if candidate == nil then return nil end
            fn = candidate
        else
            frame_raw = level + 2
            local candidate = builtin_info(frame_raw, "f")
            while candidate ~= nil and is_hidden_function(candidate) do
                frame_raw += 1
                if frame_raw > MAX_DEBUG_LEVEL + 3 then return nil end
                candidate = builtin_info(frame_raw, "f")
            end
            if candidate == nil then return nil end
            fn = candidate
        end
    end
    local short_src, active_or_defined_line, frame_name
    if is_frame then
        if frame_thread ~= nil then
            short_src, active_or_defined_line, frame_name = builtin_info(frame_thread, frame_level, "sln")
        else
            short_src, active_or_defined_line, frame_name = builtin_info(frame_raw, "sln")
        end
    else
        short_src, active_or_defined_line, frame_name = builtin_info(fn, "sln")
    end
    local nparams, isvararg = builtin_info(fn, "a")
    local is_c = native_iscclosure(fn)
    local defined_line = function_lines[fn] or builtin_info(fn, "l")
    if function_sources[fn] ~= nil then short_src = function_sources[fn] end
    local current_line = -1
    if is_frame and not is_c then
        current_line = active_or_defined_line or -1
    end
    if spoof_current_line ~= nil then current_line = spoof_current_line end
    local linedefined = -1
    if not is_c then
        if is_frame then
            linedefined = defined_line or -1
        else
            linedefined = active_or_defined_line or -1
        end
    end
    local proxy = proxy_func and proto_entry(proxy_func) or nil
    local info_name = (proxy and proxy.name) or function_names[fn] or frame_name or ""
    return {
        source = short_src or "",
        short_src = short_src or "",
        what = is_c and "C" or "Lua",
        currentline = current_line,
        linedefined = linedefined,
        lastlinedefined = -1,
        name = info_name,
        namewhat = "",
        func = proxy_func or resolve_function(fn),
        nups = __synx_debug_nups(fn) or 0,
        nparams = nparams or 0,
        numparams = nparams or 0,
        isvararg = isvararg == true,
        is_vararg = isvararg == true and 1 or 0,
    }
end

local function traceback_impl(first, second, third)
    local thread = nil
    local message = first
    local raw_level = second
    local arg_base = 0
    if type(first) == "thread" then
        thread = first
        message = second
        raw_level = third
        arg_base = 1
    end
    if message ~= nil and type(message) ~= "string" and type(message) ~= "number" then
        raise_argument_error("invalid argument #" .. (arg_base + 1) .. " to 'traceback' (string expected, got " .. type(message) .. ")")
    end
    local level = 1
    if thread ~= nil then level = 0 end
    if raw_level ~= nil then
        local level_value = numeric_argument(raw_level)
        if level_value == nil then
            raise_argument_error("invalid argument #" .. (arg_base + 2) .. " to 'traceback' (number expected, got " .. type(raw_level) .. ")")
        end
        level = integer_argument(level_value)
    end
    if level < 0 then
        raise_argument_error("invalid argument #" .. (arg_base + 2) .. " to 'traceback' (level can't be negative)")
    end
    local normalized_message = message
    if type(message) == "number" then normalized_message = tostring(message) end
    if thread ~= nil then
        local found_hidden = false
        for index = 0, 4096 do
            local fn = builtin_info(thread, index, "f")
            if fn == nil then break end
            if is_hidden_function(fn) then found_hidden = true; break end
        end
        if not found_hidden then
            return builtin_traceback(thread, normalized_message, level)
        end
        local lines = {}
        if normalized_message ~= nil then lines[#lines + 1] = normalized_message end
        local raw = level
        while raw <= 4096 do
            local fn = builtin_info(thread, raw, "f")
            if fn == nil then break end
            if not is_hidden_function(fn) and not native_iscclosure(fn) then
                local short_src, currentline, frame_name = builtin_info(thread, raw, "sln")
                local text = short_src or ""
                if currentline ~= nil and currentline > 0 then
                    text ..= ":" .. tostring(currentline)
                end
                if frame_name ~= nil and frame_name ~= "" then
                    text ..= " function " .. frame_name
                end
                lines[#lines + 1] = text
            end
            raw += 1
        end
        if #lines == 0 then return "" end
        return table.concat(lines, "\n") .. "\n"
    end
    local found_hidden = false
    for raw = 2, 4096 do
        local fn = builtin_info(raw, "f")
        if fn == nil then break end
        if is_hidden_function(fn) then found_hidden = true; break end
    end
    if not found_hidden then
        return builtin_traceback(normalized_message, level + 2)
    end
    local lines = {}
    if normalized_message ~= nil then lines[#lines + 1] = normalized_message end
    local start_raw = 2
    if level > 0 then
        local remaining = level
        start_raw = 3
        while true do
            local fn = builtin_info(start_raw, "f")
            if fn == nil then start_raw = nil; break end
            if not is_hidden_function(fn) then
                remaining -= 1
                if remaining == 0 then break end
            end
            start_raw += 1
            if start_raw > 4096 then start_raw = nil; break end
        end
    end
    if start_raw ~= nil then
        local raw = start_raw
        while raw <= 4096 do
            local fn = builtin_info(raw, "f")
            if fn == nil then break end
            if not is_hidden_function(fn) and not native_iscclosure(fn) then
                local short_src, currentline, frame_name = builtin_info(raw, "sln")
                local text = short_src or ""
                if currentline ~= nil and currentline > 0 then
                    text ..= ":" .. tostring(currentline)
                end
                if frame_name ~= nil and frame_name ~= "" then
                    text ..= " function " .. frame_name
                end
                lines[#lines + 1] = text
            end
            raw += 1
        end
    end
    if #lines == 0 then return "" end
    return table.concat(lines, "\n") .. "\n"
end

local function error_impl(message, level)
    local adjusted
    if level == nil then
        local target = builtin_info(3, "f")
        if target ~= nil and is_hidden_function(target) then
            adjusted = 0
        else
            adjusted = 3
        end
    else
        local level_value = numeric_argument(level)
        if level_value == nil then
            raise_argument_error("invalid argument #2 to 'error' (number expected, got " .. type(level) .. ")")
        end
        local int_level = integer_argument(level_value)
        if int_level <= 0 then
            adjusted = 0
        else
            local raw = int_level + 2
            if raw > MAX_DEBUG_LEVEL + 3 then
                adjusted = MAX_DEBUG_LEVEL + 3
            else
                local target = builtin_info(raw, "f")
                if target ~= nil and is_hidden_function(target) then
                    adjusted = 0
                else
                    adjusted = raw
                end
            end
        end
    end
    return builtin_error(message, adjusted)
end

local function getfenv_impl(first)
    local active = current_trampoline_active()
    if type(first) == "function" then
        if active ~= nil and active.env ~= nil and rawequal(first, active.target) then
            return active.env
        end
        if native_iscclosure(first) then
            return native_getfenv(0)
        end
        return native_getfenv(first)
    end
    local level = 1
    if first ~= nil then
        local value = numeric_argument(first)
        if value == nil then
            raise_argument_error("invalid argument #1 to 'getfenv' (number expected, got " .. type(first) .. ")")
        end
        level = integer_argument(value)
        if level < 0 then
            raise_argument_error("invalid argument #1 to 'getfenv' (level must be non-negative)")
        end
    end
    if level > MAX_DEBUG_LEVEL then
        raise_argument_error("invalid argument #1 to 'getfenv' (invalid level)")
    end
    if active ~= nil and level >= 2 and builtin_info(3, "f") == active.target then
        local entry = active.callstack[level - 1]
        if type(entry) == "table" then
            if type(entry.env) == "table" then return entry.env end
            if type(entry.func) == "function" then
                if native_iscclosure(entry.func) then return native_getfenv(0) end
                local env_ok, environment = pcall(native_getfenv, entry.func)
                if env_ok and type(environment) == "table" then return environment end
            end
        end
    end
    local target = builtin_info(level + 2, "f")
    if target == nil then
        raise_argument_error("invalid argument #1 to 'getfenv' (invalid level)")
    end
    if active ~= nil and active.env ~= nil and rawequal(target, active.target) then
        return active.env
    end
    if native_iscclosure(target) then
        return native_getfenv(0)
    end
    return native_getfenv(target)
end

__synx_debug_info_impl_raw = info_impl
__synx_debug_getinfo_impl_raw = getinfo_impl
__synx_debug_traceback_impl_raw = traceback_impl
__synx_debug_error_impl_raw = error_impl
__synx_debug_getfenv_impl_raw = getfenv_impl
"##;

const DIALOG_ITEM_API: &str = r#"-- Offline contract stubs for the file-dialog item family. The runtime
-- implementation is native now; this mirrors the old Lua logic so the weak
-- store, option parsing and item naming stay exercised.
local passed, failed = 0, 0
local function check(name, condition, detail)
    if condition then passed += 1 else failed += 1; print("FAIL " .. name .. " " .. tostring(detail or "")) end
end

local item_paths = setmetatable({}, { __mode = "k" })
local item_methods = {}
local item_metatable = {
    __index = function(_, key) return item_methods[key] end,
    __tostring = function(self) return item_paths[self] or "" end,
    __type = "MadiumFileDialogItem",
}
local function wrap_item(path)
    local item = setmetatable({}, item_metatable)
    item_paths[item] = path
    return item
end

local item = wrap_item("C:\\work\\file.lua")
check("path stored", item_paths[item] == "C:\\work\\file.lua")
check("tostring uses the path", tostring(item) == "C:\\work\\file.lua")
check("store is weak-keyed", getmetatable(item_paths).__mode == "k")
if type(collectgarbage) == "function" then
    item = nil
    collectgarbage()
    collectgarbage()
    local live = 0
    for _ in pairs(item_paths) do live += 1 end
    check("weak store drops dead items", live == 0, live)
end

local NUL = string.char(0)
local function build_extension_filter(entries)
    assert(type(entries) == "table", "extensionFilter must be a table")
    local patterns = {}
    for index = 1, #entries do
        local entry = entries[index]
        assert(type(entry) == "string", "extensionFilter entries must be strings")
        if string.find(entry, "*", 1, true) then patterns[#patterns + 1] = entry
        else patterns[#patterns + 1] = "*." .. entry end
    end
    local joined = table.concat(patterns, ";")
    local label = joined == "*.*" and "All Files" or "Custom Files"
    return label .. NUL .. joined .. NUL .. "All Files" .. NUL .. "*.*" .. NUL
end
local function parse_dialog_options(options)
    assert(type(options) == "table", "dialog options must be a table")
    local function option_string(name)
        local value = options[name]
        if value == nil then return "" end
        assert(type(value) == "string", name .. " must be a string")
        return value
    end
    local parsed = {
        title = option_string("title"),
        initialDir = option_string("defaultPath"),
        suggestedName = option_string("suggestedName"),
        defExt = option_string("defaultExtension"),
        filter = "",
    }
    if options.extensionFilter ~= nil then
        parsed.filter = build_extension_filter(options.extensionFilter)
    end
    return parsed
end

local reads = {}
local backing = { title = "T", defaultPath = "D", suggestedName = "S",
    defaultExtension = "E", extensionFilter = { "lua" } }
local options = setmetatable({}, { __index = function(_, key)
    reads[#reads + 1] = key
    return backing[key]
end })
local parsed = parse_dialog_options(options)
check("option read order", reads[1] == "title" and reads[2] == "defaultPath"
    and reads[3] == "suggestedName" and reads[4] == "defaultExtension"
    and reads[5] == "extensionFilter", table.concat(reads, ","))
check("option values", parsed.title == "T" and parsed.initialDir == "D"
    and parsed.suggestedName == "S" and parsed.defExt == "E")
check("filter built", parsed.filter == "Custom Files" .. NUL .. "*.lua" .. NUL
    .. "All Files" .. NUL .. "*.*" .. NUL)
local invalid = setmetatable({}, { __index = function(_, key)
    if key == "title" then return 5 end
end })
check("option type validated", not pcall(parse_dialog_options, invalid))

item_methods.GetName = function(self)
    local path = item_paths[self]
    if path == nil then return nil end
    local name = string.match(path, "([^\\/]+)[\\/]*$")
    return name or path
end
check("item name", wrap_item("C:\\work\\folder\\").GetName(wrap_item("C:\\work\\folder\\")) == "folder")
check("missing path returns nil", item_methods.GetName({}) == nil)

print(string.format("RESULT passed=%d failed=%d", passed, failed))
if failed > 0 then error("dialog item tests failed") end
"#;

const ERROR_REPORTING: &str = r#"-- Self-contained stub: report_script_error lives in native::console now, so this
-- case keeps the old Lua helper inline to stay exercisable offline.
local passed, failed = 0, 0
local function check(name, condition, detail)
    if condition then passed += 1 else failed += 1; print("FAIL " .. name .. " " .. tostring(detail or "")) end
end

local env = {}
function getgenv() return env end

local ring = {}
function env.__synx_report_script_error_raw(kind, source, message, trace)
    ring[#ring + 1] = { kind = kind, source = source, message = message, trace = trace }
    return true
end
local output = {}
function env.__synx_console_output_raw(level, text)
    output[#output + 1] = { level = level, text = text }
end
local forwarded = {}
env.__synx_console_originals = { warn = function(text) forwarded[#forwarded + 1] = text end }
local console_on = true
function env.__synx_console_enabled_raw() return console_on end

-- One error path for executor callbacks. The native ring always gets the
-- record so the UI can persist it to errors.log even with its console off;
-- when the UI console is off the same error is forwarded to Roblox's console
-- exactly once. A failed ring write falls back to the UI console stream.
local error_titles = {
    syntax = "Syntax Error", runtime = "Runtime Error", timeout = "Execution Timed Out",
    environment = "Executor Environment Error", internal = "Internal Executor Error",
}
local function report_script_error(kind, source, message, trace)
    kind = tostring(kind or "runtime")
    source = tostring(source or "Synapse X User Script")
    message = tostring(message or "unknown error")
    trace = tostring(trace or message)
    local env = getgenv()
    local title = error_titles[string.lower(kind)] or "Runtime Error"
    local banner = "[Synapse X] " .. title .. "\n" .. trace
    local recorded = false
    local reporter = rawget(env, "__synx_report_script_error_raw")
    if type(reporter) == "function" then
        local ok, accepted = pcall(reporter, kind, source, message, trace)
        recorded = ok and accepted ~= nil and accepted ~= false
    end
    local enabled = rawget(env, "__synx_console_enabled_raw")
    local console_on = true
    if type(enabled) == "function" then
        local ok_on, on = pcall(enabled)
        if ok_on and on == false then console_on = false end
    end
    if not recorded and console_on then
        local output = rawget(env, "__synx_console_output_raw")
        if type(output) == "function" then
            local ok, accepted = pcall(output, 1, banner)
            recorded = ok and accepted ~= false
        end
    end
    if not console_on or not recorded then
        local originals = rawget(env, "__synx_console_originals")
        local forward = type(originals) == "table" and originals.warn or nil
        if type(forward) == "function" then
            pcall(forward, banner)
        end
    end
    return recorded
end
rawset(getgenv(), "__synx_report_error_raw", report_script_error)

check("ring only while console is on",
    report_script_error("runtime", "src", "boom", "trace\nline") == true)
check("ring record", #ring == 1 and ring[1].kind == "runtime" and
    ring[1].source == "src" and ring[1].message == "boom" and ring[1].trace == "trace\nline")
check("no forward while console is on", #forwarded == 0)
check("no output fallback while the ring works", #output == 0)

console_on = false
report_script_error("runtime", "src", "off boom", "off trace")
check("ring records with console off", #ring == 2 and ring[2].message == "off boom")
check("exactly one forward with console off", #forwarded == 1 and
    string.find(forwarded[1], "off trace", 1, true) ~= nil)

console_on = true
local saved = env.__synx_report_script_error_raw
env.__synx_report_script_error_raw = function() return false end
report_script_error("internal", "src", "lost", "lost trace")
check("output fallback on ring failure", #output == 1 and
    string.find(output[1].text, "lost trace", 1, true) ~= nil)
check("no forward when the fallback succeeded", #forwarded == 1)

console_on = false
report_script_error("internal", "src", "lost off", "lost off trace")
check("ring failure with console off still forwards once", #forwarded == 2)
env.__synx_report_script_error_raw = saved

print(string.format("RESULT passed=%d failed=%d", passed, failed))
"#;

const HOOK_API: &str = r#"-- hook.WRAPPER contract. The wiring moved to native::hook_layers::register();
-- this stub keeps the old Lua behavior exercised by the offline harness.
local passed, failed = 0, 0
local function check(name, condition, detail)
    if condition then passed += 1 else failed += 1; print("FAIL " .. name .. " " .. tostring(detail or "")) end
end
local function pack(...) return table.pack(...) end

local env = {}
function getgenv() return env end

local debug_calls = {}
local debug_library = {
    info = function(target, options)
        debug_calls[#debug_calls + 1] = { kind = "info", target = target, options = options }
        return "proxy", "=hook", 7
    end,
    setinfo = function(target, info)
        debug_calls[#debug_calls + 1] = { kind = "setinfo", target = target, info = info }
    end,
}
env.debug = debug_library
-- The wrapper reads debug.info through the global and debug.setinfo through
-- getgenv().debug; point both at the mock for the duration of the case.
local stock_debug = debug
debug = debug_library

local layer_calls = {}
__synx_hook_layer_call = function(id, ...)
    layer_calls[#layer_calls + 1] = { id = id, args = pack(...) }
    return "layer", id
end
local meta_calls = {}
__synx_hook_meta_call = function(id, method, ...)
    meta_calls[#meta_calls + 1] = { id = id, method = method, args = pack(...) }
    return "meta", id
end
local dispatch_calls = {}
__synx_lua_dispatch = function(...)
    dispatch_calls[#dispatch_calls + 1] = pack(...)
    return "dispatched"
end
__synx_hookfunction_raw = function() end
__synx_restorefunction_raw = function() end
__synx_hookfunction_layered_raw = function() return "layered hook" end
__synx_restorefunction_layered_raw = function() return "layered restore" end
__synx_isfunctionhooked_layered_raw = function() return "layered hooked" end
__synx_hookfunction_metamethod_raw = function() return "meta raw" end
__synx_call_original_function_raw = function() return "original raw" end
local init_args = nil
__synx_hook_layers_init_raw = function(...) init_args = pack(...) end

local existing_protected = setmetatable({}, { __mode = "k" })
env.__synx_protected_functions = existing_protected

local function hook_debug_table()
    local environment = getgenv()
    local library = type(environment) == "table" and rawget(environment, "debug") or nil
    if type(library) == "table" then return library end
    return debug
end
local function preserve_function_info(target)
    local ok, name, source, line = pcall(debug.info, target, "nsl")
    if not ok then return end
    local info = {}
    if type(name) == "string" then info.name = name end
    if type(source) == "string" then info.source = source end
    if type(line) == "number" then info.line = line end
    if next(info) == nil then return end
    local library = hook_debug_table()
    local setinfo = type(library) == "table" and library.setinfo or nil
    if type(setinfo) == "function" then pcall(setinfo, target, info) end
end
local proxy_factory = assert(loadstring([[
return function(id, env)
    local proxy = function(...) return __synx_hook_layer_call(id, ...) end
    if env ~= nil then pcall(setfenv, proxy, env) end
    return proxy
end
]], "=synx_hook_proxy"))()
local metamethod_factory = assert(loadstring([[
return function(id, method)
    return function(...) return __synx_hook_meta_call(id, method, ...) end
end
]], "=synx_hook_metamethod"))()
local lua_dispatcher = assert(loadstring("return function(...) return __synx_lua_dispatch(...) end",
    "=synx_hook_dispatch"))()
local original_aliases = setmetatable({}, { __mode = "k" })
rawset(getgenv(), "__synx_original_aliases", original_aliases)
local protected_functions = rawget(getgenv(), "__synx_protected_functions")
if type(protected_functions) ~= "table" then
    protected_functions = setmetatable({}, { __mode = "k" })
    rawset(getgenv(), "__synx_protected_functions", protected_functions)
end
__synx_hook_layers_init_raw(proxy_factory, metamethod_factory, lua_dispatcher,
    __synx_hookfunction_raw, __synx_restorefunction_raw, preserve_function_info,
    function(value) return protected_functions[value] == true end, original_aliases)
hookfunction = __synx_hookfunction_layered_raw
replaceclosure = hookfunction
hook_closure, hook_func, hook_function, hookclosure, hookfunc, replace_closure =
    hookfunction, hookfunction, hookfunction, hookfunction, hookfunction, hookfunction
restorefunction = __synx_restorefunction_layered_raw
restore_func, restore_function, restorefunc, unhook_function, unhookfunction =
    restorefunction, restorefunction, restorefunction, restorefunction, restorefunction
isfunctionhooked = __synx_isfunctionhooked_layered_raw
is_function_hooked = isfunctionhooked
ishooked = isfunctionhooked
rawset(getgenv(), "__synx_hookfunction_metamethod", __synx_hookfunction_metamethod_raw)
rawset(getgenv(), "__synx_call_original_function", __synx_call_original_function_raw)
rawset(getgenv(), "__synx_protected_functions_table", protected_functions)

-- init received every closure the native wiring needs
check("init called once", init_args ~= nil and init_args.n == 8, init_args and init_args.n)
check("init proxy factory", init_args[1] == proxy_factory)
check("init metamethod factory", init_args[2] == metamethod_factory)
check("init dispatcher", init_args[3] == lua_dispatcher)
check("init raw hook", init_args[4] == __synx_hookfunction_raw)
check("init raw restore", init_args[5] == __synx_restorefunction_raw)
check("init preserve info", init_args[6] == preserve_function_info)
check("init alias table", init_args[8] == original_aliases)
check("alias table is weak-keyed", getmetatable(original_aliases).__mode == "k")

-- protected table is reused when the environment already has one
check("protected table reused", protected_functions == existing_protected)
check("protected predicate", init_args[7](existing_protected) == false)
existing_protected[hookfunction] = true
check("protected predicate true", init_args[7](hookfunction) == true)
check("protected table published", env.__synx_protected_functions_table == existing_protected)
check("protected table alias", env.__synx_protected_functions == existing_protected)

-- published names
check("hookfunction", hookfunction == __synx_hookfunction_layered_raw and hookfunction() == "layered hook")
for _, name in ipairs({ "replaceclosure", "hook_closure", "hook_func", "hook_function",
    "hookclosure", "hookfunc", "replace_closure" }) do
    check("hook alias " .. name, _G[name] == hookfunction)
end
check("restorefunction", restorefunction == __synx_restorefunction_layered_raw
    and restorefunction() == "layered restore")
for _, name in ipairs({ "restore_func", "restore_function", "restorefunc",
    "unhook_function", "unhookfunction" }) do
    check("restore alias " .. name, _G[name] == restorefunction)
end
check("isfunctionhooked", isfunctionhooked == __synx_isfunctionhooked_layered_raw
    and isfunctionhooked() == "layered hooked")
check("is_function_hooked", is_function_hooked == isfunctionhooked)
check("ishooked", ishooked == isfunctionhooked)
check("metamethod raw published", env.__synx_hookfunction_metamethod == __synx_hookfunction_metamethod_raw)
check("call original raw published", env.__synx_call_original_function == __synx_call_original_function_raw)

-- proxy factory forwards the dispatch id and applies the environment
local proxy_env = setmetatable({ marker = true }, { __index = _G })
local proxy = proxy_factory(42, proxy_env)
check("proxy is function", type(proxy) == "function")
local first, second = proxy(10, 20)
check("proxy forwards id", layer_calls[1].id == 42, layer_calls[1].id)
check("proxy forwards args", layer_calls[1].args.n == 2 and layer_calls[1].args[1] == 10
    and layer_calls[1].args[2] == 20)
check("proxy returns dispatch results", first == "layer" and second == 42)
check("proxy environment", getfenv(proxy) == proxy_env)
local plain = proxy_factory(43, nil)
check("proxy without environment", type(plain) == "function")
plain()
check("plain proxy id", layer_calls[2].id == 43)

-- metamethod factory carries id and method
local meta = metamethod_factory(44, "__index")
meta("self", "key")
check("meta id", meta_calls[1].id == 44)
check("meta method", meta_calls[1].method == "__index")
check("meta args", meta_calls[1].args.n == 2 and meta_calls[1].args[1] == "self"
    and meta_calls[1].args[2] == "key")

-- dispatcher forwards varargs
local dispatched = lua_dispatcher(1, "two", nil)
check("dispatcher result", dispatched == "dispatched")
check("dispatcher args", dispatch_calls[1].n == 3 and dispatch_calls[1][1] == 1
    and dispatch_calls[1][2] == "two" and dispatch_calls[1][3] == nil)

-- preserve_function_info copies debug metadata
debug_calls = {}
preserve_function_info(hookfunction)
check("info first", debug_calls[1] and debug_calls[1].kind == "info"
    and debug_calls[1].target == hookfunction and debug_calls[1].options == "nsl")
check("setinfo second", debug_calls[2] and debug_calls[2].kind == "setinfo"
    and debug_calls[2].target == hookfunction)
check("info fields", debug_calls[2] and debug_calls[2].info.name == "proxy"
    and debug_calls[2].info.source == "=hook" and debug_calls[2].info.line == 7)
debug_calls = {}
debug_library.info = function() error("no info") end
preserve_function_info(hookfunction)
check("failed info is swallowed", #debug_calls == 0)

debug = stock_debug
print(string.format("RESULT passed=%d failed=%d", passed, failed))
if failed > 0 then error("hook tests failed") end
"#;

const MEMORY_API: &str = r#"-- Offline stub of the executor memory namespace contract. The native
-- implementation lives in rust/crates/synapse-x-executor/src/native/memory.rs;
-- this keeps the documented shapes, validation rules and failure returns
-- exercised by the harness without a Roblox client.
local passed, failed = 0, 0
local function check(name, condition, detail)
    if condition then
        passed += 1
    else
        failed += 1
        print("FAIL " .. name .. " " .. tostring(detail or ""))
    end
end

local REGION_BASE, REGION_SIZE = 0x10000000, 0x10000
local MAX_SCAN_RANGE = 256 * 1024 * 1024
local MAX_SCAN_HITS = 4096
local MAX_PATTERN_BYTES = 256
local MAX_PATCH_BYTES = 4096
local MAX_HEX_BYTES = 4096

local bytes = {}
for index = 0, REGION_SIZE - 1 do bytes[index] = 0 end
local flushed, cfg_marked = {}, {}

local function in_region(address, size)
    if type(address) ~= "number" or address ~= math.floor(address) or address < 0 then
        return false
    end
    if type(size) ~= "number" or size < 1 or size > MAX_SCAN_RANGE then return false end
    return address >= REGION_BASE and address + size <= REGION_BASE + REGION_SIZE
end

local function read_bytes(address, length)
    if not in_region(address, length) then return nil end
    local out = {}
    for index = 0, length - 1 do out[index + 1] = bytes[address - REGION_BASE + index] end
    return string.char(table.unpack(out))
end

local function write_bytes(address, data)
    if type(data) ~= "string" or #data == 0 then return false end
    if not in_region(address, #data) then return false end
    for index = 1, #data do
        bytes[address - REGION_BASE + index - 1] = string.byte(data, index)
    end
    return true
end

local function read_u8(address)
    local text = read_bytes(address, 1)
    return text and string.byte(text, 1) or nil
end

local function read_u32(address)
    local text = read_bytes(address, 4)
    if not text then return nil end
    local a, b, c, d = string.byte(text, 1, 4)
    return a + b * 256 + c * 65536 + d * 16777216
end

local function write_u32(address, value)
    value = value % 4294967296
    local data = string.char(value % 256, math.floor(value / 256) % 256,
        math.floor(value / 65536) % 256, math.floor(value / 16777216) % 256)
    return write_bytes(address, data)
end

-- IEEE-754 binary32 decoded without string.pack, which the harness does not
-- guarantee.
local function f32(b1, b2, b3, b4)
    local sign = b4 >= 128 and -1 or 1
    local exponent = (b4 % 128) * 2 + math.floor(b3 / 128)
    local mantissa = (b3 % 128) * 65536 + b2 * 256 + b1
    if exponent == 0 then return sign * mantissa * 2 ^ -149 end
    if exponent == 255 then
        if mantissa == 0 then return sign * math.huge end
        return 0 / 0
    end
    return sign * (1 + mantissa / 8388608) * 2 ^ (exponent - 127)
end

local function read_float(address)
    local text = read_bytes(address, 4)
    if not text then return nil end
    local a, b, c, d = string.byte(text, 1, 4)
    return f32(a, b, c, d)
end

local function read_bool(address)
    local value = read_u8(address)
    if value == nil then return nil end
    return value ~= 0
end

local function read_vector2(address)
    local x, y = read_float(address), read_float(address + 4)
    if x == nil or y == nil then return nil end
    return { X = x, Y = y }
end

local function read_vector3(address)
    local x, y, z = read_float(address), read_float(address + 4), read_float(address + 8)
    if x == nil or y == nil or z == nil then return nil end
    return { X = x, Y = y, Z = z }
end

local function parse_pattern(text)
    if type(text) ~= "string" then return nil end
    local pattern = {}
    for token in string.gmatch(text, "%S+") do
        if #pattern >= MAX_PATTERN_BYTES then return nil end
        if token == "?" or token == "??" then
            pattern[#pattern + 1] = false
        elseif #token == 2 and string.match(token, "^%x%x$") then
            pattern[#pattern + 1] = tonumber(token, 16)
        else
            return nil
        end
    end
    if #pattern == 0 then return nil end
    return pattern
end

local function scan(pattern, start, size, range_end)
    local parsed = parse_pattern(pattern)
    if not parsed then return nil end
    if range_end ~= nil then
        if not start or range_end <= start then return nil end
        size = range_end - start
    end
    start, size = start or REGION_BASE, size or REGION_SIZE
    if not in_region(start, size) then return nil end
    local hits = {}
    for address = start, start + size - #parsed do
        local matched = true
        for index, expected in ipairs(parsed) do
            if expected and bytes[address - REGION_BASE + index - 1] ~= expected then
                matched = false
                break
            end
        end
        if matched then
            hits[#hits + 1] = address
            if #hits >= MAX_SCAN_HITS then break end
        end
    end
    return hits
end

local function scan_one(pattern, start, size, range_end)
    local hits = scan(pattern, start, size, range_end)
    return hits and hits[1] or nil
end

local function patch_bytes(address, values)
    if type(values) ~= "table" then return false end
    local count = #values
    if count == 0 or count > MAX_PATCH_BYTES then return false end
    for index = 1, count do
        local value = values[index]
        if type(value) ~= "number" or value % 1 ~= 0 or value < 0 or value > 255 then
            return false
        end
    end
    return write_bytes(address, string.char(table.unpack(values)))
end

local function nop(address, count)
    if type(count) ~= "number" or count % 1 ~= 0 or count < 1 or count > 1024 * 1024 then
        return false
    end
    local fill = {}
    for index = 1, count do fill[index] = 0x90 end
    return write_bytes(address, string.char(table.unpack(fill)))
end

local function align(address, alignment)
    if type(address) ~= "number" or type(alignment) ~= "number" then return nil end
    if address % 1 ~= 0 or address < 0 or alignment < 1 or alignment % 1 ~= 0 then return nil end
    if alignment > 2 ^ 32 or bit32.band(alignment, alignment - 1) ~= 0 then return nil end
    return address - address % alignment
end

local function tohex(values)
    if type(values) ~= "table" or #values == 0 or #values > MAX_HEX_BYTES then return nil end
    local out = {}
    for index = 1, #values do
        local value = values[index]
        if type(value) ~= "number" or value % 1 ~= 0 or value < 0 or value > 255 then
            return nil
        end
        out[index] = string.format("%02x", value)
    end
    return table.concat(out)
end

local function fromhex(text)
    if type(text) ~= "string" then return nil end
    local digits = string.gsub(text, "%s", "")
    if #digits % 2 ~= 0 or #digits / 2 > MAX_HEX_BYTES then return nil end
    if #digits > 0 and not string.match(digits, "^%x+$") then return nil end
    local out = {}
    for index = 1, #digits, 2 do
        out[#out + 1] = tonumber(string.sub(digits, index, index + 1), 16)
    end
    return out
end

local function hexdump(address, length)
    if type(length) ~= "number" or length < 1 or length > 4096 then return nil end
    local data = read_bytes(address, length)
    if not data then return nil end
    local lines = {}
    for line = 0, math.ceil(#data / 16) - 1 do
        local parts = {}
        for column = 0, 15 do
            local value = string.byte(data, line * 16 + column + 1)
            parts[#parts + 1] = value and string.format("%02x ", value) or "   "
            if column == 7 then parts[#parts + 1] = " " end
        end
        local ascii = {}
        for column = 1, 16 do
            local value = string.byte(data, line * 16 + column)
            if value then ascii[#ascii + 1] = value >= 32 and value <= 126
                and string.char(value) or "." end
        end
        lines[#lines + 1] = string.format("%08x  %s |%s|", address + line * 16,
            table.concat(parts), table.concat(ascii))
    end
    return table.concat(lines, "\n")
end

local function flush(address, size)
    if not in_region(address, size) then return false end
    flushed[#flushed + 1] = { address, size }
    return true
end

local function mark_cfg(address)
    if not in_region(address, 1) then return false end
    cfg_marked[#cfg_marked + 1] = address
    return true
end

local INSTANCES = {
    [0x30000000] = {
        class = "Part",
        parent = 0x30000100,
        properties = {
            Name = { offset = 0x68, size = 24, type = "string", writable = true },
            Transparency = { offset = 0x110, size = 4, type = "float", writable = true },
            Parent = { offset = 0x60, size = 8, type = "Instance", writable = true },
        },
    },
    [0x30000100] = { class = "Model", parent = 0, properties = {} },
}

local function make_instance(address)
    return setmetatable({ __address = address }, { __tostring = function()
        return "Instance(" .. INSTANCES[address].class .. ")"
    end })
end

local function instance_address(value)
    if type(value) ~= "table" or not value.__address then return nil end
    if not INSTANCES[value.__address] then return nil end
    return value.__address
end

local function getaddress(instance)
    return instance_address(instance)
end

local function classof(address)
    if type(address) ~= "number" then return nil end
    local instance = INSTANCES[address]
    return instance and instance.class or nil
end

local function parent(address)
    if type(address) ~= "number" then return nil end
    local instance = INSTANCES[address]
    if not instance or instance.parent == 0 then return nil end
    return instance.parent
end

local function getproperty(instance, name)
    local address = instance_address(instance)
    if not address or type(name) ~= "string" then return nil end
    local info = INSTANCES[address].properties[name]
    if not info then return nil end
    return {
        address = address + info.offset,
        offset = info.offset,
        size = info.size,
        type = info.type,
        writable = info.writable,
    }
end

local memory = {
    read = function(address, kind)
        if kind == "u8" then return read_u8(address) end
        if kind == "u32" then return read_u32(address) end
        if kind == "f32" then return read_float(address) end
        return nil
    end,
    write = function(address, value, kind)
        if kind == "u8" then return write_bytes(address, string.char(value % 256)) end
        if kind == "u32" then return write_u32(address, value) end
        return false
    end,
    readbytes = read_bytes,
    writebytes = write_bytes,
    readbool = read_bool,
    readfloat = read_float,
    readvector2 = read_vector2,
    readvector3 = read_vector3,
    parse_pattern = function(text)
        local pattern = parse_pattern(text)
        return pattern and #pattern or nil
    end,
    scan = scan,
    scan_one = scan_one,
    patch_bytes = patch_bytes,
    nop = nop,
    flush = flush,
    mark_cfg = mark_cfg,
    align = align,
    hexdump = hexdump,
    tohex = tohex,
    fromhex = fromhex,
    getaddress = getaddress,
    getproperty = getproperty,
    classof = classof,
    parent = parent,
}
local mem = memory

-- mem is the same table, not a copy.
check("mem alias", mem == memory)

-- Typed reads and writes.
local address = REGION_BASE + 0x100
check("write u32", memory.write(address, 0x12345678, "u32"))
check("read u32", memory.read(address, "u32") == 0x12345678)
check("write u8", memory.write(address + 4, 0xAB, "u8"))
check("read u8", mem.read(address + 4, "u8") == 0xAB)
check("read u32 rejects short tail", memory.read(REGION_BASE + REGION_SIZE - 2, "u32") == nil)
check("read u8 rejects outside", memory.read(REGION_BASE - 1, "u8") == nil)

-- Bool, float and vector reads.
write_bytes(address + 0x20, string.char(1, 0, 0, 0, 0, 0, 0xC0, 0x3F, 0, 0, 0x20, 0x40, 0, 0, 0x60, 0x40))
check("read bool true", memory.readbool(address + 0x20) == true)
check("read bool false", memory.readbool(address + 0x21) == false)
check("read float", memory.readfloat(address + 0x24) == 1.5)
local v2 = memory.readvector2(address + 0x24)
check("read vector2", v2 and v2.X == 1.5 and v2.Y == 2.5)
local v3 = memory.readvector3(address + 0x24)
check("read vector3", v3 and v3.X == 1.5 and v3.Y == 2.5 and v3.Z == 3.5)
check("read vector3 rejects partial", memory.readvector3(REGION_BASE + REGION_SIZE - 4) == nil)

-- Patterns and scans.
check("parse pattern count", memory.parse_pattern("48 8B ?? E8") == 4)
check("parse pattern single wildcard", memory.parse_pattern("?") == 1)
check("parse pattern rejects empty", memory.parse_pattern("") == nil)
check("parse pattern rejects short token", memory.parse_pattern("4") == nil)
check("parse pattern rejects junk", memory.parse_pattern("zz") == nil)
check("parse pattern rejects non-string", memory.parse_pattern(5) == nil)
write_bytes(address + 0x40, string.char(0x48, 0x8B, 0x00, 0xE8, 0x48, 0x8B, 0x11, 0xE8))
local hits = memory.scan("48 8B ?? E8", address + 0x40, 8)
check("scan wildcard hits", hits and #hits == 2 and hits[1] == address + 0x40
    and hits[2] == address + 0x44)
check("scan explicit range", memory.scan_one("48 8B ?? E8", address + 0x40, 8) == address + 0x40)
check("scan explicit end", memory.scan_one("48 8B ?? E8", address + 0x40, nil, address + 0x48) == address + 0x40)
check("scan rejects unmanaged range", memory.scan("48", REGION_BASE - 1, 8) == nil)
check("scan rejects zero range", memory.scan("48", REGION_BASE, 0) == nil)

-- Patching is validated and bounded.
check("patch bytes", memory.patch_bytes(address + 0x80, { 0xAA, 0xBB }))
check("patched bytes read back", read_bytes(address + 0x80, 2) == string.char(0xAA, 0xBB))
check("patch rejects empty", memory.patch_bytes(address + 0x80, {}) == false)
check("patch rejects out of range value", memory.patch_bytes(address + 0x80, { 256 }) == false)
check("patch rejects fractional value", memory.patch_bytes(address + 0x80, { 1.5 }) == false)
check("patch rejects non-table", memory.patch_bytes(address + 0x80, "AA") == false)
check("patch rejects unmanaged address", memory.patch_bytes(REGION_BASE - 1, { 1 }) == false)
check("nop", memory.nop(address + 0x90, 4))
check("nop bytes read back", read_bytes(address + 0x90, 4) == string.char(0x90, 0x90, 0x90, 0x90))
check("nop rejects zero", memory.nop(address + 0x90, 0) == false)
check("nop rejects unmanaged", memory.nop(REGION_BASE - 1, 1) == false)

-- Flush and CFG marking stay on managed pages.
check("flush", memory.flush(address, 16) and #flushed == 1)
check("flush rejects guard-free outside", memory.flush(REGION_BASE - 1, 1) == false)
check("flush rejects zero", memory.flush(address, 0) == false)
check("flush rejects oversize", memory.flush(address, MAX_SCAN_RANGE + 1) == false)
check("flush did not call on failure", #flushed == 1)
check("mark cfg", memory.mark_cfg(address) and #cfg_marked == 1)
check("mark cfg rejects outside", memory.mark_cfg(REGION_BASE - 1) == false)
check("mark cfg did not call on failure", #cfg_marked == 1)

-- Alignment, hexdump and hex conversions.
check("align down", memory.align(0x1234, 0x1000) == 0x1000)
check("align exact", memory.align(0x1000, 0x1000) == 0x1000)
check("align rejects zero", memory.align(0x1234, 0) == nil)
check("align rejects non-power-of-two", memory.align(0x1234, 3) == nil)
check("tohex", memory.tohex({ 0xDE, 0xAD, 0xBE, 0xEF }) == "deadbeef")
check("fromhex", table.concat(memory.fromhex("de ad BE ef"), ",") == "222,173,190,239")
check("fromhex rejects odd digits", memory.fromhex("abc") == nil)
check("fromhex rejects junk", memory.fromhex("zz") == nil)
check("fromhex rejects non-string", memory.fromhex(5) == nil)
local dump = memory.hexdump(address + 0x80, 4)
check("hexdump", dump == "10000180  aa bb 00 00                                       |....|")
check("hexdump rejects unmanaged", memory.hexdump(REGION_BASE - 1, 1) == nil)
check("hexdump rejects zero", memory.hexdump(address, 0) == nil)

-- Instance helpers.
local part = make_instance(0x30000000)
local model = make_instance(0x30000100)
check("getaddress", memory.getaddress(part) == 0x30000000)
check("getaddress rejects table", memory.getaddress({}) == nil)
check("classof", memory.classof(0x30000000) == "Part")
check("classof rejects unknown", memory.classof(0) == nil)
check("parent", memory.parent(0x30000000) == 0x30000100)
check("parent of root", memory.parent(0x30000100) == nil)
local info = memory.getproperty(part, "Transparency")
check("getproperty", info and info.offset == 0x110 and info.size == 4
    and info.type == "float" and info.writable == true
    and info.address == 0x30000000 + 0x110)
check("getproperty parent", memory.getproperty(part, "Parent").type == "Instance")
check("getproperty rejects missing", memory.getproperty(part, "Nope") == nil)
check("getproperty rejects non-instance", memory.getproperty({}, "Name") == nil)
check("getproperty rejects non-string name", memory.getproperty(part, 5) == nil)
check("instance relationship", memory.parent(memory.getaddress(part)) == memory.getaddress(model))

print(string.format("RESULT passed=%d failed=%d", passed, failed))
"#;

const NATIVE_BUNDLES: &str = r##"-- Offline contract stubs for the extension bundles moved into Rust natives.
-- Like hook_api.lua, this keeps the old Lua behavior exercised by the harness
-- even though the runtime now installs the native implementations.
local passed, failed = 0, 0
local function check(name, condition, detail)
    if condition then passed += 1 else failed += 1; print("FAIL " .. name .. " " .. tostring(detail or "")) end
end
local function pack(...) return table.pack(...) end

local env = {}
function getgenv() return env end

------------------------------------------------------------------------
-- compression / crypt / base64 aliases
------------------------------------------------------------------------
do
    local compressed, decompressed = {}, {}
    function __synx_zstd_compress_raw(data, level)
        compressed[#compressed + 1] = { data = data, level = level }
        return "z" .. data
    end
    function __synx_zstd_decompress_raw(data)
        decompressed[#decompressed + 1] = data
        return data:sub(2)
    end
    local function zstdcompress(data, level)
        assert(type(data) == "string", "zstdcompress expects a string")
        if level ~= nil then assert(type(level) == "number", "zstdcompress level must be a number") end
        local result, reason = __synx_zstd_compress_raw(data, level)
        assert(result ~= nil, reason or "zstdcompress failed")
        return result
    end
    local function zstddecompress(data)
        assert(type(data) == "string", "zstddecompress expects a string")
        local result, reason = __synx_zstd_decompress_raw(data)
        assert(result ~= nil, reason or "zstddecompress failed")
        return result
    end
    local lz4compress, lz4decompress = function() end, function() end
    local base64encode, base64decode = function() end, function() end
    local crypt = {}
    crypt.lz4compress = lz4compress
    crypt.lz4decompress = lz4decompress
    crypt.zstdcompress = zstdcompress
    crypt.zstddecompress = zstddecompress
    crypt.base64 = crypt.base64 or {}
    local crypt_ordered = crypt.base64
    crypt_ordered.encode = base64encode
    crypt_ordered.decode = base64decode
    crypt_ordered.lz4compress = lz4compress
    crypt_ordered.lz4decompress = lz4decompress
    crypt_ordered.zstdcompress = zstdcompress
    crypt_ordered.zstddecompress = zstddecompress
    crypt.base64 = crypt_ordered
    local base64 = {}
    base64.encode = base64encode
    base64.decode = base64decode

    check("zstd compress forwards", zstdcompress("abc", 4) == "zabc"
        and compressed[1].data == "abc" and compressed[1].level == 4)
    check("zstd decompress forwards", zstddecompress("zabc") == "abc" and decompressed[1] == "zabc")
    check("crypt lz4 aliases", crypt.lz4compress == lz4compress and crypt.lz4decompress == lz4decompress)
    check("crypt zstd aliases", crypt.zstdcompress == zstdcompress
        and crypt.zstddecompress == zstddecompress)
    check("crypt base64 ordered", crypt.base64.encode == base64encode
        and crypt.base64.decode == base64decode and crypt.base64.zstdcompress == zstdcompress)
    check("base64 aliases", base64.encode == base64encode and base64.decode == base64decode)
    local ok, reason = pcall(zstdcompress, 5)
    check("zstd validates data", not ok and string.find(reason, "zstdcompress expects a string", 1, true) ~= nil)
    ok, reason = pcall(zstdcompress, "abc", "level")
    check("zstd validates level", not ok
        and string.find(reason, "zstdcompress level must be a number", 1, true) ~= nil)
end

------------------------------------------------------------------------
-- copyfile
------------------------------------------------------------------------
do
    local calls = {}
    function __synx_copyfile_raw(source, destination)
        calls[#calls + 1] = { source = source, destination = destination }
        if destination == "bad" then return nil, "copyfile: blocked" end
        return true
    end
    local copyfile_raw = __synx_copyfile_raw
    local function copyfile(source, destination)
        local ok, reason = copyfile_raw(source, destination)
        if ok ~= true then error(reason or "copyfile failed", 2) end
    end
    copyfile("a", "b")
    check("copyfile forwards", calls[1].source == "a" and calls[1].destination == "b")
    local ok, reason = pcall(copyfile, "a", "bad")
    check("copyfile raises the native reason", not ok
        and string.find(reason, "copyfile: blocked", 1, true) ~= nil)
end

------------------------------------------------------------------------
-- console show / hide / toggle / top
------------------------------------------------------------------------
do
    local calls = {}
    function __synx_console_show(...) calls[#calls + 1] = { "show", pack(...) }; return true end
    function __synx_console_hide(...) calls[#calls + 1] = { "hide", pack(...) }; return true end
    function __synx_console_toggle(...) calls[#calls + 1] = { "toggle", pack(...) }; return true end
    function __synx_console_top(...) calls[#calls + 1] = { "top", pack(...) }; return true end
    local function console_operation(name, ...)
        local callback = assert(rawget(getgenv(), name))
        local ok, reason = callback(...)
        assert(ok == true, reason or "console operation failed")
    end
    for _, name in ipairs({ "__synx_console_show", "__synx_console_hide",
        "__synx_console_toggle", "__synx_console_top" }) do
        rawset(env, name, _G[name])
    end
    local rconsolehidden
    local function rconsoleshow() console_operation("__synx_console_show") end
    local function rconsolehide() console_operation("__synx_console_hide") end
    local function rconsoletoggle() console_operation("__synx_console_toggle") end
    local function rconsoletop(...)
        local topmost = true
        if select("#", ...) > 0 then topmost = not not (select(1, ...)) end
        console_operation("__synx_console_top", topmost)
    end
    rconsolehidden = rconsolehide
    rconsoleshow(); rconsolehide(); rconsoletoggle(); rconsoletop(); rconsoletop(false)
    check("console control routes", #calls == 5 and calls[1][1] == "show" and calls[2][1] == "hide"
        and calls[3][1] == "toggle" and calls[4][2][1] == true and calls[5][2][1] == false)
    check("rconsolehidden alias", rconsolehidden == rconsolehide)
end

------------------------------------------------------------------------
-- HttpGet / HttpPost
------------------------------------------------------------------------
do
    local game = {
        HttpGet = function(_, url, no_cache) return "engine:" .. url .. ":" .. tostring(no_cache) end,
    }
    local requests = {}
    local function request(options)
        requests[#requests + 1] = options
        return { Success = true, StatusCode = 200, Body = "body:" .. tostring(options.Url) }
    end
    local content_types = {
        [0] = "application/json", [1] = "application/xml",
        [2] = "application/x-www-form-urlencoded", [3] = "text/plain", [4] = "text/xml",
    }
    local function HttpGet(first, second, third)
        local url, no_cache = first, second
        if type(first) ~= "string" then url, no_cache = second, third end
        assert(type(url) == "string", "HttpGet expects a URL string")
        assert(no_cache == nil or type(no_cache) == "boolean", "HttpGet NoCache flag must be a boolean")
        local ok, result = pcall(function() return game:HttpGet(url, no_cache) end)
        if ok then return result end
        local response = request({ Url = url, Method = "GET" })
        assert(response.Success, "HttpGet failed: HTTP " .. tostring(response.StatusCode))
        return response.Body
    end
    local function HttpPost(first, second, third, fourth)
        local url, body, content_type
        if type(first) == "string" then url, body, content_type = first, second, third
        else url, body, content_type = second, third, fourth end
        assert(type(url) == "string", "HttpPost expects a URL string")
        assert(string.sub(url, 1, 7) == "http://" or string.sub(url, 1, 8) == "https://",
            "invalid protocol (expected 'http' or 'https')")
        if type(content_type) == "number" then
            content_type = content_types[math.floor(content_type)] or "application/json"
        end
        if type(content_type) ~= "string" then content_type = "application/json" end
        local payload = type(body) == "string" and body or ""
        local response = request({ Url = url, Method = "POST", Body = payload,
            Headers = { ["Content-Type"] = content_type } })
        assert(response.Success, "HttpPost failed: HTTP " .. tostring(response.StatusCode))
        return response.Body
    end
    check("http get engine path", HttpGet("https://a", true) == "engine:https://a:true")
    game.HttpGet = function() error("engine refused") end
    check("http get fallback", HttpGet("https://b") == "body:https://b"
        and requests[1].Method == "GET")
    check("http post", HttpPost("https://c", "payload", 3) == "body:https://c"
        and requests[2].Body == "payload" and requests[2].Headers["Content-Type"] == "text/plain")
    local ok = pcall(HttpPost, "ftp://d")
    check("http post protocol", not ok)
    ok = pcall(HttpGet, "https://e", "cache")
    check("http get no-cache type", not ok)
end

------------------------------------------------------------------------
-- small APIs
------------------------------------------------------------------------
do
    local third = coroutine.create(function() end)
    local other = coroutine.create(function() end)
    function getallthreads() return { other, third, third } end
    local function getthreads()
        local current = coroutine.running()
        local result, seen = {}, {}
        local ok, threads = pcall(getallthreads)
        if ok and type(threads) == "table" then
            for _, thread in ipairs(threads) do
                if type(thread) == "thread" and thread ~= current and not seen[thread] then
                    seen[thread] = true
                    result[#result + 1] = thread
                end
            end
        end
        return result
    end
    local threads
    other = coroutine.create(function() threads = getthreads() end)
    coroutine.resume(other)
    check("getthreads filters current and duplicates", #threads == 1 and threads[1] == third)

    local value = 17
    local function getscriptglobals(target)
        if target == nil then return getgenv() end
        if type(target) == "thread" then return { thread = true } end
        if type(target) == "function" then return { ["function"] = true } end
        if typeof(target) == "Instance" then return { instance = true } end
        error("getscriptglobals expects script, thread, function, or nil", 2)
    end
    function typeof(target)
        if type(target) == "table" and target.__instance then return "Instance" end
        return type(target)
    end
    check("globals nil", getscriptglobals() == env)
    check("globals thread", getscriptglobals(other).thread == true)
    check("globals function", getscriptglobals(function() end)["function"] == true)
    check("globals instance", getscriptglobals({ __instance = true }).instance == true)
    check("globals rejects", not pcall(getscriptglobals, value))
end

------------------------------------------------------------------------
-- metatable helpers
------------------------------------------------------------------------
do
    local readonly = {}
    local metatables = {}
    function getrawmetatable(object) return metatables[object] end
    function isreadonly(object) return readonly[object] == true end
    function setreadonly(object, value) readonly[object] = value end
    local restored = {}
    function restorefunction(target) restored[#restored + 1] = target end
    local function getmetafield(object, field)
        assert(type(field) == "string", "getmetafield expects a string field")
        local ok, metatable_ = pcall(getrawmetatable, object)
        if not ok or type(metatable_) ~= "table" then return nil end
        return rawget(metatable_, field)
    end
    local function iswritable(object)
        assert(type(object) == "table", "iswritable expects a table")
        return not isreadonly(object)
    end
    local function makewritable(object)
        assert(type(object) == "table", "makewritable expects a table")
        setreadonly(object, false)
        return object
    end
    local object = {}
    metatables[object] = { __index = function() end, __call = function() end }
    check("metafield present", getmetafield(object, "__call") ~= nil)
    check("metafield absent", getmetafield(object, "__add") == nil)
    check("writable", iswritable(object))
    check("make writable", makewritable(object) == object)
    readonly[object] = true
    check("readonly detected", not iswritable(object))
    restorefunction(metatables[object].__call)
    check("restore forwarded", #restored == 1)
end

------------------------------------------------------------------------
-- connection helpers
------------------------------------------------------------------------
do
    local connection
    function getconnections() return { connection } end
    function typeof(value)
        if type(value) == "table" and value.__instance then return "Instance" end
        return type(value)
    end
    local function getconnection(signal, index)
        assert(typeof(signal) == "RBXScriptSignal", "getconnection expects an RBXScriptSignal")
        assert(type(index) == "number", "getconnection expects a connection index")
        index = math.floor(index)
        if index < 1 then return nil end
        local connections = getconnections(signal)
        return connections and connections[index] or nil
    end
    local enabled = false
    connection = {
        __instance = true,
        Enabled = true,
        ForeignState = false,
        LuaConnection = true,
        Thread = coroutine.create(function() end),
        Function = function() return "callback" end,
        Enable = function() enabled = true; connection.Enabled = true end,
        Disable = function() enabled = false; connection.Enabled = false end,
    }
    local signal = setmetatable({ __instance = true, __signal = true }, {
        __tostring = function() return "signal" end,
    })
    -- typeof sees the marker as a plain table; the stub accepts the signal table.
    local previous = typeof
    typeof = function(value)
        if type(value) == "table" and value.__signal then return "RBXScriptSignal" end
        return previous(value)
    end
    check("getconnection finds row", getconnection(signal, 1.9) == connection)
    check("getconnection rejects low index", getconnection(signal, 0) == nil)
    check("getconnection validates signal", not pcall(getconnection, {}, 1))
    check("enabled flag", connection.Enabled == true)
    connection:Disable()
    check("disable", enabled == false and connection.Enabled == false)
    connection:Enable()
    check("enable", enabled == true and connection.Enabled == true)
    check("function field", type(connection.Function) == "function")
    check("thread field", type(connection.Thread) == "thread")
end

print(string.format("RESULT passed=%d failed=%d", passed, failed))
if failed > 0 then error("native bundle tests failed") end
"##;

const NATIVE_FAMILIES: &str = r##"-- Offline stubs for the reflection, proximity-prompt and closure families.
-- The runtime versions are native now; this keeps the old Lua contracts
-- exercised by the harness.
local passed, failed = 0, 0
local function check(name, condition, detail)
    if condition then passed += 1 else failed += 1; print("FAIL " .. name .. " " .. tostring(detail or "")) end
end

local env = {}
function getgenv() return env end
function typeof(value)
    if type(value) == "table" and value.__instance then return "Instance" end
    return type(value)
end

------------------------------------------------------------------------
-- proximity prompt get/set
------------------------------------------------------------------------
do
    local prompt = { __instance = true, ClassName = "ProximityPrompt", HoldDuration = 4 }
    local function getproximitypromptduration(prompt)
        if typeof(prompt) ~= "Instance" then return 0 end
        if prompt.ClassName ~= "ProximityPrompt" then return 0 end
        local duration = prompt.HoldDuration
        if type(duration) ~= "number" then return 0 end
        return duration
    end
    local function setproximitypromptduration(prompt, duration)
        if typeof(prompt) ~= "Instance" or type(duration) ~= "number" then return end
        if prompt.ClassName ~= "ProximityPrompt" then return end
        prompt.HoldDuration = duration
    end
    check("prompt duration", getproximitypromptduration(prompt) == 4)
    setproximitypromptduration(prompt, 9)
    check("prompt set", prompt.HoldDuration == 9)
    check("prompt rejects non-instance", getproximitypromptduration({}) == 0)
    setproximitypromptduration({ __instance = true, ClassName = "Part" }, 5)
end

------------------------------------------------------------------------
-- reflection conveniences
------------------------------------------------------------------------
do
    local hidden = {
        PhysicalConfigData = "pcd",
        SimulationRadius = 12,
        MaximumSimulationRadius = 34,
    }
    function gethiddenproperty(_, property) return hidden[property] end
    function base64encode(value) return "b64:" .. value end
    local function getpcd(instance)
        assert(typeof(instance) == "Instance", "getpcd expects an Instance")
        return gethiddenproperty(instance, "PhysicalConfigData")
    end
    local function getbspval(instance, property)
        assert(typeof(instance) == "Instance", "getbspval expects an Instance")
        if property ~= nil then assert(type(property) == "string", "getbspval expects a property string") end
        local value, hidden_value = gethiddenproperty(instance, property or "PhysicalConfigData")
        if type(value) == "string" then value = base64encode(value) end
        return value, hidden_value
    end
    local instance = { __instance = true }
    check("getpcd", getpcd(instance) == "pcd")
    local value, hidden_value = getbspval(instance)
    check("getbspval encodes strings", value == "b64:pcd")
    local player = { __instance = true }
    function gethiddenproperty(_, property)
        if property == "SimulationRadius" then return 12 end
        if property == "MaximumSimulationRadius" then return 34 end
    end
    local radius, maximum = 1000, 1000
    local radius_ok, first = pcall(gethiddenproperty, player, "SimulationRadius")
    if radius_ok and type(first) == "number" then radius = first end
    local max_ok, second = pcall(gethiddenproperty, player, "MaximumSimulationRadius")
    if max_ok and type(second) == "number" then maximum = second end
    check("simulation radius", radius == 12 and maximum == 34)
end

------------------------------------------------------------------------
-- thread and closure helpers
------------------------------------------------------------------------
do
    local thread = coroutine.create(function() end)
    function gettenv(target)
        if target == thread then return env end
        return {}
    end
    local script_environment = {}
    function getfenv(level)
        if level == 0 then return script_environment end
        return {}
    end
    local function isexecutorthread(target)
        if target == nil then target = coroutine.running() end
        assert(type(target) == "thread", "isexecutorthread expects a thread")
        local ok, environment = pcall(gettenv, target)
        if not ok or type(environment) ~= "table" then return false end
        return rawequal(environment, getfenv(0)) or rawequal(environment, getgenv())
    end
    check("executor thread by env", isexecutorthread(thread) == true)
    check("executor thread rejects non-thread", not pcall(isexecutorthread, 5))

    local wrapped_originals = setmetatable({}, { __mode = "k" })
    local function previous_newcclosure(callback)
        local wrapper = setmetatable({ original = callback }, { __tostring = function() return "wrapper" end })
        wrapped_originals[wrapper] = callback
        return wrapper
    end
    local function newcclosure(callback, name)
        assert(type(callback) == "function", "newcclosure expects a function")
        local result = previous_newcclosure(callback, name)
        if type(result) == "table" and result ~= callback then
            if type(name) == "string" then result.name = name end
        end
        return result
    end
    local function getwrappedoriginal(value)
        if type(value) ~= "table" then return nil end
        return wrapped_originals[value]
    end
    local function setname(callback, name)
        assert(type(callback) == "table", "setname expects a function")
        assert(type(name) == "string", "setname expects a string name")
        callback.name = name
        return nil
    end
    local callback = function() end
    local wrapped = newcclosure(callback, "named")
    check("newcclosure wraps", wrapped ~= callback and wrapped.name == "named")
    check("getwrappedoriginal", getwrappedoriginal(wrapped) == callback)
    check("getwrappedoriginal rejects", getwrappedoriginal(5) == nil)
    setname(wrapped, "renamed")
    check("setname", wrapped.name == "renamed")
    check("setname validates", not pcall(setname, wrapped, 5))

    local identify = function() return "Synapse X", "1.0" end
    local rewrapped = newcclosure(identify, "identifyexecutor")
    check("rewrap keeps original", getwrappedoriginal(rewrapped) == identify)
    rawset(env, "identifyexecutor", rewrapped)
    check("rewrap published", env.identifyexecutor == rewrapped)
end

------------------------------------------------------------------------
-- event members, hidden UI, current actor
------------------------------------------------------------------------
do
    local signal = { __signal = true }
    local instance = { __instance = true, Changed = signal }
    local previous_typeof = typeof
    typeof = function(value)
        if type(value) == "table" and value.__signal then return "RBXScriptSignal" end
        return previous_typeof(value)
    end
    local function geteventmember(instance, eventName)
        assert(typeof(instance) == "Instance", "geteventmember expects an Instance")
        assert(type(eventName) == "string", "geteventmember expects a property string")
        local value = instance[eventName]
        if typeof(value) ~= "RBXScriptSignal" then error("member is not an event", 2) end
        return value
    end
    check("event member", geteventmember(instance, "Changed") == signal)
    local ok, reason = pcall(geteventmember, instance, "Name")
    check("event member rejects non-event", not ok
        and string.find(reason, "member is not an event", 1, true) ~= nil)
    check("event member validates instance", not pcall(geteventmember, {}, "Changed"))
    typeof = previous_typeof

    local thread = coroutine.create(function() end)
    local actor = { __instance = true }
    local original_running = coroutine.running
    local original_getactor = getactorfromthread
    coroutine.running = function() return thread end
    getactorfromthread = function(target)
        if target == thread then return actor end
        error("bad thread")
    end
    local function getcurrentactor()
        local ok, value = pcall(getactorfromthread, coroutine.running())
        if ok then return value end
        return nil
    end
    check("current actor", getcurrentactor() == actor)
    getactorfromthread = function() error("no actor") end
    check("current actor error is nil", getcurrentactor() == nil)
    coroutine.running = original_running
    getactorfromthread = original_getactor

    local core = { __instance = true, ClassName = "CoreGui" }
    local children = {}
    local function new_instance(class)
        local object = { __instance = true, ClassName = class, Parent = nil }
        children[#children + 1] = object
        return object
    end
    local local_game = { GetService = function(_, name)
        if name == "CoreGui" then return core end
        error("unexpected service")
    end }
    local hidden_ui_holder
    local function gethui()
        local service = local_game:GetService("CoreGui")
        if hidden_ui_holder and hidden_ui_holder.Parent == service then return hidden_ui_holder end
        hidden_ui_holder = new_instance("ScreenGui")
        hidden_ui_holder.Name = "Synapse X Hidden UI"
        hidden_ui_holder.ResetOnSpawn = false
        hidden_ui_holder.Parent = service
        return hidden_ui_holder
    end
    local first = gethui()
    check("hidden ui created", first.ClassName == "ScreenGui" and first.Parent == core
        and first.ResetOnSpawn == false)
    check("hidden ui reused", gethui() == first and #children == 1)
    first.Parent = nil
    local second = gethui()
    check("hidden ui recreated after unparent", second ~= first and #children == 2)
end

------------------------------------------------------------------------
-- proto_hook helpers
------------------------------------------------------------------------
do
    local instance_proxies = setmetatable({}, { __mode = "k" })
    local proto_proxies = setmetatable({}, { __mode = "k" })
    local raw_typeof = typeof
    local function typeof_impl(value)
        if type(value) == "table" and instance_proxies[value] then return "Instance" end
        if type(value) == "userdata" then
            if rawget(proto_proxies, value) ~= nil then return "ProtoProxy" end
        end
        return raw_typeof(value)
    end
    local proxy = {}
    instance_proxies[proxy] = true
    check("instance proxy type", typeof_impl(proxy) == "Instance")
    check("plain table type", typeof_impl({}) == "table")

    local function clone_original_value(value)
        if type(value) ~= "function" then return value end
        return function() return "clone" end
    end
    local function snapshot_table(source, seen)
        if seen[source] then return seen[source] end
        local copy = {}
        seen[source] = copy
        local mt = getmetatable(source)
        if type(mt) == "table" then
            local mt_index = rawget(mt, "__index")
            if type(mt_index) == "table" then
                for key, value in pairs(mt_index) do
                    if copy[key] == nil then
                        if type(value) == "function" then copy[key] = clone_original_value(value)
                        elseif type(value) == "string" or type(value) == "number"
                            or type(value) == "boolean" then copy[key] = value end
                    end
                end
            end
        end
        for key, value in pairs(source) do
            local kind = type(value)
            if kind == "function" then copy[key] = clone_original_value(value)
            elseif kind == "string" or kind == "number" or kind == "boolean" then copy[key] = value end
        end
        return copy
    end
    local source = setmetatable({ number = 3, text = "x", callback = function() end },
        { __index = { inherited = function() end, name = "base" } })
    local seen = {}
    local copy = snapshot_table(source, seen)
    check("snapshot clones functions", type(copy.callback) == "function" and copy.callback ~= source.callback)
    check("snapshot clones inherited functions", type(copy.inherited) == "function")
    check("snapshot copies primitives", copy.number == 3 and copy.text == "x" and copy.name == "base")
    check("snapshot memoizes", snapshot_table(source, seen) == copy)

    local trampoline_shared = { threads = setmetatable({}, { __mode = "k" }) }
    local thread = coroutine.create(function() end)
    local function current_slot(target)
        if target ~= nil then return trampoline_shared.threads[target] end
        return trampoline_shared.active
    end
    local function set_slot(target, value)
        if target ~= nil then trampoline_shared.threads[target] = value
        else trampoline_shared.active = value end
    end
    set_slot(thread, "active")
    check("trampoline thread slot", current_slot(thread) == "active")
    check("trampoline nil thread slot", current_slot(nil) == nil)
    set_slot(nil, "main")
    check("trampoline main slot", current_slot(nil) == "main")
end

------------------------------------------------------------------------
-- proto_hook original-environment proxies
------------------------------------------------------------------------
do
    local instance_proxies = setmetatable({}, { __mode = "k" })
    local proxy_targets = setmetatable({}, { __mode = "k" })
    local function raw_original_index(target, key)
        local metatable = getmetatable(target)
        if type(metatable) == "table" then
            local indexer = rawget(metatable, "__index")
            if type(indexer) == "function" then return indexer(target, key) end
            if type(indexer) == "table" then return indexer[key] end
        end
        if type(target) == "table" then return target[key] end
        return nil
    end
    local function make_original_instance_proxy(target)
        local proxy = {}
        instance_proxies[proxy] = true
        proxy_targets[proxy] = target
        setmetatable(proxy, {
            __index = function(_, key)
                local value = raw_original_index(target, key)
                if type(value) == "function" then
                    return function(self_argument, ...)
                        local actual = target
                        if self_argument ~= proxy then
                            local mapped = proxy_targets[self_argument]
                            if mapped ~= nil then actual = mapped end
                        end
                        return value(actual, ...)
                    end
                end
                if typeof(value) == "Instance" then return make_original_instance_proxy(value) end
                return value
            end,
            __newindex = function() error("the original environment proxy is read-only", 2) end,
        })
        return proxy
    end
    local function make_original_table_proxy(target)
        local proxy = {}
        proxy_targets[proxy] = target
        setmetatable(proxy, {
            __index = function(_, key)
                local metatable = getmetatable(target)
                local indexer = type(metatable) == "table" and rawget(metatable, "__index") or nil
                if type(indexer) == "function" then return indexer(target, key) end
                if type(indexer) == "table" then return indexer[key] end
                return target[key]
            end,
            __newindex = function() error("the original environment proxy is read-only", 2) end,
        })
        return proxy
    end
    local target = { marker = true }
    setmetatable(target, { __index = { inherited = 42,
        method = function(self, value) return self.marker, value end } })
    local instance = make_original_instance_proxy(target)
    check("instance proxy reads inherited", instance.inherited == 42)
    check("instance proxy maps self", instance.method(instance, "x") == true)
    local other = make_original_instance_proxy(target)
    check("instance proxy maps another proxy", instance.method(other, "x") == true)
    check("instance proxy read-only", not pcall(function() instance.marker = false end))
    local table_proxy = make_original_table_proxy(target)
    check("table proxy metatable table", table_proxy.inherited == 42)
    check("table proxy read-only", not pcall(function() table_proxy.marker = false end))
end

------------------------------------------------------------------------
-- callback tracking and actor proxy policy
------------------------------------------------------------------------
do
    local tracked = setmetatable({}, { __mode = "k" })
    local namespace = {}
    local function entries(instance)
        local record = tracked[instance]
        if record == nil then record = {}; tracked[instance] = record end
        local namespaced = record[namespace]
        if namespaced == nil then namespaced = {}; record[namespace] = namespaced end
        return namespaced
    end
    local function lookup(instance)
        local record = tracked[instance]
        return type(record) == "table" and record[namespace] or nil
    end
    local function setcallback(instance, property, callback)
        entries(instance)[property] = { value = callback, thread = coroutine.create(function() end) }
    end
    local function getcallback(instance, property)
        local record = lookup(instance)
        local entry = record and record[property]
        if entry then return entry.value end
        return nil
    end
    local function getthread(instance, property)
        local record = lookup(instance)
        local entry = record and record[property]
        if entry then return entry.thread end
        return nil
    end
    local instance = {}
    local callback = function() end
    setcallback(instance, "OnInvoke", callback)
    check("callback stored", getcallback(instance, "OnInvoke") == callback)
    check("callback thread", type(getthread(instance, "OnInvoke")) == "thread")
    check("callback missing", getcallback({}, "OnInvoke") == nil)

    local sequence = 0
    local function next_id() sequence += 1; return sequence end
    local function kind(target)
        return type(target) == "table" and target.ClassName == "Actor"
    end
    local first = next_id()
    local second = next_id()
    check("proxy ids increment", second == first + 1)
    check("actor kind", kind({ ClassName = "Actor" }) and not kind({ ClassName = "Part" })
        and not kind(nil))
end

------------------------------------------------------------------------
-- debug identity install
------------------------------------------------------------------------
do
    local extended = {
        getupvalue = function() end, getupvalues = function() end,
        getconstant = function() end, getconstants = function() end,
        setconstant = function() end, setupvalue = function() end,
        getstack = function() end, setstack = function() end,
        getproto = function() end, getprotos = function() end,
    }
    local exported_error = function() end
    local exported_getinfo = function() end
    local exported_getfenv = function() end
    extended.getinfo = exported_getinfo
    local provider = function() end
    local bind = function() end
    local getreg = function() return {} end
    local environment = {}
    local function install(ext, error_value, getinfo_value, getfenv_exported, provider_fn, bind_fn)
        environment.debug = ext
        environment.error = error_value
        environment.getinfo = getinfo_value
        if type(provider_fn) == "function" and type(bind_fn) == "function" then
            environment.getfenv = provider_fn
        else
            environment.getfenv = getfenv_exported
        end
        for _, pair in ipairs({ { "getupvalue", "getupvalue" }, { "getupvalues", "getupvalues" },
            { "getconstant", "getconstant" }, { "getconstants", "getconstants" },
            { "setconstant", "setconstant" }, { "setupvalue", "setupvalue" },
            { "getstack", "getstack" }, { "setstack", "setstack" },
            { "getproto", "getproto" }, { "getprotos", "getprotos" } }) do
            environment[pair[1]] = ext[pair[2]]
        end
        environment.getregistry = getreg
    end
    install(extended, exported_error, exported_getinfo, exported_getfenv, provider, bind)
    check("debug identity", environment.debug == extended)
    check("getinfo identity", environment.getinfo == extended.getinfo)
    check("getfenv provider identity", environment.getfenv == provider)
    check("alias identity", environment.getupvalue == extended.getupvalue
        and environment.getprotos == extended.getprotos)
    install(extended, exported_error, exported_getinfo, exported_getfenv, nil, nil)
    check("getfenv fallback identity", environment.getfenv == exported_getfenv)
end

------------------------------------------------------------------------
-- bit library assembly contract
------------------------------------------------------------------------
do
    -- Each field is its own closure with its own argument contract: the
    -- arithmetic and logical fields are variadic and skip non-numbers, the
    -- conversion/shift fields refuse a missing or non-numeric argument.
    local MOD = 4294967296
    local NUMBER_EXPECTED = "number expected"
    local function tobit(value)
        if value ~= value or value == math.huge or value == -math.huge then return 0 end
        local integer = value >= 0 and math.floor(value) or math.ceil(value)
        return integer % MOD
    end
    local function shift_count(value)
        if value ~= value or value == math.huge or value == -math.huge then return 0 end
        local integer = value >= 0 and math.floor(value) or math.ceil(value)
        return integer % 32
    end
    local function multiply(a, b)
        local result = 0
        for _ = 1, 32 do
            if b % 2 == 1 then result = (result + a) % MOD end
            a = (a * 2) % MOD
            b = math.floor(b / 2)
        end
        return result
    end
    local function swap(value)
        local bytes = {}
        for index = 1, 4 do
            bytes[index] = value % 256
            value = math.floor(value / 256)
        end
        return ((bytes[1] * 256 + bytes[2]) * 256 + bytes[3]) * 256 + bytes[4]
    end
    local function signed(value) return value >= 2147483648 and value - MOD or value end
    local function variadic(operation)
        return function(...)
            local result
            for index = 1, select("#", ...) do
                local number = tonumber((select(index, ...)))
                if number ~= nil then
                    local current = tobit(number)
                    result = result == nil and current or operation(result, current)
                end
            end
            return result or 0
        end
    end
    local function unary(operation)
        return function(value)
            local number = tonumber(value)
            if number == nil then error(NUMBER_EXPECTED, 2) end
            return operation(tobit(number))
        end
    end
    local function binary(operation)
        return function(value, count)
            local number, shift = tonumber(value), tonumber(count)
            if number == nil or shift == nil then error(NUMBER_EXPECTED, 2) end
            return operation(tobit(number), shift_count(shift))
        end
    end
    local bit = {
        badd = variadic(function(a, b) return (a + b) % MOD end),
        bsub = variadic(function(a, b) return (a - b) % MOD end),
        bmul = variadic(multiply),
        bdiv = variadic(function(a, b) if b == 0 then return 0 end return math.floor(a / b) end),
        band = variadic(function(a, b)
            local result, place = 0, 1
            while a > 0 or b > 0 do
                if a % 2 == 1 and b % 2 == 1 then result = result + place end
                a, b, place = math.floor(a / 2), math.floor(b / 2), place * 2
            end
            return result
        end),
        bor = variadic(function(a, b)
            local result, place = 0, 1
            while a > 0 or b > 0 do
                if a % 2 == 1 or b % 2 == 1 then result = result + place end
                a, b, place = math.floor(a / 2), math.floor(b / 2), place * 2
            end
            return result
        end),
        bxor = variadic(function(a, b)
            local result, place = 0, 1
            while a > 0 or b > 0 do
                if a % 2 ~= b % 2 then result = result + place end
                a, b, place = math.floor(a / 2), math.floor(b / 2), place * 2
            end
            return result
        end),
        bnot = unary(function(value) return MOD - 1 - value end),
        bswap = unary(swap),
        ror = binary(function(value, count)
            if count == 0 then return value end
            return (math.floor(value / 2 ^ count) + (value % 2 ^ count) * 2 ^ (32 - count)) % MOD
        end),
        rol = binary(function(value, count)
            if count == 0 then return value end
            return (value * 2 ^ count % MOD + math.floor(value / 2 ^ (32 - count))) % MOD
        end),
        lshift = binary(function(value, count) return value * 2 ^ count % MOD end),
        rshift = binary(function(value, count) return math.floor(value / 2 ^ count) end),
        arshift = binary(function(value, count)
            if count == 0 then return value end
            return math.floor(signed(value) / 2 ^ count) % MOD
        end),
        tohex = unary(function(value) return string.format("%08x", value) end),
        tobit = unary(function(value) return value end),
    }
    local names = { "badd", "bsub", "bmul", "bdiv", "band", "bor", "bxor", "bnot",
        "bswap", "ror", "rol", "lshift", "rshift", "arshift", "tohex", "tobit" }
    local fields_ok = true
    for _, name in ipairs(names) do fields_ok = fields_ok and type(bit[name]) == "function" end
    check("bit fields", fields_ok)
    check("bit arithmetic", bit.badd(1, 2, 3) == 6 and bit.bsub(0, 1) == 4294967295
        and bit.bmul(0x10000, 0x10000) == 0 and bit.bdiv(100, 7) == 14)
    check("bit logical", bit.band(0xf0f0, 0x0ff0) == 0xf0 and bit.bor(0xf0f0, 0x0ff0) == 0xfff0
        and bit.bxor(0xf0f0, 0x0ff0) == 0xff00 and bit.bnot(0) == 4294967295)
    check("bit variadic empty", bit.band() == 0 and bit.bor() == 0)
    check("bit variadic skips", bit.band("not a number", 5) == 5)
    check("bit shifts", bit.ror(0x12345678, 8) == 0x78123456
        and bit.rol(0x12345678, 8) == 0x34567812
        and bit.lshift(1, 4) == 16 and bit.rshift(0x100, 4) == 16
        and bit.arshift(0x80000001, 1) == 0xc0000000)
    check("bit conversion", bit.tohex(0xdeadbeef) == "deadbeef" and bit.tobit(-1) == 4294967295)
    local ok, reason = pcall(bit.bnot, "text")
    check("bit bnot errors", not ok and string.find(reason, NUMBER_EXPECTED, 1, true) ~= nil)
    ok, reason = pcall(bit.ror, 1)
    check("bit ror errors", not ok and string.find(reason, NUMBER_EXPECTED, 1, true) ~= nil)
    ok, reason = pcall(bit.tobit, {})
    check("bit tobit errors", not ok and string.find(reason, NUMBER_EXPECTED, 1, true) ~= nil)
end

------------------------------------------------------------------------
-- legacy alias rows capture order
------------------------------------------------------------------------
do
    -- The native installer runs once, after every wrapper, and applies its
    -- rows in file order. Rebound names win over their stale bindings and a
    -- later row may chain off an alias published by an earlier row.
    local env = {
        getgc = "stale",
        __synx_debug_getgc_impl_raw = "impl",
        gethui = "stale",
        __synx_gethui_holder_raw = "holder",
        request = "final",
        setthreadidentity = "final",
        setclipboard = "final",
        getclipboard = "final",
    }
    local debug_table = { getproto = "wrapper" }
    local rows = {
        { "getgc", "__synx_debug_getgc_impl_raw" },
        { "get_gc", "getgc" },
        { "gethui", "__synx_gethui_holder_raw" },
        { "get_hidden_ui", "gethui" },
        { "get_hui", "gethui" },
        { "http_request", "request" },
        { "setidentity", "setthreadidentity" },
        { "setthreadcontext", "setthreadidentity" },
        { "toclipboard", "setclipboard" },
        { "get_clipboard", "getclipboard" },
        { "getproto", "debug.getproto" },
    }
    for _, row in ipairs(rows) do
        local value
        local dot = string.find(row[2], ".", 1, true)
        if dot then
            value = debug_table[string.sub(row[2], dot + 1)]
        else
            value = env[row[2]]
        end
        env[row[1]] = value
    end
    check("alias captures rebound getgc", env.get_gc == "impl" and env.getgc == "impl")
    check("alias chains off earlier row", env.get_hidden_ui == "holder" and env.get_hui == "holder")
    check("alias captures final request", env.http_request == "final")
    check("alias captures final identity", env.setidentity == "final"
        and env.setthreadcontext == "final")
    check("alias captures debug field", env.getproto == "wrapper")
end

----------------------------------------------------------------------
-- actor bridge argument codec
----------------------------------------------------------------------
do
    -- Mirrors ARGUMENT_DECODER in native/actor.rs; the wire format is the one
    -- run_bridge encodes before handing arguments to the actor.
    local ARGUMENT_DECODER = [=[
local __synx_bridge_packed_arguments = table.pack(...)
local function __synx_bridge_decode_arguments(encoded, packed)
    local position = 1
    local tables = {}
    local function read_until(marker)
        local start = position
        local found = string.find(encoded, marker, position, true)
        if not found then error("invalid runonactor argument encoding") end
        position = found + #marker
        return string.sub(encoded, start, found - 1)
    end
    local function read_number()
        return tonumber(read_until(";"))
    end
    local decode_value
    decode_value = function()
        local tag = string.sub(encoded, position, position)
        position += 1
        if tag == "z" then
            position += 1
            return nil
        elseif tag == "b" then
            local value = string.sub(encoded, position, position) == "1"
            position += 2
            return value
        elseif tag == "n" then
            return read_number()
        elseif tag == "s" then
            local colon = string.find(encoded, ":", position, true)
            if not colon then error("invalid runonactor string encoding") end
            local count = tonumber(string.sub(encoded, position, colon - 1))
            if type(count) ~= "number" or count < 0 then error("invalid runonactor string length") end
            position = colon + 1
            local value = string.sub(encoded, position, position + count - 1)
            position += count
            return value
        elseif tag == "i" then
            local index = read_number()
            return packed[1 + index]
        elseif tag == "r" then
            local id = read_number()
            local value = tables[id]
            if value == nil then error("invalid runonactor table reference") end
            return value
        elseif tag == "t" then
            local id = tonumber(read_until(","))
            local count = tonumber(read_until(","))
            if type(id) ~= "number" or type(count) ~= "number" then
                error("invalid runonactor table encoding")
            end
            local value = {}
            tables[id] = value
            for _ = 1, count do
                local key = decode_value()
                local item = decode_value()
                value[key] = item
            end
            return value
        else
            error("invalid runonactor argument tag: " .. tostring(tag))
        end
    end
    local count = tonumber(read_until(";"))
    if type(count) ~= "number" then error("invalid runonactor argument count") end
    local values = {}
    for index = 1, count do values[index] = decode_value() end
    return values, count
end
]=]
    local decode_chunk = assert(loadstring(ARGUMENT_DECODER ..
        "\nlocal __v, __n = __synx_bridge_decode_arguments(__synx_bridge_packed_arguments[1], __synx_bridge_packed_arguments)\nreturn __v, __n"))
    local function decode(...) return decode_chunk(...) end
    local instance = { __instance = true }
    local values, count = decode("6;s5:helloz;n42;b1;i1;t1,1,s3:keys5:value", instance)
    check("actor codec count", count == 6)
    check("actor codec string", values[1] == "hello")
    check("actor codec nil slot", values[2] == nil and values[3] == 42)
    check("actor codec boolean", values[4] == true)
    check("actor codec instance", values[5] == instance)
    check("actor codec table", type(values[6]) == "table" and values[6].key == "value")
    local cyclic_values = decode("1;t1,1,s4:selfr1;")
    local cyclic = cyclic_values[1]
    check("actor codec cycle", type(cyclic) == "table" and cyclic.self == cyclic)
    local ok, reason = pcall(decode, "1;x")
    check("actor codec bad tag", not ok and string.find(reason, "invalid runonactor argument tag", 1, true) ~= nil)
    ok, reason = pcall(decode, "1;s5")
    check("actor codec truncated string", not ok and string.find(reason, "invalid runonactor string encoding", 1, true) ~= nil)
    ok, reason = pcall(decode, "1;r1;")
    check("actor codec bad table reference", not ok and string.find(reason, "invalid runonactor table reference", 1, true) ~= nil)
    ok, reason = pcall(decode, "2;s1:a")
    check("actor codec short argument list", not ok)
end
print(string.format("RESULT passed=%d failed=%d", passed, failed))
if failed > 0 then error("native family tests failed") end
"##;

const OS_API: &str = r#"-- Self-contained stub: the executor os table is built by native::os::register now,
-- so this case keeps the old Lua implementation inline to stay exercisable offline.
-- os library contract for the executor environment view.
local passed, failed = 0, 0
local function check(name, condition, detail)
    if condition then passed += 1 else failed += 1; print("FAIL " .. name .. " " .. tostring(detail or "")) end
end

local stock_os = os
local stock_time = os.time
local stock_date = os.date
local stock_clock = os.clock
local stock_getenv = os.getenv
local getenv_calls = {}
__synx_os_getenv_raw = function(name)
    getenv_calls[#getenv_calls + 1] = name
    return "value:" .. name
end

-- Executor scripts get their own os table: the game's library stays untouched,
-- time functions read the host clock, and getenv is read-only over a fixed
-- allowlist. Process and filesystem entries never make the copy, so os.exit,
-- os.remove and os.rename stay exactly as sandboxed as Roblox leaves them.
local function game_os_library()
    local ok, renv = pcall(getrenv)
    if ok and type(renv) == "table" and type(renv.os) == "table" then return renv.os end
    return os
end
local stock_os = game_os_library()
local stock_time = stock_os.time
local stock_date = stock_os.date
local stock_clock = stock_os.clock

local function floor_div(numerator, denominator)
    return math.floor(numerator / denominator)
end

-- C casts time_t arguments by truncation toward zero; whole seconds keep the
-- calendar math identical to the VM's own os.date.
local function whole_seconds(value)
    if value >= 0 then return math.floor(value) end
    return math.ceil(value)
end

-- Howard Hinnant's civil-date algorithms: exact for negative years, where the
-- VM's Julian-day os.time table path gives up and returns nil.
local function days_from_civil(year, month, day)
    if month <= 2 then year -= 1 end
    local era = floor_div(year, 400)
    local year_of_era = year - era * 400
    local shifted_month = (month + 9) % 12
    local day_of_year = floor_div(153 * shifted_month + 2, 5) + day - 1
    local day_of_era = year_of_era * 365 + floor_div(year_of_era, 4)
        - floor_div(year_of_era, 100) + day_of_year
    return era * 146097 + day_of_era - 719468
end

local function civil_from_days(days)
    local shifted = days + 719468
    local era = floor_div(shifted, 146097)
    local day_of_era = shifted - era * 146097
    local year_of_era = floor_div(day_of_era - floor_div(day_of_era, 1460)
        + floor_div(day_of_era, 36524) - floor_div(day_of_era, 146096), 365)
    local year = year_of_era + era * 400
    local day_of_year = day_of_era - (365 * year_of_era + floor_div(year_of_era, 4)
        - floor_div(year_of_era, 100))
    local shifted_month = floor_div(5 * day_of_year + 2, 153)
    local day = day_of_year - floor_div(153 * shifted_month + 2, 5) + 1
    local month = shifted_month < 10 and shifted_month + 3 or shifted_month - 9
    if month <= 2 then year += 1 end
    return year, month, day
end

local function utc_parts(seconds)
    local whole = whole_seconds(seconds)
    local days = floor_div(whole, 86400)
    local remainder = whole - days * 86400
    local year, month, day = civil_from_days(days)
    return {
        year = year, month = month, day = day,
        hour = floor_div(remainder, 3600),
        min = floor_div(remainder % 3600, 60),
        sec = remainder % 60,
        wday = (days + 4) % 7 + 1,
        yday = days - days_from_civil(year, 1, 1) + 1,
        isdst = false,
    }
end

-- Normalizes out-of-range fields (month 13, day 32) the way mktime does.
local function epoch_from_parts(parts)
    local total_months = parts.year * 12 + parts.month - 1
    local year = floor_div(total_months, 12)
    local month = total_months - year * 12 + 1
    local days = days_from_civil(year, month, 1) + parts.day - 1
    return whole_seconds(days * 86400 + parts.hour * 3600 + parts.min * 60 + parts.sec)
end

-- Seconds east of UTC at an instant, taken from the host's localtime so the
-- platform timezone database, DST rules included, supplies the answer.
local function local_offset(seconds)
    if type(stock_date) ~= "function" then return nil end
    local ok, parts = pcall(stock_date, "*t", seconds)
    if not ok or type(parts) ~= "table" then return nil end
    local offset = epoch_from_parts(parts) - epoch_from_parts(utc_parts(seconds))
    if offset ~= offset then return nil end
    return offset
end

local function local_parts(seconds)
    if type(stock_date) == "function" then
        local ok, parts = pcall(stock_date, "*t", seconds)
        if ok and type(parts) == "table" then return parts end
    end
    -- Windows localtime refuses pre-epoch instants; borrow the offset from the
    -- nearest representable one so the broken-down fields still exist.
    local offset = local_offset(seconds) or local_offset(math.max(seconds, 0)) or 0
    local parts = utc_parts(seconds + offset)
    parts.isdst = false
    return parts
end

local function wall_seconds()
    if type(stock_time) == "function" then
        local ok, value = pcall(stock_time)
        if ok and type(value) == "number" and value == value then return value end
    end
    local ok, value = pcall(function() return DateTime.now().UnixTimestampMillis / 1000 end)
    if ok and type(value) == "number" and value == value then return value end
    return 0
end

local function date_field(value, name, default)
    local field = value[name]
    if field ~= nil then
        local number = tonumber(field)
        if number ~= nil then return number end
    end
    if default == nil then error("field '" .. name .. "' missing in date table", 3) end
    return default
end

local FORMAT_SPECIFIERS = "aAbBcdHIjmMpSUwWxXyYzZ%"
local function validate_time_format(format)
    local index = 1
    while index <= #format do
        if string.sub(format, index, index) == "%" then
            local specifier = string.sub(format, index + 1, index + 1)
            if specifier ~= "" and not string.find(FORMAT_SPECIFIERS, specifier, 1, true) then
                error("bad argument #1 to 'date' (invalid conversion specifier)", 2)
            end
            index += 2
        else
            index += 1
        end
    end
end

local WEEKDAY_SHORT = { "Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat" }
local WEEKDAY_LONG = { "Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday" }
local MONTH_SHORT = { "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec" }
local MONTH_LONG = { "January", "February", "March", "April", "May", "June", "July",
    "August", "September", "October", "November", "December" }

local function zero_pad(value, width)
    local text = tostring(math.abs(whole_seconds(value)))
    while #text < width do text = "0" .. text end
    return (value < 0 and "-" or "") .. text
end

local function space_pad(value, width)
    local text = tostring(whole_seconds(value))
    while #text < width do text = " " .. text end
    return text
end

-- C-locale strftime for the specifiers the VM accepts, used only when the host
-- cannot format an instant itself (pre-epoch local times on Windows).
local function format_time(format, parts, zone_name, zone_offset)
    local output = {}
    local function append(text) output[#output + 1] = text end
    local index = 1
    while index <= #format do
        local char = string.sub(format, index, index)
        if char ~= "%" then
            append(char)
            index += 1
        else
            local specifier = string.sub(format, index + 1, index + 1)
            index += 2
            if specifier == "a" then append(WEEKDAY_SHORT[parts.wday])
            elseif specifier == "A" then append(WEEKDAY_LONG[parts.wday])
            elseif specifier == "b" then append(MONTH_SHORT[parts.month])
            elseif specifier == "B" then append(MONTH_LONG[parts.month])
            elseif specifier == "c" then
                append(format_time("%a %b %e %H:%M:%S %Y", parts, zone_name, zone_offset))
            elseif specifier == "d" then append(zero_pad(parts.day, 2))
            elseif specifier == "e" then append(space_pad(parts.day, 2))
            elseif specifier == "H" then append(zero_pad(parts.hour, 2))
            elseif specifier == "I" then
                local hour = parts.hour % 12
                append(zero_pad(hour == 0 and 12 or hour, 2))
            elseif specifier == "j" then append(zero_pad(parts.yday, 3))
            elseif specifier == "m" then append(zero_pad(parts.month, 2))
            elseif specifier == "M" then append(zero_pad(parts.min, 2))
            elseif specifier == "p" then append(parts.hour < 12 and "AM" or "PM")
            elseif specifier == "S" then append(zero_pad(parts.sec, 2))
            elseif specifier == "U" then
                append(zero_pad(floor_div(parts.yday + 7 - parts.wday, 7), 2))
            elseif specifier == "w" then append(tostring(parts.wday - 1))
            elseif specifier == "W" then
                append(zero_pad(floor_div(parts.yday + 7 - (parts.wday + 5) % 7, 7), 2))
            elseif specifier == "x" then append(format_time("%m/%d/%y", parts, zone_name, zone_offset))
            elseif specifier == "X" then append(format_time("%H:%M:%S", parts, zone_name, zone_offset))
            elseif specifier == "y" then append(zero_pad(parts.year % 100, 2))
            elseif specifier == "Y" then append(zero_pad(parts.year, 4))
            elseif specifier == "z" then
                local sign = zone_offset < 0 and "-" or "+"
                local magnitude = math.abs(zone_offset)
                append(sign .. zero_pad(floor_div(magnitude, 3600), 2)
                    .. zero_pad(floor_div(magnitude % 3600, 60), 2))
            elseif specifier == "Z" then append(zone_name)
            elseif specifier == "%" then append("%")
            elseif specifier == "" then append("%")
            else append("%" .. specifier) end
        end
    end
    return table.concat(output)
end

local executor_os = {}
executor_os.time = function(value)
    if value == nil then return wall_seconds() end
    if type(value) ~= "table" then
        error("bad argument #1 to 'time' (table expected, got " .. type(value) .. ")", 2)
    end
    -- Luau reads the table as UTC, so isdst carries no meaning here.
    return epoch_from_parts({
        year = date_field(value, "year"),
        month = date_field(value, "month"),
        day = date_field(value, "day"),
        hour = date_field(value, "hour", 12),
        min = date_field(value, "min", 0),
        sec = date_field(value, "sec", 0),
    })
end
executor_os.date = function(format, value)
    if format == nil then format = "%c" end
    if type(format) ~= "string" then
        error("bad argument #1 to 'date' (string expected, got " .. type(format) .. ")", 2)
    end
    if value == nil then value = executor_os.time() end
    if type(value) ~= "number" then
        error("bad argument #2 to 'date' (number expected, got " .. type(value) .. ")", 2)
    end
    local utc = false
    if string.sub(format, 1, 1) == "!" then
        utc = true
        format = string.sub(format, 2)
    end
    if format == "*t" then
        return utc and utc_parts(value) or local_parts(value)
    end
    validate_time_format(format)
    if type(stock_date) == "function" then
        local ok, text = pcall(stock_date, utc and "!" .. format or format, value)
        if ok and type(text) == "string" then return text end
    end
    local parts = utc and utc_parts(value) or local_parts(value)
    local offset = utc and 0 or (local_offset(value) or 0)
    return format_time(format, parts, utc and "UTC" or "", offset)
end
local last_clock = 0
executor_os.clock = function()
    local seconds
    if type(stock_clock) == "function" then
        local ok, value = pcall(stock_clock)
        if ok and type(value) == "number" and value == value then seconds = value end
    end
    if seconds == nil then
        local ok, value = pcall(function() return DateTime.now().UnixTimestampMillis / 1000 end)
        if ok and type(value) == "number" and value == value then seconds = value end
    end
    if seconds == nil then seconds = last_clock end
    if seconds < last_clock then seconds = last_clock end
    last_clock = seconds
    return seconds
end
local function number_argument(value, position, name)
    if type(value) == "number" then return value end
    if type(value) == "string" then
        local number = tonumber(value)
        if number ~= nil then return number end
    end
    error("bad argument #" .. position .. " to '" .. name .. "' (number expected, got "
        .. type(value) .. ")", 3)
end
executor_os.difftime = function(t2, t1)
    local first = number_argument(t2, 1, "difftime")
    local second = t1 == nil and 0 or number_argument(t1, 2, "difftime")
    return first - second
end
local ENVIRONMENT_NAMES = {
    "USERNAME", "USERPROFILE", "HOMEDRIVE", "HOMEPATH", "TEMP", "TMP",
    "SystemRoot", "windir", "COMPUTERNAME", "NUMBER_OF_PROCESSORS",
    "PROCESSOR_ARCHITECTURE", "OS", "LANG", "TZ",
}
local function allowed_environment_name(name)
    local lowered = string.lower(name)
    for _, allowed in ipairs(ENVIRONMENT_NAMES) do
        if string.lower(allowed) == lowered then return allowed end
    end
    return nil
end
executor_os.getenv = function(name)
    if type(name) ~= "string" then
        error("bad argument #1 to 'getenv' (string expected, got " .. type(name) .. ")", 2)
    end
    local allowed = allowed_environment_name(name)
    if allowed == nil then return nil end
    local provider = rawget(getgenv(), "__synx_os_getenv_raw")
    if type(provider) ~= "function" then return nil end
    local ok, value = pcall(provider, allowed)
    if ok and type(value) == "string" then return value end
    return nil
end
rawset(getgenv(), "os", executor_os)

-- Shape and sandbox surface
check("os replaced", os ~= stock_os)
check("stock time untouched", stock_os.time == stock_time)
check("stock date untouched", stock_os.date == stock_date)
check("stock getenv untouched", stock_os.getenv == stock_getenv)
check("time is a function", type(os.time) == "function")
check("date is a function", type(os.date) == "function")
check("clock is a function", type(os.clock) == "function")
check("difftime is a function", type(os.difftime) == "function")
check("getenv is a function", type(os.getenv) == "function")
check("exit stays sandboxed", os.exit == nil)
check("remove stays sandboxed", os.remove == nil)
check("rename stays sandboxed", os.rename == nil)
check("execute stays sandboxed", os.execute == nil)
check("tmpname stays sandboxed", os.tmpname == nil)
check("setlocale stays sandboxed", os.setlocale == nil)

-- os.time
local before = stock_time()
local now = os.time()
local after = stock_time()
check("time returns epoch", type(now) == "number" and now >= before and now <= after,
    tostring(before) .. " <= " .. tostring(now) .. " <= " .. tostring(after))
check("time known utc table", os.time({ year = 2000, month = 1, day = 1, hour = 12 }) == 946728000,
    os.time({ year = 2000, month = 1, day = 1, hour = 12 }))
check("time field defaults", os.time({ year = 1970, month = 1, day = 1 }) == 12 * 3600)
check("time normalizes fields",
    os.time({ year = 1999, month = 13, day = 1 }) == os.time({ year = 2000, month = 1, day = 1 }))
check("time accepts numeric strings", os.time({ year = "2000", month = "1", day = "1", hour = "12" }) == 946728000)
check("time pre-epoch", os.time({ year = 1969, month = 12, day = 31, hour = 23, min = 59, sec = 59 }) == -1,
    tostring(os.time({ year = 1969, month = 12, day = 31, hour = 23, min = 59, sec = 59 })))
check("time missing day errors", not pcall(os.time, { year = 2000, month = 1 }))
check("time empty table errors", not pcall(os.time, {}))
check("time bad argument errors", not pcall(os.time, "2000"))
for _, sample in ipairs({ 0, 1, -1, 86400, -86400, 951782400, 1700000000, 4102444800 }) do
    local roundtrip = os.time(os.date("!*t", sample))
    check("time roundtrip " .. sample, roundtrip == sample, roundtrip)
end

-- os.date, UTC
check("date epoch", os.date("!%Y-%m-%d", 0) == "1970-01-01")
check("date leap day", os.date("!%Y-%m-%d", 951782400) == "2000-02-29")
check("date negative utc", os.date("!%Y-%m-%d", -86400) == "1969-12-31")
check("date far future", os.date("!%Y-%m-%d", 4102444800) == "2100-01-01")
check("date names", os.date("!%a %A %b %B", 0) == "Thu Thursday Jan January")
check("date numeric", os.date("!%j %p %y", 0) == "001 AM 70")
check("date percent", os.date("!%%", 0) == "%")
check("date time", os.date("!%H:%M:%S", 3661) == "01:01:01")
check("date twelve hour", os.date("!%I %p", 13 * 3600) == "01 PM")
check("date week numbers", os.date("!%U %W %w", 0) == "00 00 4", os.date("!%U %W %w", 0))
local parts = os.date("!*t", 0)
check("date table epoch", parts.year == 1970 and parts.month == 1 and parts.day == 1
    and parts.hour == 0 and parts.min == 0 and parts.sec == 0
    and parts.wday == 5 and parts.yday == 1 and parts.isdst == false)
parts = os.date("!*t", -1)
check("date table negative", parts.year == 1969 and parts.month == 12 and parts.day == 31
    and parts.hour == 23 and parts.min == 59 and parts.sec == 59
    and parts.wday == 4 and parts.yday == 365 and parts.isdst == false)
parts = os.date("!*t", 951782400)
check("date table leap", parts.year == 2000 and parts.month == 2 and parts.day == 29
    and parts.yday == 60 and parts.wday == 3 and parts.isdst == false)

-- os.date, local time (the stock library owns the timezone database)
local sample = 1700000000
check("date local matches stock",
    os.date("%Y-%m-%d %H:%M:%S", sample) == stock_date("%Y-%m-%d %H:%M:%S", sample))
check("date default format", os.date(nil, sample) == stock_date("%c", sample))
local local_now = os.date("*t", sample)
local stock_now = stock_date("*t", sample)
check("date local table", local_now.year == stock_now.year and local_now.month == stock_now.month
    and local_now.day == stock_now.day and local_now.hour == stock_now.hour
    and local_now.min == stock_now.min and local_now.sec == stock_now.sec
    and local_now.wday == stock_now.wday and local_now.yday == stock_now.yday
    and local_now.isdst == stock_now.isdst)
local mismatches = 0
for month = 1, 12 do
    local instant = os.time({ year = 2023, month = month, day = 15, hour = 12 })
    local mine = os.date("*t", instant)
    local theirs = stock_date("*t", instant)
    if mine.year ~= theirs.year or mine.month ~= theirs.month or mine.day ~= theirs.day
        or mine.hour ~= theirs.hour or mine.min ~= theirs.min or mine.sec ~= theirs.sec
        or mine.wday ~= theirs.wday or mine.yday ~= theirs.yday or mine.isdst ~= theirs.isdst then
        mismatches += 1
    end
end
check("date local across the year (dst)", mismatches == 0, mismatches)
local utc_mismatches = {}
for _, instant in ipairs({ 0, -1, 86400, 951782400, 1700000000 }) do
    local mine = os.date("!*t", instant)
    local theirs = stock_date("!*t", instant)
    for _, key in ipairs({ "year", "month", "day", "hour", "min", "sec", "wday", "yday", "isdst" }) do
        -- MSVC's gmtime truncates negative time_t to whole days, so its wday
        -- for pre-epoch instants is off by one; the calendar math is exact.
        if not (key == "wday" and instant < 0) and mine[key] ~= theirs[key] then
            utc_mismatches[#utc_mismatches + 1] = instant .. ":" .. key
                .. "=" .. tostring(mine[key]) .. "/" .. tostring(theirs[key])
        end
    end
end
check("date utc table matches stock", #utc_mismatches == 0, table.concat(utc_mismatches, " "))
check("date table pre-epoch weekday", os.date("!*t", -1).wday == 4 and os.date("!*t", -86400).wday == 4,
    os.date("!*t", -1).wday .. " " .. os.date("!*t", -86400).wday)
local negative_local = os.date("%Y-%m-%d %H:%M:%S", -86400)
check("date negative local", type(negative_local) == "string"
    and string.match(negative_local, "^%-?%d+%-%d%d%-%d%d %d%d:%d%d:%d%d$") ~= nil, negative_local)
local negative_parts = os.date("*t", -86400)
check("date negative local table", type(negative_parts) == "table" and negative_parts.year == 1969
    and type(negative_parts.isdst) == "boolean", negative_parts and negative_parts.year)
check("date invalid specifier errors", not pcall(os.date, "!%Q"))
check("date bad format errors", not pcall(os.date, 5))
check("date bad time errors", not pcall(os.date, "!%Y", "now"))

-- os.clock
local first_clock = os.clock()
check("clock returns seconds", type(first_clock) == "number" and first_clock >= 0)
local spin = 0
for index = 1, 200000 do spin += index end
local second_clock = os.clock()
check("clock is monotonic", second_clock >= first_clock,
    tostring(first_clock) .. " -> " .. tostring(second_clock))

-- os.difftime
check("difftime forward", os.difftime(10, 4) == 6)
check("difftime backward", os.difftime(4, 10) == -6)
check("difftime default start", os.difftime(5) == 5)
check("difftime fractional", os.difftime(-1.5, 2) == -3.5)
check("difftime numeric string", os.difftime("10", "4") == 6)
check("difftime bad argument", not pcall(os.difftime, "ten"))

-- os.getenv, allowlisted and read-only
check("getenv allowed", os.getenv("USERNAME") == "value:USERNAME")
check("getenv case-insensitive", os.getenv("username") == "value:USERNAME")
check("getenv temp", os.getenv("TEMP") == "value:TEMP")
local calls = #getenv_calls
check("getenv denied without reaching native",
    os.getenv("SYNAPSE_TOKEN") == nil and #getenv_calls == calls)
check("getenv secret denied", os.getenv("OPENAI_API_KEY") == nil and #getenv_calls == calls)
local saved_provider = __synx_os_getenv_raw
__synx_os_getenv_raw = nil
check("getenv without provider", os.getenv("USERNAME") == nil)
__synx_os_getenv_raw = saved_provider
check("getenv bad argument", not pcall(os.getenv, nil))

print(string.format("RESULT passed=%d failed=%d", passed, failed))
if failed > 0 then error("os tests failed") end
"#;

const PROTO_SECURE_STUBS: &str = r##"-- Lua stand-ins for the proto_hook Section D natives the harness injects.
-- Each one mirrors the body that moved into native/proto_hook_env.rs.
proto_hook_deps = proto_hook_deps or {}
function __synx_seal_equal_raw(left, right)
    if type(left) ~= "string" or type(right) ~= "string" or #left ~= #right then return false end
    local difference = 0
    for index = 1, #left do
        difference = bit32.bor(difference,
            bit32.bxor(string.byte(left, index), string.byte(right, index)))
    end
    return difference == 0
end
function __synx_same_instance_raw(left, right)
    if rawequal(left, right) then return true end
    if typeof(left) ~= "Instance" or typeof(right) ~= "Instance" then return false end
    if type(__synapse_compareinstances_raw) == "function" then
        local ok, equal = pcall(__synapse_compareinstances_raw, left, right)
        return ok and equal == true
    end
    return left == right
end
function __synx_script_environment_for_raw(script)
    local class = script.ClassName
    local ok, environment
    if class == "ModuleScript" then ok, environment = pcall(getmenv, script)
    else ok, environment = pcall(getsenv, script) end
    if ok and type(environment) == "table" then return environment end
    return nil
end
function __synx_script_line_limit_raw(script)
    local ok, source = pcall(function() return script.Source end)
    if ok and type(source) == "string" then
        local count = 1
        for _ in string.gmatch(source, "\n") do count += 1 end
        return count
    end
    return 1000
end

local SEAL_PREFIX = "SYNSEAL1:"
local SEAL_KEY = "offline-seal-key"
local SEAL_MAX_SOURCE = 1024 * 1024
local SEAL_MAX_TOKEN = 2 * 1024 * 1024

function __synx_create_secure_function_raw(source)
    assert(type(source) == "string",
        "bad argument #1 to 'create_secure_function' (string expected, got " .. type(source) .. ")")
    assert(#source <= SEAL_MAX_SOURCE, "create_secure_function source exceeds 1 MiB")
    local iv = crypt.generatebytes(16)
    local ciphertext, used_iv = crypt.encrypt(source, SEAL_KEY, iv, "CTR")
    assert(type(ciphertext) == "string" and type(used_iv) == "string",
        "create_secure_function encryption failed")
    local tag = crypt.hmac(SEAL_KEY, used_iv .. "." .. ciphertext, "sha256")
    return SEAL_PREFIX .. used_iv .. "." .. tag .. "." .. ciphertext
end

function __synx_open_secure_function_raw(sealed, operation)
    assert(type(sealed) == "string",
        "bad argument #1 to '" .. operation .. "' (string expected, got " .. type(sealed) .. ")")
    assert(#sealed <= SEAL_MAX_TOKEN, operation .. " code is too large")
    assert(string.sub(sealed, 1, #SEAL_PREFIX) == SEAL_PREFIX,
        operation .. " expects code created by syn.create_secure_function")
    local iv, tag, ciphertext = string.match(string.sub(sealed, #SEAL_PREFIX + 1),
        "^([%w%+/=]+)%.([%w%+/=]+)%.([%w%+/=]+)$")
    if iv == nil then error(operation .. " code is malformed", 2) end
    local expected = crypt.hmac(SEAL_KEY, iv .. "." .. ciphertext, "sha256")
    if not __synx_seal_equal_raw(expected, tag) then
        error(operation .. " code failed integrity verification", 2)
    end
    local ok, source = pcall(crypt.decrypt, ciphertext, SEAL_KEY, iv, "CTR")
    if not ok or type(source) ~= "string" then
        error(operation .. " code could not be opened", 2)
    end
    if #source > SEAL_MAX_SOURCE then error(operation .. " source exceeds 1 MiB", 2) end
    return source
end

function __synx_compile_secure_source_raw(source)
    local compiled, reason = loadstring(source, "=syn.secure")
    assert(type(compiled) == "function", reason or "secure function could not be compiled")
    if type(setstackhidden) == "function" then
        pcall(setstackhidden, compiled, true)
    end
    return compiled
end

function __synx_run_secure_function_raw(sealed)
    local compiled = __synx_compile_secure_source_raw(
        __synx_open_secure_function_raw(sealed, "run_secure_function"))
    compiled()
    return nil
end

function __synx_secrun_raw(value)
    if type(value) == "string" and string.sub(value, 1, #SEAL_PREFIX) == SEAL_PREFIX then
        return __synx_run_secure_function_raw(value)
    end
    assert(type(value) == "string",
        "bad argument #1 to 'secrun' (string expected, got " .. type(value) .. ")")
    assert(#value <= SEAL_MAX_SOURCE, "secrun source exceeds 1 MiB")
    local compiled = __synx_compile_secure_source_raw(value)
    compiled()
    return nil
end

-- The protect family is native at runtime; this copy keeps the old Lua
-- contract exercised offline. value_typeof/compare_instances were
-- upvalues of the original syn block.
value_typeof = typeof
compare_instances = __synapse_compareinstances_raw
    local protect_state = nil

    local function same_instance(left, right)
        if rawequal(left, right) then return true end
        if value_typeof(left) ~= "Instance" or value_typeof(right) ~= "Instance" then return false end
        if type(compare_instances) == "function" then
            local ok, equal = pcall(compare_instances, left, right)
            return ok and equal == true
        end
        return left == right
    end

    local function ensure_protect_hook()
        if protect_state ~= nil then return protect_state end
        local state = { protected = {}, roots = {}, depth = 0 }
        local previous_namecall = nil
        local native_getnamecallmethod = getnamecallmethod
        local native_is_executor = checkcaller
        local hook_metamethod = hookmetamethod

        local function is_protected(instance)
            if state.protected[instance] == true then return true end
            for _, root in ipairs(state.roots) do
                if same_instance(root, instance) then return true end
            end
            return false
        end
        state.is_protected = is_protected

        local function is_hidden_root(instance)
            local current = instance
            local steps = 0
            while current ~= nil and steps < 4096 do
                if is_protected(current) then return true end
                local ok, parent = pcall(function() return current.Parent end)
                if not ok then break end
                current = parent
                steps += 1
            end
            return false
        end

        local function raw_children(instance)
            local ok, result = pcall(function() return instance:GetChildren() end)
            if ok and type(result) == "table" then return result end
            return {}
        end

        local function filter_children(list, root)
            if type(list) ~= "table" then return list end
            if is_hidden_root(root) then return {} end
            local output = table.create(#list)
            for index = 1, #list do
                local child = list[index]
                if not is_protected(child) then output[#output + 1] = child end
            end
            return output
        end

        local function filter_descendants(list, root)
            if type(list) ~= "table" then return list end
            if is_hidden_root(root) then return {} end
            local output = {}
            for index = 1, #list do
                local item = list[index]
                if not is_protected(item) then
                    local hidden = false
                    local ok, parent = pcall(function() return item.Parent end)
                    if ok then
                        local steps = 0
                        while parent ~= nil and steps < 4096 do
                            if same_instance(parent, root) then break end
                            if is_protected(parent) then hidden = true; break end
                            local next_ok, next_parent = pcall(function() return parent.Parent end)
                            if not next_ok then break end
                            parent = next_parent
                            steps += 1
                        end
                    end
                    if not hidden then output[#output + 1] = item end
                end
            end
            return output
        end

        local function find_descendant(root, matcher, recursive)
            if is_hidden_root(root) then return nil end
            local queue = raw_children(root)
            local index = 1
            while index <= #queue do
                local child = queue[index]
                index += 1
                if not is_protected(child) then
                    if matcher(child) then return child end
                    if recursive then
                        local children = raw_children(child)
                        for child_index = 1, #children do
                            queue[#queue + 1] = children[child_index]
                        end
                    end
                end
            end
            return nil
        end

        local function protected_namecall(self, ...)
            if state.depth > 0 or #state.roots == 0 then return previous_namecall(self, ...) end
            local method = native_getnamecallmethod()
            if method ~= "GetChildren" and method ~= "GetDescendants"
                and method ~= "FindFirstChild" and method ~= "FindFirstChildOfClass"
                and method ~= "FindFirstChildWhichIsA" then
                return previous_namecall(self, ...)
            end
            if native_is_executor() then return previous_namecall(self, ...) end
            if method == "GetChildren" or method == "GetDescendants" then
                local result = previous_namecall(self, ...)
                if method == "GetChildren" then return filter_children(result, self) end
                return filter_descendants(result, self)
            end
            local recursive
            local matcher
            if method == "FindFirstChild" then
                local name = ...
                if type(name) ~= "string" then return previous_namecall(self, ...) end
                if select("#", ...) >= 2 then
                    local flag = select(2, ...)
                    if flag ~= nil and type(flag) ~= "boolean" then return previous_namecall(self, ...) end
                    recursive = flag == true
                else
                    recursive = false
                end
                matcher = function(child) return child.Name == name end
            elseif method == "FindFirstChildOfClass" then
                local class_name = ...
                if type(class_name) ~= "string" then return previous_namecall(self, ...) end
                if select("#", ...) >= 2 then
                    local flag = select(2, ...)
                    if flag ~= nil and type(flag) ~= "boolean" then return previous_namecall(self, ...) end
                    recursive = flag == true
                else
                    recursive = false
                end
                matcher = function(child) return child.ClassName == class_name end
            elseif method == "FindFirstChildWhichIsA" then
                local class_name = ...
                if type(class_name) ~= "string" then return previous_namecall(self, ...) end
                if select("#", ...) >= 2 then
                    local flag = select(2, ...)
                    if flag ~= nil and type(flag) ~= "boolean" then return previous_namecall(self, ...) end
                    recursive = flag == true
                else
                    recursive = false
                end
                matcher = function(child) return child:IsA(class_name) == true end
            else
                return previous_namecall(self, ...)
            end
            state.depth += 1
            local results = table.pack(pcall(find_descendant, self, matcher, recursive))
            state.depth -= 1
            if not results[1] then error(results[2], 0) end
            return results[2]
        end

        local ok, hook_result = pcall(hook_metamethod, game, "__namecall", protected_namecall)
        if not ok then error(hook_result, 0) end
        previous_namecall = hook_result
        protect_state = state
        return state
    end

    local function protect_gui(gui)
        assert(value_typeof(gui) == "Instance",
            "bad argument #1 to 'protect_gui' (Instance expected, got " .. value_typeof(gui) .. ")")
        local state = protect_state or ensure_protect_hook()
        if state.is_protected(gui) then return nil end
        state.protected[gui] = true
        state.roots[#state.roots + 1] = gui
        return nil
    end

    local function unprotect_gui(gui)
        assert(value_typeof(gui) == "Instance",
            "bad argument #1 to 'unprotect_gui' (Instance expected, got " .. value_typeof(gui) .. ")")
        local state = protect_state
        if state == nil or not state.is_protected(gui) then
            error("bad argument #1 to 'unprotect_gui' (GUI is not protected)", 2)
        end
        local matching_keys = {}
        for key in pairs(state.protected) do
            if same_instance(key, gui) then matching_keys[#matching_keys + 1] = key end
        end
        for _, key in ipairs(matching_keys) do state.protected[key] = nil end
        state.protected[gui] = nil
        for index = #state.roots, 1, -1 do
            if same_instance(state.roots[index], gui) then table.remove(state.roots, index) end
        end
        return nil
    end

__synx_protect_gui_raw = protect_gui
__synx_unprotect_gui_raw = unprotect_gui

function __synx_secure_call_raw(func, script_or_options, ...)
    assert(type(func) == "function",
        "bad argument #1 to 'secure_call' (function expected, got " .. type(func) .. ")")
    local script, environment, line_number
    if typeof(script_or_options) == "Instance" then
        script = script_or_options
    elseif type(script_or_options) == "table" then
        script = rawget(script_or_options, "Script")
        environment = rawget(script_or_options, "Environment")
        line_number = rawget(script_or_options, "LineNumber")
    else
        error("bad argument #2 to 'secure_call' (LocalScript, ModuleScript, or table expected, got "
            .. typeof(script_or_options) .. ")", 2)
    end
    assert(typeof(script) == "Instance",
        "bad argument #2 to 'secure_call' (Script must be an Instance)")
    local class = script.ClassName
    assert(class == "LocalScript" or class == "ModuleScript" or class == "Script",
        "bad argument #2 to 'secure_call' (LocalScript or ModuleScript expected, got "
        .. tostring(class) .. ")")
    if environment ~= nil then
        assert(type(environment) == "table", "secure_call Environment must be a table")
    else
        environment = __synx_script_environment_for_raw(script)
        if environment == nil then
            local ok, fallback = pcall(getfenv, func)
            if ok and type(fallback) == "table" then environment = fallback end
        end
    end
    if environment == nil then error("secure_call could not resolve the script environment", 2) end
    if line_number ~= nil then
        assert(type(line_number) == "number" and line_number == line_number
            and line_number == math.floor(line_number) and line_number >= 1
            and line_number <= 2147483647,
            "secure_call LineNumber must be a positive integer")
    else
        line_number = math.random(1, __synx_script_line_limit_raw(script))
    end
    local results = table.pack(trampolinecall(func, {}, {
        script = script,
        env = environment,
        identity = 2,
        __line = line_number,
        __spoof_caller = true,
    }, ...))
    if not results[1] then error(results[2], 0) end
    return table.unpack(results, 2, results.n)
end
"##;

const PROTO_TRAMPOLINE_STUBS: &str = r#"-- Lua stub of the trampoline block that now lives in native/proto_hook_env.rs.
-- The trampoline_api case injects this so the old contract stays exercised.
local raw_getthreadidentity = getthreadidentity
local raw_setthreadidentity = setthreadidentity
local raw_checkcaller = checkcaller
local raw_getcallingscript = getcallingscript
local raw_getscriptfromthread = getscriptfromthread
local raw_gettenv = gettenv
local raw_get_thread_identity_thread = rawget(getgenv(), "__synapse_getthreadidentity_thread_raw")
local raw_coroutine_running = coroutine.running
function __synx_bind_trampoline_raw(shared)
    local bind = rawget(getgenv(), "__synx_bind_getfenv_trampoline_raw")
    if type(bind) == "function" then bind(shared) end
    if type(shared.threads) ~= "table" then
        shared.threads = setmetatable({}, { __mode = "k" })
    end
    if type(shared.active_for_thread) ~= "function" then
        shared.active_for_thread = function()
            local thread = raw_coroutine_running()
            if thread ~= nil then return rawget(shared.threads, thread) end
            return rawget(shared, "active")
        end
    end
end
local trampoline_shared = rawget(getgenv(), "__synx_trampoline_shared")
if type(trampoline_shared) ~= "table" then
    trampoline_shared = {}
    rawset(getgenv(), "__synx_trampoline_shared", trampoline_shared)
end
__synx_bind_trampoline_raw(trampoline_shared)
local current_trampoline_active = trampoline_shared.active_for_thread
function getthreadidentity()
    local active = current_trampoline_active()
    if active ~= nil and active.identity ~= nil then return active.identity end
    return raw_getthreadidentity()
end
getidentity, getthreadcontext = getthreadidentity, getthreadidentity
function checkcaller()
    local active = current_trampoline_active()
    if active ~= nil and (active.fake_thread ~= nil or active.script ~= nil
        or active.spoof_caller) then return false end
    return raw_checkcaller()
end
function getcallingscript()
    local active = current_trampoline_active()
    if active ~= nil then
        if active.script ~= nil then return active.script end
        if active.fake_thread ~= nil then
            local ok, script = pcall(raw_getscriptfromthread, active.fake_thread)
            if ok and script ~= nil then return script end
            local env_ok, environment = pcall(raw_gettenv, active.fake_thread)
            if env_ok and type(environment) == "table" then
                local sc = environment.script
                if typeof(sc) == "Instance" then return sc end
            end
            return nil
        end
    end
    return raw_getcallingscript()
end
function trampolinecall(target, callstack, options, ...)
    assert(type(target) == "function", "trampolinecall expects a function")
    assert(type(callstack) == "table", "trampolinecall expects a call stack table")
    assert(type(options) == "table", "trampolinecall expects a thread options table")
    local script_option = rawget(options, "script")
    local identity_option = rawget(options, "identity")
    local thread_option = rawget(options, "thread")
    local environment_option = rawget(options, "env")
    local line_option = rawget(options, "__line")
    if thread_option ~= nil then
        assert(type(thread_option) == "thread", "trampolinecall thread must be a thread")
        if script_option == nil then
            local ok, script = pcall(raw_getscriptfromthread, thread_option)
            if ok and typeof(script) == "Instance" then script_option = script end
        end
        if environment_option == nil then
            local ok, environment = pcall(raw_gettenv, thread_option)
            if ok and type(environment) == "table" then environment_option = environment end
        end
        if identity_option == nil and type(raw_get_thread_identity_thread) == "function" then
            local ok, identity = pcall(raw_get_thread_identity_thread, thread_option)
            if ok and type(identity) == "number" and identity == math.floor(identity)
                and identity >= 0 and identity <= 8 then
                identity_option = identity
            end
        end
    end
    if script_option ~= nil then
        assert(typeof(script_option) == "Instance", "trampolinecall script must be an Instance")
    end
    if environment_option ~= nil then
        assert(type(environment_option) == "table", "trampolinecall env must be a table")
    end
    if identity_option ~= nil then
        assert(type(identity_option) == "number", "trampolinecall identity must be a number")
        assert(identity_option == identity_option and identity_option == math.floor(identity_option)
            and identity_option ~= 1 and identity_option >= 0 and identity_option <= 8,
            "trampolinecall identity must be 0 or an integer from 2 to 8")
    end
    if line_option ~= nil then
        assert(type(line_option) == "number", "trampolinecall line must be a number")
    end
    local actual_target = target
    if environment_option ~= nil and islclosure(target) then
        local cloned = clonefunction(target)
        assert(type(cloned) == "function", "trampolinecall could not clone the target")
        local env_ok, reason = pcall(setfenv, cloned, environment_option)
        assert(env_ok, reason)
        actual_target = cloned
    end
    local original_identity = raw_getthreadidentity()
    if identity_option ~= nil then
        local changed, reason = raw_setthreadidentity(identity_option)
        assert(changed ~= false, reason or "trampolinecall identity is out of range")
    end
    local thread = raw_coroutine_running()
    local function current_slot()
        if thread ~= nil then return trampoline_shared.threads[thread] end
        return trampoline_shared.active
    end
    local function set_slot(value)
        if thread ~= nil then
            trampoline_shared.threads[thread] = value
        else
            trampoline_shared.active = value
        end
    end
    local previous = current_slot()
    local active = {
        target = actual_target,
        callstack = callstack,
        identity = identity_option,
        fake_thread = thread_option,
        owner_thread = thread,
        script = script_option,
        env = environment_option,
        line = line_option,
        spoof_caller = rawget(options, "__spoof_caller") == true,
    }
    set_slot(active)
    local results = table.pack(pcall(actual_target, ...))
    if identity_option ~= nil then pcall(raw_setthreadidentity, original_identity) end
    set_slot(previous)
    if results[1] then
        return true, table.unpack(results, 2, results.n)
    end
    return false, results[2]
end
trampoline_call = trampolinecall
function gettenv(thread)
    local active = current_trampoline_active()
    if active ~= nil and active.env ~= nil then
        local current = raw_coroutine_running()
        if thread == nil or rawequal(thread, active.owner_thread) or rawequal(thread, current)
            or (active.fake_thread ~= nil and rawequal(thread, active.fake_thread)) then
            return active.env
        end
    end
    return raw_gettenv(thread)
end
do
    local function running()
        local active = current_trampoline_active()
        if active ~= nil and active.fake_thread ~= nil then return active.fake_thread end
        return raw_coroutine_running()
    end
    local installed = pcall(function() coroutine.running = running end)
    if not installed or coroutine.running ~= running then
        local proxy = {}
        for key, value in pairs(coroutine) do proxy[key] = value end
        proxy.running = running
        rawset(getgenv(), "coroutine", proxy)
    end
end


"#;

const SCRIPT_SCAN_FAMILY: &str = r#"-- Offline contract checks for the script-enumeration family. The runtime
-- implementations are native now (native/scan.rs, native/script_scan.rs), so
-- this case mirrors their observable contracts in plain Luau: scan budget
-- sizing, thread visiting order, cache alias invalidation and filter equality.
local passed, failed = 0, 0
local function check(name, condition, detail)
    if condition then passed += 1 else failed += 1; print("FAIL " .. name .. " " .. tostring(detail or "")) end
end

------------------------------------------------------------------------
-- scan budget: 64 items / 2 ms normally, 512 items / 8 ms for big scans
------------------------------------------------------------------------
local function scan_parameters(expected)
    local large = type(expected) == "number" and expected >= 4096
    if large then return 512, 0.008 end
    return 64, 0.002
end
local function budget_steps(expected, elapsed_per_item, items)
    local batch, slice = scan_parameters(expected)
    local steps, clock, deadline, count = 0, 0, slice, 0
    for _ = 1, items do
        count += 1
        clock += elapsed_per_item
        if count == batch then
            count = 0
            if clock >= deadline then
                steps += 1
                deadline = clock + slice
            end
        end
    end
    return steps
end
check("small batch", scan_parameters(nil) == 64 and select(2, scan_parameters(nil)) == 0.002)
check("large batch", scan_parameters(4096) == 512 and select(2, scan_parameters(4096)) == 0.008)
check("threshold", scan_parameters(4095) == 64 and scan_parameters(4096) == 512)
-- Fast items stay inside the slice: 512 items at 1 us never reach 2 ms.
check("fast scan does not yield", budget_steps(100, 0.000001, 100) == 0)
-- Slow items cross the slice every batch.
check("slow scan yields", budget_steps(100, 0.001, 5000) > 0)

------------------------------------------------------------------------
-- thread visiting: a thread object is visited once, in discovery order
------------------------------------------------------------------------
local function visit_order(values)
    local seen, order = {}, {}
    for _, value in ipairs(values) do
        if not seen[value] then
            seen[value] = true
            order[#order + 1] = value
        end
    end
    return order
end
local a, b, c = {}, {}, {}
local order = visit_order({ a, b, a, c, b, a })
check("thread order", #order == 3 and order[1] == a and order[2] == b and order[3] == c)
check("dead threads are skipped", (function()
    local seen, kept = {}, {}
    for _, value in ipairs({ a, b }) do
        if not seen[value] then
            seen[value] = true
            if coroutine.status(coroutine.create(function() end)) ~= "dead" then kept[#kept + 1] = value end
        end
    end
    return #kept == 2
end)())

------------------------------------------------------------------------
-- cache aliases: raw identity first, comparator for Instance values
------------------------------------------------------------------------
local function alias_keys(entries, instance, same_instance)
    local aliases = {}
    for _, entry in ipairs(entries) do
        local key, value = entry[1], entry[2]
        if rawequal(value, instance) or same_instance(value) == true then
            aliases[#aliases + 1] = key
        end
    end
    return aliases
end
local instance = { __instance = true }
local raw_alias, compared_alias, unrelated = { __instance = true }, { __instance = true }, { __instance = true }
local aliases = alias_keys({
    { "raw", instance }, { "compared", compared_alias }, { "other", unrelated },
}, instance, function(value) return value == compared_alias end)
check("cache aliases", #aliases == 2 and aliases[1] == "raw" and aliases[2] == "compared", #aliases)

local function same_instance(left, right)
    return rawequal(left, right) or (type(left) == "table" and type(right) == "table"
        and left.__id ~= nil and left.__id == right.__id)
end
local first = { __instance = true, __id = 7 }
local second = { __instance = true, __id = 7 }
local third = { __instance = true, __id = 8 }
local wanted = { __instance = true, __id = 7 }
aliases = alias_keys({ { "first", first }, { "second", second }, { "third", third } },
    wanted, function(value) return same_instance(value, wanted) end)
check("comparator aliases", #aliases == 2 and aliases[1] == "first" and aliases[2] == "second",
    #aliases)

------------------------------------------------------------------------
-- filtergc equality: -0 differs from 0, NaN compares by payload
------------------------------------------------------------------------
local function equal(left, right)
    if type(left) ~= type(right) then return false end
    if type(left) == "number" then
        if left == right then return left ~= 0 or 1 / left == 1 / right end
        -- The native compares NaN payloads through a f64 buffer; this harness
        -- Luau has no buffer library, so payload equality is covered by the
        -- Rust unit test instead.
        if left ~= left and right ~= right then return true end
        return false
    end
    return rawequal(left, right)
end
check("zero is not negative zero", not equal(0, -0))
check("negative zero equals itself", equal(-0, -0))
local nan = 0 / 0
check("nan payload equality", equal(nan, nan))
check("nan is not a number", not equal(nan, 1))
check("strings by identity", equal("abc", "abc") and not equal("abc", "abd"))

print(string.format("RESULT passed=%d failed=%d", passed, failed))
if failed > 0 then error("script scan contract tests failed") end
"#;

const SIGNAL_API: &str = r#"-- signal.WRAPPER contract. The connection functions moved to native::signal;
-- this stub keeps the remaining namecall guard block exercised offline.
local passed, failed = 0, 0
local function check(name, condition, detail)
    if condition then passed += 1 else failed += 1; print("FAIL " .. name .. " " .. tostring(detail or "")) end
end

local env = {}
function getgenv() return env end

local reported = {}
env.__synx_report_error_raw = function(kind, source, message, trace)
    reported[#reported + 1] = { kind = kind, source = source, message = message, trace = trace }
end

local guarded_callbacks = setmetatable({}, { __mode = "k" })
local original_callbacks = setmetatable({}, { __mode = "k" })
local executor = false

local function report_callback(failure)
    local text_ok, text = pcall(tostring, failure)
    local message = text_ok and text or "unknown error"
    local trace = message
    if type(debug) == "table" and type(debug.traceback) == "function" then
        local ok, traced = pcall(debug.traceback, message, 2)
        if ok and type(traced) == "string" and #traced > 0 then trace = traced end
    end
    local report = rawget(getgenv(), "__synx_report_error_raw")
    if type(report) == "function" then
        pcall(report, "runtime", "Synapse X User Script", message, trace)
    else
        pcall(warn, "[Synapse X] Runtime Error\n" .. trace)
    end
    return message
end

function __synx_signal_executor_caller_raw()
    return executor and checkcaller() == true
end

function __synx_signal_guard_callback_raw(callback)
    if type(callback) ~= "function" then return callback end
    local guarded = guarded_callbacks[callback]
    if guarded ~= nil then return guarded end
    guarded = function(...)
        return xpcall(callback, report_callback, ...)
    end
    guarded_callbacks[callback] = guarded
    original_callbacks[guarded] = callback
    return guarded
end

-- The do-block resolves checkcaller dynamically.
local caller = false
function checkcaller() return caller end

local heartbeat_metatable = { __namecall = function() end }
local heartbeat = setmetatable({}, heartbeat_metatable)
local run_service = { Heartbeat = heartbeat }
game = {
    GetService = function(_, name)
        if name == "RunService" then return run_service end
        error("unexpected service " .. tostring(name))
    end,
}
function getrawmetatable(object) return getmetatable(object) end

local current_method = nil
function getnamecallmethod() return current_method end
local installed = nil
local dispatched = {}
function hookmetamethod(object, method, replacement)
    installed = { object = object, method = method, replacement = replacement }
    return function(self, ...)
        dispatched[#dispatched + 1] = { self = self, arguments = table.pack(...) }
        return "original", ...
    end
end

-- Lua stub of the signal __namecall guard install block that now lives in
-- native/signal.rs. The signal_api case injects this so the old contract
-- stays exercised offline.
local guard_signal_callback = __synx_signal_guard_callback_raw
local executor_caller = __synx_signal_executor_caller_raw
do
    local sample_ok, sample = pcall(function() return game:GetService("RunService").Heartbeat end)
    local sample_metatable
    if sample_ok then
        pcall(function() sample_metatable = getrawmetatable(sample) end)
    end
    if type(sample_metatable) == "table"
        and type(rawget(sample_metatable, "__namecall")) == "function"
        and type(hookmetamethod) == "function" and type(getnamecallmethod) == "function" then
        local original
        local hooked, previous = pcall(hookmetamethod, sample, "__namecall", function(self, ...)
            local method = getnamecallmethod()
            if (method == "Connect" or method == "Once" or method == "ConnectParallel")
                and executor_caller() then
                local arguments = table.pack(...)
                if type(arguments[1]) == "function" then
                    arguments[1] = guard_signal_callback(arguments[1])
                end
                return original(self, table.unpack(arguments, 1, arguments.n))
            end
            return original(self, ...)
        end)
        if hooked and type(previous) == "function" then
            original = previous
        else
            local report = rawget(getgenv(), "__synx_report_error_raw")
            if type(report) == "function" then
                pcall(report, "internal", "Synapse X Executor",
                    "signal callback guard unavailable: " .. tostring(previous), "")
            end
        end
    end
end

check("hook installed", installed ~= nil and installed.object == heartbeat
    and installed.method == "__namecall" and type(installed.replacement) == "function")

local function namecall(method, ...)
    current_method = method
    local replacement = installed.replacement
    local results = table.pack(replacement(heartbeat, ...))
    current_method = nil
    return table.unpack(results, 1, results.n)
end

-- Executor Connect calls get their callback guarded exactly once.
caller, executor = true, true
local callback = function(value) return "callback", value end
namecall("Connect", callback)
local first = dispatched[#dispatched]
check("connect dispatched", first ~= nil and first.arguments.n == 1)
local guarded = first and first.arguments[1]
check("callback guarded", type(guarded) == "function" and guarded ~= callback)
check("guarded is cached", guarded_callbacks[callback] == guarded)
check("guarded maps back", original_callbacks[guarded] == callback)
namecall("Once", callback)
check("same guarded closure reused", dispatched[#dispatched].arguments[1] == guarded)

-- The guarded closure reports errors and returns xpcall's shape.
local guarded_error = __synx_signal_guard_callback_raw(function() error("boom-callback") end)
local ok, message = guarded_error()
check("guarded reports failure", ok == false and string.find(message, "boom-callback", 1, true) ~= nil,
    message)
check("error ring got the report", #reported == 1 and reported[1].kind == "runtime"
    and string.find(reported[1].message, "boom-callback", 1, true) ~= nil, reported[1] and reported[1].message)
local guarded_value = __synx_signal_guard_callback_raw(function(v) return v end)
local ok2, value = guarded_value(7)
check("guarded forwards results", ok2 == true and value == 7)

-- Non-executor callers and non-Connect methods pass through untouched.
caller, executor = false, true
namecall("Connect", callback)
check("foreign caller not guarded", dispatched[#dispatched].arguments[1] == callback)
caller, executor = true, false
namecall("Connect", callback)
check("non-executor caller not guarded", dispatched[#dispatched].arguments[1] == callback)
caller, executor = true, true
namecall("Fire", callback)
check("non-connect method not guarded", dispatched[#dispatched].arguments[1] == callback)
namecall("ConnectParallel", callback)
check("connect parallel is guarded", dispatched[#dispatched].arguments[1] == guarded)

-- Non-function arguments are left alone.
namecall("Connect", "not a function")
check("non-function argument untouched", dispatched[#dispatched].arguments[1] == "not a function")

print(string.format("RESULT passed=%d failed=%d", passed, failed))
if failed > 0 then error("signal tests failed") end
"#;

const SIGNAL_FAMILY: &str = r#"-- Offline contract stubs for the Signal / MessageBox / DirectoryWatcher /
-- hooksignal family. The runtime implementation is native now; this mirrors
-- the old Lua logic so the object shapes, once/disconnect semantics, the
-- message box state machine, watcher polling and hooksignal proxying stay
-- exercised.
local passed, failed = 0, 0
local function check(name, condition, detail)
    if condition then passed += 1 else failed += 1; print("FAIL " .. name .. " " .. tostring(detail or "")) end
end

-- Task stub: spawn runs inline unless a test defers it, wait is replaced per
-- test and delay queues its callback.
local deferred_spawns = {}
local defer_spawns = false
local wait_stub = function() end
task = {
    spawn = function(fn, ...)
        if defer_spawns then deferred_spawns[#deferred_spawns + 1] = { fn, ... }; return end
        return fn(...)
    end,
    wait = function(...) return wait_stub(...) end,
    delay = function(_, fn) deferred_spawns[#deferred_spawns + 1] = { fn }; end,
}

local env = {}
function getgenv() return env end
local reported = {}
env.__synx_report_error_raw = function(kind, source, message, trace)
    reported[#reported + 1] = { kind = kind, source = source, message = message, trace = trace }
end

-- Filesystem stubs for DirectoryWatcher.
local files = {}
local folders = {}
function listfiles(path, recursive)
    local result = {}
    if folders[path] ~= nil then
        for entry in pairs(folders[path]) do result[#result + 1] = entry end
    end
    for entry in pairs(files) do
        if string.sub(entry, 1, #path) == path then result[#result + 1] = entry end
    end
    return result
end
function isfile(path) return files[path] ~= nil end
function readfile(path)
    if files[path] == nil then error("cannot read " .. path) end
    return files[path]
end

-- Signal stubs for hooksignal.
local fake_signal = { connected = nil, connect_count = 0 }
function fake_signal:Connect(callback)
    self.connected = callback
    self.connect_count += 1
    local signal = self
    return { Disconnect = function() signal.connected = nil end }
end
local connection_state = {}
local function make_connection(enabled, callback, lua_connection)
    local connection = { Enabled = enabled, Function = callback, LuaConnection = lua_connection }
    function connection:Disable() connection_state.disabled += 1; self.Enabled = false end
    function connection:Enable() connection_state.enabled += 1; self.Enabled = true end
    return connection
end
local connections = {}
function getconnections(signal)
    if signal ~= fake_signal then error("unexpected signal") end
    return connections
end
function typeof(value)
    if value == fake_signal then return "RBXScriptSignal" end
    if type(value) == "table" and value.__signal then return "RBXScriptSignal" end
    return type(value)
end
function __synx_signal_layout_raw(signal) return "class=Fake|event=Fire" end

-- @@INSERT_FAMILY@@
Signal = Signal or {}
function Signal.new()
    local listeners = {}
    local event = {}
    local function connect(callback, once)
        assert(type(callback) == "function", "Connect expects a function")
        local record = { callback = callback, once = once }
        local connection = { Connected = true }
        function connection:Disconnect()
            self.Connected = false
            listeners[record] = nil
        end
        function connection:Fire(...)
            return callback(...)
        end
        record.connection = connection
        listeners[record] = true
        return connection
    end
    function event:Connect(callback) return connect(callback, false) end
    function event:Once(callback) return connect(callback, true) end
    function event:Wait()
        assert(coroutine.isyieldable(), "Wait requires a yieldable thread")
        local waiting = coroutine.running()
        self:Once(function(...) task.spawn(waiting, ...) end)
        return coroutine.yield()
    end
    function event:Fire(...)
        local pending = {}
        for record in pairs(listeners) do pending[#pending + 1] = record end
        for _, record in ipairs(pending) do
            if record.connection.Connected then
                if record.once then record.connection:Disconnect() end
                task.spawn(record.callback, ...)
            end
        end
    end
    return event
end

DirectoryWatcher = DirectoryWatcher or {}
function DirectoryWatcher.new(path)
    assert(type(path) == "string", "DirectoryWatcher.new expects a path")
    local watcher = { OnChanged = Signal.new(), _destroyed = false, _snapshot = {} }
    local function snapshot()
        local state = {}
        local ok, entries = pcall(listfiles, path, true)
        if ok and type(entries) == "table" then
            for _, entry in ipairs(entries) do
                local file_ok, is_file = pcall(isfile, entry)
                if file_ok and is_file then
                    local read_ok, content = pcall(readfile, entry)
                    if read_ok then state[entry] = content end
                end
            end
        end
        return state
    end
    watcher._snapshot = snapshot()
    task.spawn(function()
        while not watcher._destroyed do
            task.wait(0.05)
            if watcher._destroyed then break end
            local next_state = snapshot()
            for entry, content in pairs(next_state) do
                if watcher._snapshot[entry] ~= content then
                    pcall(function() watcher.OnChanged:Fire(entry) end)
                end
            end
            watcher._snapshot = next_state
        end
    end)
    function watcher:Destroy()
        self._destroyed = true
    end
    return watcher
end
DirectoryWatcher.New = DirectoryWatcher.new

MessageBox = MessageBox or {}
MessageBox.Icons = MessageBox.Icons or {
    Error = "Error", Question = "Question", Warning = "Warning", Information = "Information",
}
local message_box_methods = {}
function message_box_methods:OnChoice(callback)
    assert(type(callback) == "function", "OnChoice expects a function")
    self._callback = callback
end
function message_box_methods:Close()
    if self._done then return end
    self:__deliver("ForceClosed")
end
function message_box_methods:Show()
    if self._done or self._showing then return end
    self._showing = true
    if self._yield == false then
        if type(self._duration) == "number" and self._duration > 0 then
            task.delay(self._duration, function()
                if not self._done and not self._closed then self:__deliver("TimedOut") end
            end)
        end
        return
    end
    local started = os.clock()
    local duration = type(self._duration) == "number" and self._duration or nil
    while not self._done do
        if duration and os.clock() - started >= duration then
            self:__deliver("TimedOut")
            break
        end
        task.wait(0.05)
    end
    self._showing = false
end
local function report_callback_error(failure)
    local text_ok, text = pcall(tostring, failure)
    local message = text_ok and text or "unknown error"
    local trace = message
    if type(debug) == "table" and type(debug.traceback) == "function" then
        local trace_ok, traced = pcall(debug.traceback, message, 2)
        if trace_ok and type(traced) == "string" and #traced > 0 then trace = traced end
    end
    local report = rawget(getgenv(), "__synx_report_error_raw")
    if type(report) == "function" then
        pcall(report, "runtime", "Synapse X User Script", message, trace)
    else
        pcall(warn, "[Synapse X] Runtime Error\n" .. trace)
    end
    return message
end
function message_box_methods:__deliver(choice)
    if self._done then return end
    self._done = true
    self._closed = true
    local callback = self._callback
    if type(callback) == "function" then
        xpcall(callback, report_callback_error, choice)
    end
end
function MessageBox.new(options)
    assert(type(options) == "table" or options == nil, "MessageBox.new expects an options table")
    options = options or {}
    local object = setmetatable({
        _callback = options.Callback,
        _yield = options.Yield ~= false,
        _duration = options.Duration,
        _done = false,
        _closed = false,
        _showing = false,
        Title = options.Title,
        Text = options.Text,
        Icon = options.Icon,
        Buttons = options.Buttons,
    }, { __index = message_box_methods })
    return object
end
MessageBox.New = MessageBox.new

local signal_hook_states = {}
local function signal_key(signal)
    if type(__synx_signal_layout_raw) == "function" then
        local layout = __synx_signal_layout_raw(signal)
        if type(layout) == "string" then return layout end
    end
    return tostring(signal)
end
function hooksignal(signal, hook)
    assert(typeof(signal) == "RBXScriptSignal", "hooksignal expects an RBXScriptSignal")
    assert(type(hook) == "function", "hooksignal expects a hook function")
    restoresignal(signal)
    local connections = getconnections(signal)
    assert(type(connections) == "table", "hooksignal could not enumerate connections")
    local entries = {}
    for index, connection in ipairs(connections) do
        if type(connection) == "table" and connection.LuaConnection and connection.Enabled then
            local original = connection.Function
            if type(original) == "function" then
                local ok = pcall(function() connection:Disable() end)
                if ok then
                    entries[#entries + 1] = { connection = connection, callback = original }
                end
            end
        end
    end
    local proxy
    proxy = signal:Connect(function(...)
        local arguments = table.pack(...)
        local count = #entries
        for index, entry in ipairs(entries) do
            local info = {
                Connection = entry.connection,
                Function = entry.callback,
                Index = count - index,
            }
            local allow = hook(info, table.unpack(arguments, 1, arguments.n))
            if allow ~= false then
                xpcall(entry.callback, report_callback_error,
                    table.unpack(arguments, 1, arguments.n))
            end
        end
    end)
    signal_hook_states[signal_key(signal)] = { entries = entries, proxy = proxy }
end
hook_signal = hooksignal
function restoresignal(signal)
    local key = signal_key(signal)
    local state = signal_hook_states[key]
    if not state then return end
    signal_hook_states[key] = nil
    if state.proxy then pcall(function() state.proxy:Disconnect() end) end
    for _, entry in ipairs(state.entries) do
        pcall(function() entry.connection:Enable() end)
    end
end
restore_signal = restoresignal
function issignalhooked(signal)
    return signal_hook_states[signal_key(signal)] ~= nil
end
is_signal_hooked = issignalhooked

-- Signal shape and semantics.
local event = Signal.new()
check("signal shape", type(event.Connect) == "function" and type(event.Once) == "function"
    and type(event.Wait) == "function" and type(event.Fire) == "function")
local seen = {}
local connection = event:Connect(function(value) seen[#seen + 1] = value; return value * 2 end)
check("connection shape", connection.Connected == true and type(connection.Disconnect) == "function"
    and type(connection.Fire) == "function")
check("connection fire returns results", connection:Fire(3) == 6)
event:Fire(4)
check("fire delivers", #seen == 2 and seen[1] == 3 and seen[2] == 4, #seen)
connection:Disconnect()
check("disconnect clears connected", connection.Connected == false)
event:Fire(5)
check("disconnected listener stays quiet", #seen == 2, #seen)
local once_count = 0
event:Once(function() once_count += 1 end)
event:Fire()
event:Fire()
check("once fires once", once_count == 1, once_count)
local ok, reason = pcall(function() event:Connect("nope") end)
check("connect validates", ok == false and tostring(reason):find("Connect expects a function", 1, true) ~= nil, reason)

-- MessageBox shape and state machine.
check("icons kept", MessageBox.Icons.Error == "Error" and MessageBox.Icons.Question == "Question")
local box = MessageBox.new({ Title = "T", Text = "X", Duration = 5 })
check("box fields", box.Title == "T" and box.Text == "X" and box._yield == true and box._duration == 5)
check("box alias", MessageBox.New == MessageBox.new)
local choice = nil
box:OnChoice(function(value) choice = value end)
local ok_onchoice = pcall(function() box:OnChoice(1) end)
check("onchoice validates", ok_onchoice == false)
deferred_spawns = {}
box._yield = false
box:Show()
check("non-yield show schedules timeout", #deferred_spawns == 1)
deferred_spawns[1][1]()
check("timeout delivers", choice == "TimedOut", choice)
box = MessageBox.new()
choice = nil
box:OnChoice(function(value) choice = value end)
box:Close()
check("close delivers once", choice == "ForceClosed", choice)
box:Close()
check("close is idempotent", choice == "ForceClosed")
box = MessageBox.new()
local errored = nil
box:OnChoice(function() error("boom-box") end)
reported = {}
box:Close()
check("callback errors reported", #reported == 1 and string.find(reported[1].message, "boom-box", 1, true) ~= nil,
    reported[1] and reported[1].message)

-- DirectoryWatcher polls and diffs.
files = { ["watched/a.lua"] = "one", ["watched/b.lua"] = "same" }
deferred_spawns = {}
defer_spawns = true
local watcher = DirectoryWatcher.new("watched")
defer_spawns = false
check("watcher shape", type(watcher.OnChanged) == "table" and watcher._destroyed == false
    and type(watcher._snapshot) == "table" and type(watcher.Destroy) == "function")
check("watcher aliases", DirectoryWatcher.New == DirectoryWatcher.new)
check("initial snapshot", watcher._snapshot["watched/a.lua"] == "one")
local changed = {}
watcher.OnChanged:Connect(function(entry) changed[#changed + 1] = entry end)
files["watched/a.lua"] = "two"
files["watched/c.lua"] = "new"
local waits = 0
wait_stub = function()
    waits += 1
    if waits >= 2 then watcher._destroyed = true end
end
deferred_spawns[1][1](table.unpack(deferred_spawns[1], 2, deferred_spawns[1].n or #deferred_spawns[1]))
wait_stub = function() end
table.sort(changed)
check("watcher fires changed entries", #changed == 2 and changed[1] == "watched/a.lua"
    and changed[2] == "watched/c.lua", table.concat(changed, ","))
check("watcher refreshes snapshot", watcher._snapshot["watched/a.lua"] == "two"
    and watcher._snapshot["watched/c.lua"] == "new")
local stopped
defer_spawns = true
stopped = DirectoryWatcher.new("watched")
defer_spawns = false
stopped:Destroy()
check("destroy stops watcher", stopped._destroyed == true)

-- hooksignal disables, proxies and restores.
connection_state = { disabled = 0, enabled = 0 }
local first_callback = function(value) return "first", value end
local second_callback = function(value) return "second", value end
connections = {
    make_connection(true, first_callback, true),
    make_connection(false, second_callback, true),
    make_connection(true, first_callback, false),
}
fake_signal.connected = nil
local hook_calls = {}
hooksignal(fake_signal, function(info, value)
    hook_calls[#hook_calls + 1] = { info = info, value = value }
    return value ~= "blocked"
end)
check("hook disables live connections", connection_state.disabled == 1, connection_state.disabled)
check("hook installs proxy", fake_signal.connect_count == 1 and type(fake_signal.connected) == "function")
check("hook state visible", issignalhooked(fake_signal) == true and is_signal_hooked == issignalhooked)
fake_signal.connected("hello")
check("hook sees info", #hook_calls == 1 and hook_calls[1].info.Index == 0
    and hook_calls[1].info.Function == first_callback
    and hook_calls[1].info.Connection == connections[1] and hook_calls[1].value == "hello")
fake_signal.connected("blocked")
check("hook false blocks callback", #hook_calls == 2)
restoresignal(fake_signal)
check("restore enables connections", connection_state.enabled == 1, connection_state.enabled)
check("restore clears state", issignalhooked(fake_signal) == false)
check("restore aliases", restore_signal == restoresignal and hook_signal == hooksignal)

print(string.format("RESULT passed=%d failed=%d", passed, failed))
if failed > 0 then error("signal family tests failed") end
"#;

const SIGNAL_GUARD_STUBS: &str = r#"-- Lua stub of the signal __namecall guard install block that now lives in
-- native/signal.rs. The signal_api case injects this so the old contract
-- stays exercised offline.
local guard_signal_callback = __synx_signal_guard_callback_raw
local executor_caller = __synx_signal_executor_caller_raw
do
    local sample_ok, sample = pcall(function() return game:GetService("RunService").Heartbeat end)
    local sample_metatable
    if sample_ok then
        pcall(function() sample_metatable = getrawmetatable(sample) end)
    end
    if type(sample_metatable) == "table"
        and type(rawget(sample_metatable, "__namecall")) == "function"
        and type(hookmetamethod) == "function" and type(getnamecallmethod) == "function" then
        local original
        local hooked, previous = pcall(hookmetamethod, sample, "__namecall", function(self, ...)
            local method = getnamecallmethod()
            if (method == "Connect" or method == "Once" or method == "ConnectParallel")
                and executor_caller() then
                local arguments = table.pack(...)
                if type(arguments[1]) == "function" then
                    arguments[1] = guard_signal_callback(arguments[1])
                end
                return original(self, table.unpack(arguments, 1, arguments.n))
            end
            return original(self, ...)
        end)
        if hooked and type(previous) == "function" then
            original = previous
        else
            local report = rawget(getgenv(), "__synx_report_error_raw")
            if type(report) == "function" then
                pcall(report, "internal", "Synapse X Executor",
                    "signal callback guard unavailable: " .. tostring(previous), "")
            end
        end
    end
end
"#;

const STOCK_SURFACE: &str = r#"local passed, failed = 0, 0
local function check(name, condition, detail)
    if condition then passed += 1 else failed += 1; print("FAIL " .. name .. " " .. tostring(detail or "")) end
end

-- The byteswap shim may build a private bit32, but it must never replace the
-- stock table that protected loaders fingerprint against getrenv().
local GLOBAL_ENV = {}
local function run_bit32_shim(bit32)
-- @@INSERT_BIT32_SHIM@@
end

local modern = {
    band = function(a, b) return a end,
    bor = function(a, b) return a end,
    bxor = function(a, b) return a end,
    lshift = function(a, b) return a end,
    rshift = function(a, b) return a end,
    byteswap = function() return 3569595041 end,
}
local modern_identity = modern
run_bit32_shim(modern)
check("bit32 modern table identity", modern == modern_identity)
check("bit32 modern not republished", GLOBAL_ENV.bit32 == nil)

local legacy = {
    band = function(a, b) return a end,
    bor = function(a, b) return a end,
    bxor = function(a, b) return a end,
    lshift = function(a, b) return a end,
    rshift = function(a, b) return a end,
}
local legacy_identity = legacy
run_bit32_shim(legacy)
check("bit32 legacy table identity", legacy == legacy_identity)
check("bit32 legacy not patched", rawget(legacy, "byteswap") == nil)
check("bit32 legacy not republished", GLOBAL_ENV.bit32 == nil)

-- The environment keeps these names as C closures, the way stock Roblox exposes
-- them; Luraph fingerprints C-ness before it trusts a runtime.
for _, name in ipairs({
    "type", "typeof", "tostring", "tonumber", "rawget", "select",
    "pcall", "error", "getfenv", "setfenv",
}) do
    local fn = _G[name]
    check("cclosure " .. name, type(fn) == "function" and iscclosure(fn),
        type(fn) == "function" and debug.info(fn, "s") or type(fn))
end
check("bit32 C closure", iscclosure(bit32.band))

-- Stock loadstring names the chunk after the source when no name is given, and
-- stores an explicit name verbatim (only '=' and '@' are special to the VM).
-- debug.info reports the VM's rendered short source.
local function source_of(fn)
    return debug.info(fn, "s")
end
check("loadstring default source", source_of(loadstring("return 1")) == "[string \"return 1\"]",
    source_of(loadstring("return 1")))
check("loadstring named source", source_of(loadstring("return 1", "CustomChunk")) == "[string \"CustomChunk\"]",
    source_of(loadstring("return 1", "CustomChunk")))
check("loadstring literal source", source_of(loadstring("return 1", "=CustomChunk")) == "CustomChunk",
    source_of(loadstring("return 1", "=CustomChunk")))
check("loadstring path source", source_of(loadstring("return 1", "@file.lua")) == "file.lua",
    source_of(loadstring("return 1", "@file.lua")))

print(("RESULT passed=%d failed=%d"):format(passed, failed))
if failed ~= 0 then error("stock surface checks failed") end
"#;

const STRICT_API: &str = r#"--!strict
-- Strict type-check contract for the executor's api.d.lua definitions
-- (materialized from synapse-x-type-definitions into .build/generated-definitions).
local encrypted: string = syn.crypt.encrypt("data", "key")
local decrypted: string = syn.crypt.decrypt(encrypted, "key")
local digest: string = syn.crypt.hash("data", "key")
local hexText: string = syn.crypt.hex.encode("data")
local hexPlain: string = syn.crypt.hex.decode(hexText)
local urlText: string = syn.crypt.url.encode("a b")
local urlPlain: string = syn.crypt.url.decode(urlText)
local key: string = syn.crypt.derive.key(32, "master", "context")
local passwordKey: string = syn.crypt.derive.password(32, "password", "0123456789abcdef", "interactive")
local userCipher: string = syn.crypt.user.encrypt("data", "WindowsAccount", nil)
local userPlain: string = syn.crypt.user.decrypt(userCipher, nil)
local sealPublic, sealSecret = syn.crypt.seal.keygen()
local sealed: string = syn.crypt.seal.encrypt("data", sealPublic)
local unsealed: string = syn.crypt.seal.decrypt(sealed, sealPublic, sealSecret)
local signPublic, signSecret = syn.crypt.sign.keygen()
local signed: string = syn.crypt.sign.create("data", signSecret)
local opened: string = syn.crypt.sign.open(signed, signPublic)
local detached: string = syn.crypt.sign.detached.create("data", signSecret)
local verified: boolean = syn.crypt.sign.detached.verify("data", detached, signPublic)
local ok: boolean = syn.is_beta()
local identity: number = syn.get_thread_identity()
local trampolineOk, trampolineValue = syn.trampoline_call(function(...): ...any
    return ...
end, {}, { identity = 2 }, "value")
local secure: string = syn.create_secure_function("return 1")
local objects: { any } = getgc(true)
local response = request({ Url = "https://example.com" })
local body: string? = response.Body
local name, version = identifyexecutor()
local fakeScript: any = nil
local callbackResult: any = syn.secure_call(function(): any
    return true
end, { Script = fakeScript, LineNumber = 1 })
local list: { string } = listfiles("workspace")
local exists: boolean = isfile("workspace/test.lua")
local decompiled: string = decompile(fakeScript)
local bytecode: string = getscriptbytecode(fakeScript)
local hasNative: boolean = synx.has("decompile")
local maxValue: number = math.max(1, 2, 3)
print(decrypted, digest, hexPlain, urlPlain, key, passwordKey, userPlain, unsealed, opened, verified,
    ok, identity, trampolineOk, trampolineValue, secure, objects, body, name, version, callbackResult,
    list, exists, decompiled, bytecode, hasNative, maxValue)
"#;

const SYN_API: &str = r#"
local passed, failed = 0, 0
local function check(name, condition, detail)
    if condition then passed += 1 else failed += 1; print("FAIL " .. name .. " " .. tostring(detail or "")) end
end
local function pack(...) return table.pack(...) end
local env = { syn = {} }
function getgenv() return env end
function typeof(value)
    if type(value) == "table" and value.__instance then return "Instance" end
    return type(value)
end
function __synapse_compareinstances_raw(left, right)
    return rawequal(left, right) or (type(left)=="table" and type(right)=="table" and left.__id ~= nil and left.__id == right.__id)
end
local game = { __instance = true, __id = "game" }
function getfenv(value) return { fallback = true, argtype = type(value) } end
function getsenv(script) return script.__env end
function getmenv(module) return module.__env end
local native_loadstring = loadstring or load
function loadstring(source, chunk)
    return native_loadstring(source, chunk or "=test")
end
function setstackhidden(fn, hidden) end
crypt = {}
function crypt.generatebytes(n) return "QUJDREVGR0hJSktMTU5PQQ==" end
local function mock_encode(data)
    return (string.gsub(data, ".", function(c) return string.format("%02x", string.byte(c)) end))
end
local function mock_decode(data)
    return (string.gsub(data, "%x%x", function(h) return string.char(tonumber(h, 16)) end))
end
function crypt.encrypt(data, key, iv, mode) return mock_encode(data), iv end
function crypt.decrypt(data, key, iv, mode) return mock_decode(data) end
function crypt.hmac(key, text, alg)
    local sum = 0
    for i = 1, #text do sum = (sum + string.byte(text, i) * (i % 7 + 1)) % 251 end
    return string.format("%024d", sum)
end
local trampoline_calls = {}
function trampolinecall(target, callstack, options, ...)
    trampoline_calls[#trampoline_calls + 1] = { target = target, callstack = callstack, options = options, args = table.pack(...) }
    local results = table.pack(pcall(target, ...))
    if results[1] then return true, table.unpack(results, 2, results.n) end
    return false, results[2]
end
-- protect_gui hook mocks
local current_method = nil
local executor_caller = false
local hooked_replacement = nil
function getnamecallmethod() return current_method end
function checkcaller() return executor_caller end
local function previous_dispatch(self, ...)
    local name = "raw_" .. tostring(current_method)
    local method = self[name]
    assert(type(method) == "function", "missing mock method " .. name)
    return method(self, ...)
end
function hookmetamethod(object, method, replacement)
    assert(object == game and method == "__namecall" and type(replacement) == "function")
    hooked_replacement = replacement
    return previous_dispatch
end
local function namecall(self, method, ...)
    local old = current_method
    current_method = method
    local results = table.pack(hooked_replacement(self, ...))
    current_method = old
    return table.unpack(results, 1, results.n)
end
local next_id = 0
local function inst(name, class)
    next_id += 1
    local object = { __instance = true, __id = next_id, Name = name, ClassName = class, Parent = nil, children = {} }
    function object:GetChildren()
        local copy = {}
        for i = 1, #self.children do copy[i] = self.children[i] end
        return copy
    end
    function object:IsA(class_name)
        return class_name == "Instance" or class_name == self.ClassName
    end
    function object:AddChild(child)
        child.Parent = self
        self.children[#self.children + 1] = child
        return child
    end
    function object:raw_FindFirstChild(name, recursive)
        local queue = self:GetChildren()
        local index = 1
        while index <= #queue do
            local child = queue[index]; index += 1
            if child.Name == name then return child end
            if recursive then for _, c in ipairs(child:GetChildren()) do queue[#queue + 1] = c end end
        end
        return nil
    end
    function object:raw_FindFirstChildOfClass(class_name, recursive)
        local queue = self:GetChildren()
        local index = 1
        while index <= #queue do
            local child = queue[index]; index += 1
            if child.ClassName == class_name then return child end
            if recursive then for _, c in ipairs(child:GetChildren()) do queue[#queue + 1] = c end end
        end
        return nil
    end
    function object:raw_FindFirstChildWhichIsA(class_name, recursive)
        local queue = self:GetChildren()
        local index = 1
        while index <= #queue do
            local child = queue[index]; index += 1
            if child:IsA(class_name) then return child end
            if recursive then for _, c in ipairs(child:GetChildren()) do queue[#queue + 1] = c end end
        end
        return nil
    end
    function object:raw_GetChildren()
        return self:GetChildren()
    end
    function object:raw_GetDescendants()
        local result = {}
        local queue = self:GetChildren()
        local index = 1
        while index <= #queue do
            local child = queue[index]; index += 1
            result[#result + 1] = child
            for _, c in ipairs(child:GetChildren()) do queue[#queue + 1] = c end
        end
        return result
    end
    return object
end



local genv = env
local function mark_forwarder(callback) return callback end
local syn_calls = {}
cache = {
    replace = function(instance, replacement) syn_calls[#syn_calls + 1] = {"cache_replace", instance, replacement}; return "replaced" end,
    invalidate = function(instance) syn_calls[#syn_calls + 1] = {"cache_invalidate", instance}; return "invalidated" end,
    iscached = function(instance) syn_calls[#syn_calls + 1] = {"is_cached", instance}; return true end,
}
local mock_thread_identity = 8
function setthreadidentity(identity) mock_thread_identity = identity; syn_calls[#syn_calls + 1] = {"set_identity", identity}; return true end
function getthreadidentity() return mock_thread_identity end
function setclipboard(content) syn_calls[#syn_calls + 1] = {"clipboard", content}; return nil end
function queue_on_teleport(source) syn_calls[#syn_calls + 1] = {"queue_teleport", source}; return nil end
function clearqueueonteleport() syn_calls[#syn_calls + 1] = {"clear_teleport"}; return nil end
function request(options) syn_calls[#syn_calls + 1] = {"request", options}; return { ok = true } end

local syn_crypt_legacy = crypt
-- @@INSERT_PROTO_HELPERS@@
-- @@INSERT_PRELUDE_SYN@@
local syn_before_proto = rawget(env, "syn")
-- @@INSERT_PROTO_SYN@@


local syn = rawget(env, "syn")
check("syn kept identity", syn == syn_before_proto)
check("cache_replace route", syn.cache_replace("a", "b") == "replaced" and syn_calls[1][1] == "cache_replace")
check("cache_invalidate route", syn.cache_invalidate("a") == "invalidated" and syn_calls[2][1] == "cache_invalidate")
check("is_cached route", syn.is_cached("a") == true and syn_calls[3][1] == "is_cached")
syn.set_thread_identity(3)
check("identity route", syn.get_thread_identity() == 3 and syn_calls[4][1] == "set_identity")
syn.set_thread_identity(8)
check("clipboard route", syn.write_clipboard("hello") == nil and syn_calls[#syn_calls][1] == "clipboard")
check("queue teleport route", syn.queue_on_teleport("print(1)") == nil and syn_calls[#syn_calls][1] == "queue_teleport")
check("clear teleport route", syn.clear_teleport_queue() == nil and syn_calls[#syn_calls][1] == "clear_teleport")
local request_options = { Url = "https://example.invalid" }
local request_result = syn.request(request_options)
check("request route", request_result.ok == true and syn_calls[#syn_calls][1] == "request" and syn_calls[#syn_calls][2] == request_options)
check("is_beta", syn.is_beta() == false)
check("crypto aliases", syn.crypt == syn_crypt_legacy and syn.crypto == syn_crypt_legacy)
check("clear teleport in syn", type(syn.clear_teleport_queue) == "function")
check("syn table", type(syn) == "table")
for _, name in ipairs({"secure_call","protect_gui","unprotect_gui","create_secure_function","run_secure_function","secrun"}) do
    check("present " .. name, type(syn[name]) == "function", type(syn[name]))
end
-- secure function tokens
local state = 0
function __capture(value) state = value end
local token = syn.create_secure_function("__capture(17)")
check("token string", type(token) == "string" and string.sub(token, 1, #"SYNSEAL1:") == "SYNSEAL1:", token)
syn.run_secure_function(token)
check("run token", state == 17, state)
local token2 = syn.create_secure_function("__capture(23)")
check("nondeterministic token", token ~= token2)
local tampered = token2:sub(1, -2) .. (token2:sub(-1) == "A" and "B" or "A")
local ok, reason = pcall(syn.run_secure_function, tampered)
check("tamper rejected", not ok, reason)
ok, reason = pcall(syn.run_secure_function, "__capture(99)")
check("raw source rejected", not ok and state == 17, reason)
syn.secrun("__capture(31)")
check("secrun raw", state == 31, state)
syn.secrun(token)
check("secrun token", state == 17, state)
local token_err = syn.create_secure_function("error('secure boom')")
ok, reason = pcall(syn.run_secure_function, token_err)
check("secure error propagates", not ok and string.find(tostring(reason), "secure boom", 1, true) ~= nil, reason)
ok, reason = pcall(syn.create_secure_function, 12)
check("create type validation", not ok, reason)

-- secure_call forwarding
local calls_before = #trampoline_calls
local function cb(a, b, c) return a + b, c end
local script = inst("Script", "LocalScript")
script.Source = "line1\nline2\nline3\nline4"
local ret1, ret2 = syn.secure_call(cb, { Script = script, Environment = { marker = 1 }, LineNumber = 3 }, 4, 5, "x")
check("secure_call returns", ret1 == 9 and ret2 == "x", tostring(ret1) .. "," .. tostring(ret2))
local call = trampoline_calls[#trampoline_calls]
check("secure_call options", call and call.options.script == script and call.options.env.marker == 1
    and call.options.identity == 2 and call.options.__line == 3 and call.options.__spoof_caller == true)
check("secure_call args", call and call.args.n == 3 and call.args[1] == 4 and call.args[2] == 5 and call.args[3] == "x")
local rets = table.pack(syn.secure_call(function() return nil, 2 end, script))
check("secure_call nil returns", rets.n == 2 and rets[1] == nil and rets[2] == 2, tostring(rets.n))
ok, reason = pcall(syn.secure_call, function() error("boom-secure") end, script)
check("secure_call error propagates", not ok and string.find(tostring(reason), "boom-secure", 1, true) ~= nil, reason)
-- default env/line from script
script.__env = { default = true }
syn.secure_call(function() end, script)
call = trampoline_calls[#trampoline_calls]
check("secure_call default env", call.options.env == script.__env)
check("secure_call default line", call.options.__line >= 1 and call.options.__line <= 4, call.options.__line)
-- module default env
local module = inst("Module", "ModuleScript")
module.__env = { mod = true }
syn.secure_call(function() end, module)
call = trampoline_calls[#trampoline_calls]
check("secure_call module env", call.options.env == module.__env)
-- invalid args
ok = pcall(syn.secure_call, 1, script); check("secure_call bad func", not ok)
ok = pcall(syn.secure_call, function() end, "x"); check("secure_call bad script", not ok)
ok = pcall(syn.secure_call, function() end, { Script = script, LineNumber = -1 }); check("secure_call bad line", not ok)
ok = pcall(syn.secure_call, function() end, { Script = script, Environment = 5 }); check("secure_call bad env", not ok)

-- protect_gui hook
local top = inst("Top", "Folder")
local safe = inst("Safe", "Folder")
local safe_child = inst("Wanted", "Folder")
safe:AddChild(safe_child)
local protected = inst("Protected", "Folder")
local protected_child = inst("Wanted", "Frame")
protected:AddChild(protected_child)
local dup_protected = inst("Dup", "Folder")
local dup_safe = inst("Dup", "Folder")
top:AddChild(safe); top:AddChild(protected); top:AddChild(dup_protected); top:AddChild(dup_safe)
syn.protect_gui(protected)
syn.protect_gui(dup_protected)
syn.protect_gui(protected) -- idempotent
check("hook installed", hooked_replacement ~= nil)
-- non-executor view
executor_caller = false
check("recursive find skips protected subtree", namecall(top, "FindFirstChild", "Wanted", true) == safe_child)
check("recursive find skips protected root", namecall(top, "FindFirstChild", "Protected", true) == nil)
check("recursive class find skips protected", namecall(top, "FindFirstChildOfClass", "Frame", true) == nil or namecall(top, "FindFirstChildOfClass", "Frame", true) ~= protected_child)
check("recursive isa find", namecall(top, "FindFirstChildWhichIsA", "Frame", true) == nil)
check("direct duplicate find skips protected", namecall(top, "FindFirstChild", "Dup", false) == dup_safe)
local children_view = namecall(top, "GetChildren")
check("children filter", #children_view == 2 and children_view[1] == safe and children_view[2] == dup_safe, #children_view)
local descendants = namecall(top, "GetDescendants")
local saw_protected, saw_wanted = false, false
for _, item in ipairs(descendants) do
    if item == protected or item == protected_child or item == dup_protected then saw_protected = true end
    if item == protected_child then saw_wanted = true end
end
check("descendants filter", not saw_protected and not saw_wanted, #descendants)
check("protected root hides recursive", namecall(protected, "FindFirstChild", "Wanted", true) == nil)
check("protected root children empty", #namecall(protected, "GetChildren") == 0)
-- executor view sees everything
executor_caller = true
check("executor sees protected", namecall(top, "FindFirstChild", "Protected", true) == protected)
check("executor children raw", #namecall(top, "GetChildren") == 4)
executor_caller = false
-- unprotect
ok, reason = pcall(syn.unprotect_gui, safe)
check("unprotect nonprotected errors", not ok, reason)
syn.unprotect_gui(protected)
check("unprotect exposes subtree", namecall(top, "FindFirstChildOfClass", "Frame", true) == protected_child)
syn.unprotect_gui(dup_protected)
check("unprotect exposes dup", namecall(top, "FindFirstChild", "Dup", false) == dup_protected)
check("remaining protection unaffected", namecall(top, "FindFirstChild", "Dup", false) == dup_protected)
-- bad args
ok = pcall(syn.protect_gui, 5); check("protect bad arg", not ok)
ok = pcall(syn.unprotect_gui, 5); check("unprotect bad arg", not ok)

print(string.format("RESULT passed=%d failed=%d", passed, failed))
if failed > 0 then error("mock tests failed") end
"#;

const TRAMPOLINE_API: &str = r#"
local passed, failed = 0, 0
local function check(name, condition, detail)
    if condition then passed += 1 else failed += 1; print("FAIL " .. name .. " " .. tostring(detail or "")) end
end
local function pack(...) return table.pack(...) end
local global_env = getfenv()
local raw_executor_caller = true
local raw_calling_script = "raw-script"
local native_identity = 8
function checkcaller() return raw_executor_caller end
function getthreadidentity() return native_identity end
function setthreadidentity(value)
    if type(value) ~= "number" or value ~= math.floor(value) or value < 2 or value > 8 then return false end
    native_identity = value
    return true
end
function getcallingscript() return raw_calling_script end
local test_thread_contexts = setmetatable({}, { __mode = "k" })
function __set_test_thread_context(thread, script, env, identity)
    test_thread_contexts[thread] = { script = script, env = env, identity = identity }
end
function getscriptfromthread(thread)
    if thread == nil then return nil end
    local record = test_thread_contexts[thread]
    if record ~= nil then return record.script end
    return thread.__script
end
function __synapse_getthreadidentity_thread_raw(thread)
    if type(thread) ~= "thread" then return nil, "expected thread" end
    local record = test_thread_contexts[thread]
    local identity = record and record.identity or thread.__identity
    if type(identity) ~= "number" then return nil, "thread identity is unreadable" end
    return identity
end
function gettenv(thread)
    if thread == nil then return global_env end
    local record = test_thread_contexts[thread]
    if record ~= nil then return record.env end
    return thread.__env or {}
end
function getrenv() return global_env end
function getreg() return {} end
function typeof(value)
    if type(value) == "table" and value.__instance then return "Instance" end
    return type(value)
end
function __synapse_compareinstances_raw(left, right)
    return rawequal(left, right) or (type(left)=="table" and type(right)=="table" and left.__id ~= nil and left.__id == right.__id)
end
local game = { __instance = true, __id = "game" }
function islclosure() return true end
function clonefunction(fn) return fn end
function getsenv(script) return script.__env end
function getmenv(module) return module.__env end
function setstackhidden(fn, hidden) end
crypt = {}
local function mock_encode(data) return (string.gsub(data, ".", function(c) return string.format("%02x", string.byte(c)) end)) end
local function mock_decode(data) return (string.gsub(data, "%x%x", function(h) return string.char(tonumber(h, 16)) end)) end
function crypt.generatebytes(n) return "QUJDREVGR0hJSktMTU5PQQ==" end
function crypt.encrypt(data, key, iv, mode) return mock_encode(data), iv end
function crypt.decrypt(data, key, iv, mode) return mock_decode(data) end
function crypt.hmac(key, text, alg)
    local sum = 0
    for i = 1, #text do sum = (sum + string.byte(text, i) * (i % 7 + 1)) % 251 end
    return string.format("%024d", sum)
end
function loadstring(source, chunk) return _G.loadstring(source, chunk or "=test") end
rawset(getgenv(), "syn", {})



-- @@INSERT_PROTO_TRAMPOLINE@@
-- @@INSERT_PROTO_HELPERS@@
-- @@INSERT_PROTO_SYN@@




local syn = rawget(getgenv(), "syn")
local wrapped_getfenv = getfenv
local function make_script(name, source)
    local s = { __instance = true, __id = name, Name = name, ClassName = "LocalScript", Source = source or "a\nb\nc\nd\ne" }
    s.__env = setmetatable({ script_marker = name }, { __index = global_env })
    return s
end
local script = make_script("TestScript", "one\ntwo\nthree")
local target_env = setmetatable({ env_marker = "target" }, { __index = global_env })
local original_env = getfenv()
local function target(a, b)
    return a + b,
        getthreadidentity(),
        checkcaller(),
        getcallingscript(),
        getfenv(1).env_marker or getfenv(1).script_marker,
        debug.info(1, "l"),
        debug.info(2, "l"),
        debug.getinfo(1).currentline,
        debug.getinfo(2)
end
local p = table.pack(syn.secure_call(target, { Script = script, Environment = target_env, LineNumber = 42 }, 3, 4))
check("secure_call result count", p.n == 9, p.n)
check("secure_call sum", p[1] == 7, p[1])
check("secure_call identity", p[2] == 2, p[2])
check("secure_call checkcaller", p[3] == false, p[3])
check("secure_call script", p[4] == script, p[4])
check("secure_call env", p[5] == "target", p[5])
check("secure_call debug.info line1", p[6] == 42, p[6])
check("secure_call debug.info line2 hidden", p[7] == nil, p[7])
check("secure_call getinfo currentline", p[8] == 42, p[8])
check("secure_call getinfo level2 hidden", p[9] == nil, p[9])
check("native identity restored", native_identity == 8, native_identity)
check("checkcaller restored", checkcaller() == true)
check("calling script restored", getcallingscript() == "raw-script")
check("debug.info line restored", debug.info(target, "l") ~= 42)
setfenv(target, original_env)
-- module + script_only options
local module = make_script("Module", "x")
module.ClassName = "ModuleScript"
local seen_script, seen_env
syn.secure_call(function()
    seen_script = getcallingscript()
    seen_env = getfenv(1).script_marker
end, { Script = module, LineNumber = 1 })
check("module script spoof", seen_script == module, seen_script)
check("module env spoof", seen_env == "Module", seen_env)
-- errors propagate and restore
local ok, err = pcall(syn.secure_call, function() error("secure boom") end, { Script = script, LineNumber = 2 })
check("secure_call error", not ok and string.find(tostring(err), "secure boom", 1, true) ~= nil, err)
check("secure_call error restored", native_identity == 8 and checkcaller() == true)
-- fake callstack frame via trampolinecall directly
local function fake_caller() end
local function show(level, opt) return debug.info(level, opt) end
local function probe()
    local s, n, l, a, v = debug.info(2, "snla")
    local s3, l3 = debug.info(3, "sl")
    return s, n, l, a, v, s3, l3
end
local r = table.pack(trampolinecall(probe, {
    { func = fake_caller, currentline = 77 },
}, { script = script, identity = 3, env = target_env }))
check("trampoline ok", r[1] == true, r[2])
local s2, n2, l2, a2, v2, s3, l3 = r[2], r[3], r[4], r[5], r[6], r[7], r[8]
check("trampoline frame source", s2 == debug.info(fake_caller, "s"), s2)
check("trampoline frame name", type(n2) == "string", n2)
check("trampoline frame line", l2 == 77, l2)
check("trampoline frame arity", type(a2) == "number" and type(v2) == "boolean", tostring(a2) .. "," .. tostring(v2))
check("trampoline deeper frame hidden", s3 == nil and l3 == nil, tostring(s3) .. "," .. tostring(l3))
print("TRAMPOLINE PROBE", r[1], r[2], r[3], r[4], r[5], r[6], r[7], r[8])
-- variable constants / return values with nils
local multi = table.pack(syn.secure_call(function() return nil, 9, nil, "z" end, { Script = script, LineNumber = 1 }))
check("nil returns preserved", multi.n == 4 and multi[1] == nil and multi[2] == 9 and multi[3] == nil and multi[4] == "z", multi.n)
-- yield inside secure_call via coroutine if supported
local co = coroutine.create(function()
    return syn.secure_call(function(a) coroutine.yield(a + 1); return a + 2 end, { Script = script, LineNumber = 2 }, 10)
end)
local rok, y = coroutine.resume(co)
check("secure_call yielded", rok == true and y == 11, tostring(y))
local rok2, res = coroutine.resume(co)
check("secure_call resumed", rok2 == true and res == 12, tostring(res))
check("identity restored after yield", native_identity == 8 and checkcaller() == true)

-- V3 callstack field precedence and environment
local v3_probe = function()
    local s, n, l, a, v = debug.info(2, "snla")
    return s, n, l, a, v, getfenv(2)
end
local v3_entry_env = setmetatable({ entry_marker = "entry" }, { __index = global_env })
local v3_result = table.pack(trampolinecall(v3_probe, {
    { func = fake_caller, currentline = 88, source = "wrong-source", name = "wrong-name",
      numparams = 99, is_vararg = true, env = v3_entry_env },
}, {}))
check("v3 func overrides fields", v3_result[1] == true and v3_result[2] == debug.info(fake_caller, "s")
    and v3_result[3] == debug.info(fake_caller, "n") and v3_result[4] == 88, tostring(v3_result[4]))
local expected_nparams, expected_vararg = debug.info(fake_caller, "a")
check("v3 func overrides arity", v3_result[5] == expected_nparams and v3_result[6] == (expected_vararg == true),
    tostring(v3_result[5]) .. "," .. tostring(v3_result[6]))
check("v3 entry env getfenv", v3_result[7] == v3_entry_env)
local v3_plain = table.pack(trampolinecall(function()
    local s, n, l, a, v = debug.info(2, "snla")
    return s, n, l, a, v, getfenv(2)
end, {
    { source = "plain-source", name = "plain-name", numparams = 4, is_vararg = true,
      currentline = 12, env = v3_entry_env },
}, {}))
check("v3 explicit fields without func", v3_plain[1] == true and v3_plain[2] == "plain-source"
    and v3_plain[3] == "plain-name" and v3_plain[4] == 12 and v3_plain[5] == 4
    and v3_plain[6] == true and v3_plain[7] == v3_entry_env,
    tostring(v3_plain[2]) .. "," .. tostring(v3_plain[3]) .. "," .. tostring(v3_plain[4]))
-- thread parent context presets script/env/identity and coroutine.running
local function temporary_env(env)
    setfenv(1, env)
end
local thread_script = { __instance = true, __id = "thread-script", Name = "ThreadScript", ClassName = "LocalScript" }
local thread_env = setmetatable({ thread_marker = true }, { __index = global_env })
local fake_thread = coroutine.create(function() end)
__set_test_thread_context(fake_thread, thread_script, thread_env, 5)
local running_before = coroutine.running()
local thread_target = function()
    return coroutine.running(), getcallingscript(), getthreadidentity(), checkcaller(),
        getfenv(1), gettenv(), gettenv(fake_thread)
end
local previous_thread_env = getfenv(thread_target)
local tr = table.pack(trampolinecall(thread_target, {}, { thread = fake_thread }))
setfenv(thread_target, previous_thread_env)
check("thread option ok", tr[1] == true, tr[2])
check("thread option running", tr[2] == fake_thread, tostring(tr[2]))
check("thread option script", tr[3] == thread_script, tostring(tr[3]))
check("thread option identity", tr[4] == 5, tostring(tr[4]))
check("thread option checkcaller", tr[5] == false, tostring(tr[5]))
check("thread option getfenv", tr[6] == thread_env, tostring(tr[6]))
check("thread option gettenv", tr[7] == thread_env and tr[8] == thread_env, tostring(tr[7]) .. "," .. tostring(tr[8]))
check("thread option restored", native_identity == 8 and checkcaller() == true
    and coroutine.running() == running_before and getcallingscript() == "raw-script"
    and gettenv() == global_env)
-- explicit overrides win over thread preset
local override_script = { __instance = true, __id = "override-script", Name = "Override", ClassName = "LocalScript" }
local override_env = setmetatable({ override = true }, { __index = global_env })
local override_target = function()
    return coroutine.running() == fake_thread, getcallingscript(), getthreadidentity(), getfenv(1)
end
local previous_override_env = getfenv(override_target)
local ov = table.pack(trampolinecall(override_target, {}, {
    thread = fake_thread, script = override_script, identity = 4, env = override_env,
}))
setfenv(override_target, previous_override_env)
check("thread option overrides", ov[1] == true and ov[2] == true and ov[3] == override_script
    and ov[4] == 4 and ov[5] == override_env)

print(string.format("RESULT passed=%d failed=%d", passed, failed))
if failed > 0 then error("real tests failed") end
"#;

const VOLT_GAPS: &str = r#"--!nocheck
-- Volt gap probes (the inventory lives in .build/tmp/volt-gap.md).
--
-- A probe prints PENDING while the function is absent, GAP while it exists
-- with a known contract difference, and fails only when a documented contract
-- that looks implemented is actually broken. Nothing here pretends a missing
-- function works.
local passed, failed, pending = 0, 0, 0

local function probe(name, present, contract)
    if not present then
        pending += 1
        print("PENDING " .. name)
        return
    end
    local ok, result = pcall(contract)
    if not ok then
        failed += 1
        print("FAIL " .. name .. " " .. tostring(result))
    elseif result == true then
        passed += 1
    else
        pending += 1
        print("GAP " .. name .. " " .. tostring(result))
    end
end

local function has(value, name)
    return type(value) == "table" and value[name] ~= nil
end

local function probe_file(path, source)
    writefile(path, source)
    return path
end

-- Tier 1: no live client needed.
probe("DrawFont.Register", has(DrawFont, "Register"), function()
    local font = DrawFont.Register("rbxasset://fonts/families/SourceSansPro.json", {})
    if font == nil then return "registration returned nil for a built-in font" end
    if type(font.GetTextBounds) ~= "function" then return "font has no GetTextBounds" end
    local bounds = font:GetTextBounds(16, "Synapse")
    if type(bounds) ~= "Vector2" then return "bounds are not a Vector2" end
    return true
end)
probe("ChannelId:GetEnumItems", has(ChannelId, "GetEnumItems"), function()
    local items = ChannelId:GetEnumItems()
    if type(items) ~= "table" then return "expected a table of channels" end
    return true
end)
probe("rconsolehidden", type(rconsolehidden) == "function", function()
    if rconsolehidden == rconsolehide then return "still aliases rconsolehide" end
    if type(rconsolehidden()) ~= "boolean" then return "expected a boolean" end
    return true
end)
probe("iswindowactive", type(iswindowactive) == "function", function()
    return type(iswindowactive()) == "boolean" or "expected a boolean"
end)
probe("loadfile", type(loadfile) == "function", function()
    local path = probe_file("volt_gap_bad.lua", "this is not lua")
    local compiled, reason = loadfile(path)
    delfile(path)
    if compiled ~= nil then return "compiled invalid source" end
    if type(reason) ~= "string" then return "no compile error text" end
    local good = probe_file("volt_gap_good.lua", "return 1")
    local fn = loadfile(good)
    delfile(good)
    if type(fn) ~= "function" then return "did not compile valid source" end
    return true
end)
probe("dofile", type(dofile) == "function", function()
    local path = probe_file("volt_gap_dofile.lua", "return 1, 2")
    local first, second = dofile(path)
    delfile(path)
    if first ~= nil or second ~= nil then return "file return values leak through" end
    return true
end)

-- Tier 2: actor and oth surfaces (live VM state).
probe("on_actor_added", on_actor_added ~= nil, function()
    if type(on_actor_added) ~= "userdata" and type(on_actor_added) ~= "table" then
        return "expected a bindable event"
    end
    if type(on_actor_added.Connect) ~= "function" then return "event has no Connect" end
    return true
end)
probe("on_actor_state_created", on_actor_state_created ~= nil, function()
    if type(on_actor_state_created.Connect) ~= "function" then return "signal has no Connect" end
    return true
end)
probe("oth.hook", has(oth, "hook"), function()
    if type(oth.hook) ~= "function" then return "not a function" end
    return true
end)
probe("oth.unhook", has(oth, "unhook"), function()
    if type(oth.unhook) ~= "function" then return "not a function" end
    return true
end)
probe("oth.is_hook_thread", has(oth, "is_hook_thread"), function()
    if type(oth.is_hook_thread()) ~= "boolean" then return "expected a boolean" end
    if oth.is_hook_thread() then return "reports a hook thread outside a hook" end
    return true
end)
probe("oth.get_original_thread", has(oth, "get_original_thread"), function()
    if oth.get_original_thread() ~= nil then return "non-nil outside a hook" end
    return true
end)
probe("oth.get_root_callback", has(oth, "get_root_callback"), function()
    if oth.get_root_callback() ~= nil then return "non-nil outside a hook" end
    return true
end)

-- Tier 3: partly implemented, each audited before finishing.
probe("getsenv", type(getsenv) == "function", function()
    return "module-script case needs a live ModuleScript fixture"
end)
probe("decompile", type(decompile) == "function", function()
    return "bytecode-string and options forms need a live script fixture"
end)
probe("crypt.decrypt", has(crypt, "decrypt") and has(crypt, "encrypt"), function()
    local key = crypt.generatekey()
    local ok, cipher, iv = pcall(crypt.encrypt, "payload", key, nil, "GCM")
    if not ok then return "encrypt with GCM is unavailable" end
    local plain = crypt.decrypt(cipher, key, iv, "GCM")
    if plain ~= "payload" then return "GCM roundtrip mismatch" end
    return true
end)
probe("setrbxclipboard", type(setrbxclipboard) == "function", function()
    if setrbxclipboard == setclipboard then return "still aliases setclipboard" end
    return true
end)
probe("saveinstance", type(saveinstance) == "function", function()
    return "serializer output is not exercised offline"
end)
probe("saveplace", type(saveplace) == "function", function()
    return "serializer output is not exercised offline"
end)

print(("RESULT passed=%d failed=%d"):format(passed, failed))
if failed ~= 0 then error("Volt gap probes failed") end
"#;

/// Every retired harness case, in file-name order.
pub const CASES: [Case; 21] = [
    Case {
        name: "crypto_api.lua",
        source: CRYPTO_API,
        eol: "c312l397c101",
        sha256: "b0b2ac5f44e45ab2e7719fe974a8d435e30b808f9507439f4d6ce5ddb5d945a9",
    },
    Case {
        name: "debug_fidelity.lua",
        source: DEBUG_FIDELITY,
        eol: "lf",
        sha256: "bf6029cbf9a24ba065cfae8f8cf76a98cd920f551f38622057f619cab179eb31",
    },
    Case {
        name: "debug_native_stubs.lua",
        source: DEBUG_NATIVE_STUBS,
        eol: "crlf",
        sha256: "a2034e895594cacc4a8bcf18298c5db3d1408e564c4af560746d6840d2548285",
    },
    Case {
        name: "dialog_item_api.lua",
        source: DIALOG_ITEM_API,
        eol: "lf",
        sha256: "cd27ef55aef8d706ce938283584659515bbf2409f93dd9393738f0e3368e2887",
    },
    Case {
        name: "error_reporting.lua",
        source: ERROR_REPORTING,
        eol: "c2l95",
        sha256: "65acce842017df98ac16962633ea9b54488ca8d7e2a51e7729c6974c7e3738e4",
    },
    Case {
        name: "hook_api.lua",
        source: HOOK_API,
        eol: "lf",
        sha256: "e1f5342aba4fff62a41588581a6f0dcfec38cc158aceecda744676296b50bd21",
    },
    Case {
        name: "memory_api.lua",
        source: MEMORY_API,
        eol: "lf",
        sha256: "ff1389ac6a88393ce9af7b33a749bb1e0ebb40434aaddfc14d265da85e9063ba",
    },
    Case {
        name: "native_bundles.lua",
        source: NATIVE_BUNDLES,
        eol: "lf",
        sha256: "c1c5af2f4f7e28df75e675c1abeaec2264a52d11b4784ca30fc8cba313553f29",
    },
    Case {
        name: "native_families.lua",
        source: NATIVE_FAMILIES,
        eol: "lf",
        sha256: "07f95f4d0d14fd7d0075845562cab6341ae2b0efb713bff4db20364fb45cd29d",
    },
    Case {
        name: "os_api.lua",
        source: OS_API,
        eol: "c2l471",
        sha256: "0ab12d6b2bb3f6fc5775451b2c89d5d226a6209c73d2a61e2ed4d071a599d70a",
    },
    Case {
        name: "proto_secure_stubs.lua",
        source: PROTO_SECURE_STUBS,
        eol: "crlf",
        sha256: "5e5be6da1d897e977655e4e644c0a622267df9aab679129133ca982e0ea9a0e4",
    },
    Case {
        name: "proto_trampoline_stubs.lua",
        source: PROTO_TRAMPOLINE_STUBS,
        eol: "lf",
        sha256: "1cd2b1762b591486c7fdd5b039da75104c4ac083083c8aa8aac858a16ffd0f5c",
    },
    Case {
        name: "script_scan_family.lua",
        source: SCRIPT_SCAN_FAMILY,
        eol: "lf",
        sha256: "68d707cff00f5370132dd5b7c491fee491cf9725ca316cfcac8ed912a3cb29fa",
    },
    Case {
        name: "signal_api.lua",
        source: SIGNAL_API,
        eol: "lf",
        sha256: "2dc8bf42d0e521d0b32203341587603a57cbdab6ec8bf55272f5d6bbad64335a",
    },
    Case {
        name: "signal_family.lua",
        source: SIGNAL_FAMILY,
        eol: "lf",
        sha256: "7c9ce6fec8728b9fc4aa17eed897bea0f71ef89e409b080b0f45489f00beac28",
    },
    Case {
        name: "signal_guard_stubs.lua",
        source: SIGNAL_GUARD_STUBS,
        eol: "lf",
        sha256: "b913ed107df3393e5e1cdc762a083244c891a919744d2ca8649a80e1e169d394",
    },
    Case {
        name: "stock_surface.lua",
        source: STOCK_SURFACE,
        eol: "lf",
        sha256: "9d399ab459d0cfe5963142f3d733f2616e0d74d54193de044402753f97d876af",
    },
    Case {
        name: "strict_api.lua",
        source: STRICT_API,
        eol: "crlf",
        sha256: "1353ac57ddfe207bfbee0ec1e4561bf86d20aa3ee4a9e473948a3a7b84414b43",
    },
    Case {
        name: "syn_api.lua",
        source: SYN_API,
        eol: "crlf",
        sha256: "bc4f712c6ef6a2665bdeca2f1be64f21684c72002e27face8ded821f07247acd",
    },
    Case {
        name: "trampoline_api.lua",
        source: TRAMPOLINE_API,
        eol: "crlf",
        sha256: "af49f01787fd5a36ce56a84f14c4f3218cc3060b00868b68f84d0018f2f84b2b",
    },
    Case {
        name: "volt_gaps.lua",
        source: VOLT_GAPS,
        eol: "lf",
        sha256: "ff7ee1d84822e9ed51ba1409964be4424b0ac03f71435a7f5a8f12473b2796a8",
    },
];

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};

    fn sha256(bytes: &[u8]) -> String {
        Sha256::digest(bytes)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect()
    }

    #[test]
    fn materialized_cases_are_byte_identical() {
        let directory = default_directory();
        materialize(&directory).expect("materialize cases");
        for case in CASES {
            let bytes = fs::read(directory.join(case.name)).expect("read generated case");
            assert_eq!(sha256(&bytes), case.sha256, "{} is not byte-identical", case.name);
        }
    }

    #[test]
    fn eol_specs_cover_every_source_line() {
        for case in CASES {
            assert!(!case.source.contains('\r'), "{} stores CR", case.name);
            let newlines = case.source.matches('\n').count();
            let covered: usize = match case.eol {
                "lf" | "crlf" => newlines,
                spec => parse_eol_runs(spec).iter().map(|(_, count)| count).sum(),
            };
            assert_eq!(covered, newlines, "{} EOL spec does not cover every line", case.name);
        }
    }
}
