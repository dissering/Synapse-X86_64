                                                       

use std::arch::asm;
use std::ffi::{c_char, c_void, CString};
use std::ptr::{null, null_mut};
use std::sync::OnceLock;
use sha2::{Sha224, Sha256};
use sha3::{Digest, Sha3_224, Sha3_256, Sha3_384, Sha3_512};

use guest::layout::{LS_BASE, LS_TOP, TAG_NIL, TAG_NUMBER, TAG_STRING, TSTRING_DATA, TSTRING_LEN, TVALUE_STRIDE};
use guest::memory::{read_ptr, read_u32, read_window, write_ptr, write_raw};

const PUSH_CCLOSURE_RVA: usize = 0x236_554f;
const SET_FIELD_RVA: usize = 0x236_4694;
const PUSH_LSTRING_RVA: usize = 0x236_4f3d;
const LUA_GLOBALSINDEX: i32 = -10002;
const MAX_INPUT: usize = 4 * 1024 * 1024;
const BCRYPT_USE_SYSTEM_PREFERRED_RNG: u32 = 2;
const BCRYPT_BLOCK_PADDING: u32 = 1;
const BCRYPT_PAD_PKCS1: u32 = 2;
const MAX_RSA_BLOB: usize = 64 * 1024;
const RSA_KEY_BITS: u32 = 2048;
const MAX_RSA_DATA: usize = 1024;
const MAX_PBKDF2_ITERATIONS: u32 = 2_000_000;
const MAX_PBKDF2_OUTPUT: usize = 1024;
const MAX_HASH_KEY: usize = 64;


#[link(name = "bcrypt")]
unsafe extern "system" {
    fn BCryptGenRandom(algorithm: usize, output: *mut u8, length: u32, flags: u32) -> i32;
    fn BCryptOpenAlgorithmProvider(out: *mut usize, algorithm: *const u16, implementation: *const u16, flags: u32) -> i32;
    fn BCryptCloseAlgorithmProvider(algorithm: usize, flags: u32) -> i32;
    fn BCryptGetProperty(object: usize, name: *const u16, output: *mut u8, length: u32, result: *mut u32, flags: u32) -> i32;
    fn BCryptSetProperty(object: usize, name: *const u16, input: *const u8, length: u32, flags: u32) -> i32;
    fn BCryptCreateHash(algorithm: usize, out: *mut usize, object: *mut u8, object_len: u32, secret: *const u8, secret_len: u32, flags: u32) -> i32;
    fn BCryptHashData(hash: usize, input: *const u8, length: u32, flags: u32) -> i32;
    fn BCryptFinishHash(hash: usize, output: *mut u8, length: u32, flags: u32) -> i32;
    fn BCryptDestroyHash(hash: usize) -> i32;
    fn BCryptGenerateSymmetricKey(algorithm: usize, out: *mut usize, object: *mut u8, object_len: u32, secret: *const u8, secret_len: u32, flags: u32) -> i32;
    fn BCryptDestroyKey(key: usize) -> i32;
    fn BCryptEncrypt(key: usize, input: *const u8, length: u32, padding_info: *const c_void, iv: *mut u8, iv_len: u32, output: *mut u8, output_len: u32, result: *mut u32, flags: u32) -> i32;
    fn BCryptDecrypt(key: usize, input: *const u8, length: u32, padding_info: *const c_void, iv: *mut u8, iv_len: u32, output: *mut u8, output_len: u32, result: *mut u32, flags: u32) -> i32;
    fn BCryptGenerateKeyPair(algorithm: usize, key: *mut usize, length: u32, flags: u32) -> i32;
    fn BCryptFinalizeKeyPair(key: usize, flags: u32) -> i32;
    fn BCryptExportKey(key: usize, export_key: usize, blob_type: *const u16, output: *mut u8, output_len: u32, written: *mut u32, flags: u32) -> i32;
    fn BCryptImportKeyPair(algorithm: usize, import_key: usize, blob_type: *const u16, out: *mut usize, input: *const u8, input_len: u32, flags: u32) -> i32;
    fn BCryptSignHash(key: usize, padding_info: *const c_void, input: *const u8, input_len: u32, output: *mut u8, output_len: u32, written: *mut u32, flags: u32) -> i32;
    fn BCryptVerifySignature(key: usize, padding_info: *const c_void, hash: *const u8, hash_len: u32, signature: *const u8, signature_len: u32, flags: u32) -> i32;
}

fn wide(value: &str) -> Vec<u16> { value.encode_utf16().chain(std::iter::once(0)).collect() }
fn ok(status: i32) -> Result<(), String> {
    if status >= 0 { Ok(()) } else { Err(format!("Windows CNG error {status:#x}")) }
}

struct Algorithm(usize);
impl Algorithm {
    fn open(name: &str) -> Result<Self, String> {
        let mut handle = 0;
        ok(unsafe { BCryptOpenAlgorithmProvider(&mut handle, wide(name).as_ptr(), null(), 0) })?;
        Ok(Self(handle))
    }
    fn property_u32(&self, name: &str) -> Result<u32, String> {
        let mut value = 0u32;
        let mut written = 0u32;
        ok(unsafe { BCryptGetProperty(self.0, wide(name).as_ptr(), &mut value as *mut u32 as *mut u8, 4, &mut written, 0) })?;
        if written != 4 { return Err("invalid CNG property length".into()); }
        Ok(value)
    }
}
impl Drop for Algorithm { fn drop(&mut self) { unsafe { BCryptCloseAlgorithmProvider(self.0, 0); } } }

fn random_bytes(size: usize) -> Result<Vec<u8>, String> {
    if size > MAX_INPUT { return Err("requested byte count is too large".into()); }
    let mut output = vec![0u8; size];
    ok(unsafe { BCryptGenRandom(0, output.as_mut_ptr(), size as u32, BCRYPT_USE_SYSTEM_PREFERRED_RNG) })?;
    Ok(output)
}

fn hex_encode(bytes: &[u8]) -> String {
    let mut output = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        use std::fmt::Write as _;
        let _ = write!(&mut output, "{byte:02x}");
    }
    output
}

pub(crate) fn hash_raw(data: &[u8], name: &str) -> Result<Vec<u8>, String> {
    let normalized = name.to_ascii_lowercase().replace('_', "-");
    let rust_hash = match normalized.as_str() {
        "sha224" => Some(Sha224::digest(data).to_vec()),
        "sha3-224" => Some(Sha3_224::digest(data).to_vec()),
        "sha3-256" => Some(Sha3_256::digest(data).to_vec()),
        "sha3-384" => Some(Sha3_384::digest(data).to_vec()),
        "sha3-512" => Some(Sha3_512::digest(data).to_vec()),
        "blake2b" | "blake2b-512" => Some(blake2b(data, &[], 64)?),
        "blake2b-256" => Some(blake2b(data, &[], 32)?),
        "blake2s" | "blake2s-256" => Some(blake2s(data, &[], 32)?),
        _ => None,
    };
    if let Some(bytes) = rust_hash {
        return Ok(bytes);
    }
    let canonical = match normalized.as_str() {
        "sha1" => "SHA1", "sha256" => "SHA256", "sha384" => "SHA384",
        "sha512" => "SHA512", "md5" => "MD5",
        _ => return Err("unsupported hash algorithm".into()),
    };
    let algorithm = Algorithm::open(canonical)?;
    let mut object = vec![0u8; algorithm.property_u32("ObjectLength")? as usize];
    let mut output = vec![0u8; algorithm.property_u32("HashDigestLength")? as usize];
    let mut handle = 0;
    ok(unsafe { BCryptCreateHash(algorithm.0, &mut handle, object.as_mut_ptr(), object.len() as u32, null(), 0, 0) })?;
    let result = (|| {
        ok(unsafe { BCryptHashData(handle, data.as_ptr(), data.len() as u32, 0) })?;
        ok(unsafe { BCryptFinishHash(handle, output.as_mut_ptr(), output.len() as u32, 0) })?;
        Ok::<_, String>(())
    })();
    unsafe { BCryptDestroyHash(handle); }
    result?;
    Ok(output)
}

pub(crate) fn hash_bytes(data: &[u8], name: &str) -> Result<String, String> {
    hash_raw(data, name).map(|digest| hex_encode(&digest))
}

// HMAC block sizes follow the underlying hash's internal block. Unknown
// algorithms keep the historical 64-byte default so behaviour matches the
// Lua implementation this replaced.
const HMAC_BLOCK_SIZES: &[(&str, usize)] = &[
    ("md5", 64), ("sha1", 64), ("sha224", 64), ("sha256", 64),
    ("sha384", 128), ("sha512", 128),
    ("sha3-224", 144), ("sha3-256", 136), ("sha3-384", 104), ("sha3-512", 72),
];

fn hmac_block_size(algorithm: &str) -> usize {
    HMAC_BLOCK_SIZES.iter()
        .find(|(name, _)| *name == algorithm)
        .map_or(64, |(_, size)| *size)
}

pub(crate) fn hmac_raw(key: &[u8], data: &[u8], algorithm: &str) -> Result<Vec<u8>, String> {
    if key.len() > MAX_INPUT || data.len() > MAX_INPUT {
        return Err("hmac input is too large".into());
    }
    let name = algorithm.to_ascii_lowercase().replace('_', "-");
    let block = hmac_block_size(&name);
    let mut padded_key = vec![0u8; block];
    if key.len() > block {
        let digest = hash_raw(key, &name)?;
        if digest.len() > block {
            return Err("hmac key digest is longer than the block".into());
        }
        padded_key[..digest.len()].copy_from_slice(&digest);
    } else {
        padded_key[..key.len()].copy_from_slice(key);
    }
    let mut inner = Vec::with_capacity(block + data.len());
    inner.extend(padded_key.iter().map(|byte| byte ^ 0x36));
    inner.extend_from_slice(data);
    let inner = hash_raw(&inner, &name)?;
    let mut outer = Vec::with_capacity(block + inner.len());
    outer.extend(padded_key.iter().map(|byte| byte ^ 0x5c));
    outer.extend_from_slice(&inner);
    hash_raw(&outer, &name)
}

fn hex_digit(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

pub(crate) fn hex_decode(text: &[u8]) -> Result<Vec<u8>, String> {
    if text.len() % 2 != 0 {
        return Err("invalid hexadecimal input".into());
    }
    let mut output = Vec::with_capacity(text.len() / 2);
    for pair in text.chunks_exact(2) {
        let high = hex_digit(pair[0]).ok_or("invalid hexadecimal input")?;
        let low = hex_digit(pair[1]).ok_or("invalid hexadecimal input")?;
        output.push(high << 4 | low);
    }
    Ok(output)
}

pub(crate) fn url_encode(data: &[u8]) -> Vec<u8> {
    const DIGITS: &[u8; 16] = b"0123456789ABCDEF";
    let mut output = Vec::with_capacity(data.len());
    for &byte in data {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            output.push(byte);
        } else {
            output.push(b'%');
            output.push(DIGITS[usize::from(byte >> 4)]);
            output.push(DIGITS[usize::from(byte & 0x0f)]);
        }
    }
    output
}

// Malformed escapes are left verbatim, matching string.gsub on "%%(%x%x)".
pub(crate) fn url_decode(data: &[u8]) -> Vec<u8> {
    let mut output = Vec::with_capacity(data.len());
    let mut index = 0;
    while index < data.len() {
        if data[index] == b'%' && index + 2 < data.len() {
            if let (Some(high), Some(low)) = (hex_digit(data[index + 1]), hex_digit(data[index + 2])) {
                output.push(high << 4 | low);
                index += 3;
                continue;
            }
        }
        output.push(data[index]);
        index += 1;
    }
    output
}

pub(crate) fn constant_time_equal(left: &[u8], right: &[u8]) -> bool {
    if left.len() != right.len() {
        return false;
    }
    let mut difference = 0u8;
    for (first, second) in left.iter().zip(right) {
        difference |= first ^ second;
    }
    difference == 0
}

fn key32(value: &[u8]) -> Result<[u8; 32], String> {
    if value.len() == 32 {
        return value.try_into().map_err(|_| "invalid key length".to_string());
    }
    hash_raw(value, "sha256")?.try_into().map_err(|_| "invalid key digest".to_string())
}

fn v3_mac_input(nonce: &[u8], ciphertext: &[u8], additional: &[u8]) -> Vec<u8> {
    let mut input = Vec::with_capacity(nonce.len() + ciphertext.len() + additional.len() + 24);
    input.extend_from_slice(nonce);
    input.extend_from_slice(ciphertext);
    input.extend_from_slice(additional.len().to_string().as_bytes());
    input.push(b':');
    input.extend_from_slice(additional);
    input
}

pub(crate) fn v3_encrypt(data: &[u8], key: &[u8], additional: &[u8]) -> Result<Vec<u8>, String> {
    let raw_key = key32(key)?;
    let nonce = random_bytes(16)?;
    let ciphertext = aes_ctr(data, &raw_key, &nonce)?;
    let tag = hmac_raw(&raw_key, &v3_mac_input(&nonce, &ciphertext, additional), "sha256")?;
    let mut output = Vec::with_capacity(nonce.len() + tag.len() + ciphertext.len());
    output.extend_from_slice(&nonce);
    output.extend_from_slice(&tag);
    output.extend_from_slice(&ciphertext);
    Ok(output)
}

pub(crate) fn v3_decrypt(ciphertext: &[u8], key: &[u8], additional: &[u8]) -> Result<Vec<u8>, String> {
    if ciphertext.len() < 48 {
        return Err("syn.crypt.decrypt failed: ciphertext is invalid or modified".into());
    }
    let raw_key = key32(key)?;
    let (nonce, rest) = ciphertext.split_at(16);
    let (tag, data) = rest.split_at(32);
    let expected = hmac_raw(&raw_key, &v3_mac_input(nonce, data, additional), "sha256")?;
    if !constant_time_equal(&expected, tag) {
        return Err("syn.crypt.decrypt failed: authentication failed".into());
    }
    aes_ctr(data, &raw_key, nonce)
}

fn user_signature_key() -> Result<Vec<u8>, String> {
    blake2b(b"synapse-x-user-sign-v3", b"", 32)
}

pub(crate) fn user_sign(data: &[u8]) -> Result<Vec<u8>, String> {
    hmac_raw(&user_signature_key()?, data, "sha256")
}

pub(crate) fn user_verify(data: &[u8], signature: &[u8]) -> Result<bool, String> {
    Ok(constant_time_equal(&user_sign(data)?, signature))
}

const SEAL_PUBLIC_PREFIX: &[u8] = b"SYNSL-PUB1:";
const SEAL_SECRET_PREFIX: &[u8] = b"SYNSL-SEC1:";
const SIGN_PUBLIC_PREFIX: &[u8] = b"SYNSG-PUB1:";
const SIGN_SECRET_PREFIX: &[u8] = b"SYNSG-SEC1:";
const MAX_DERIVE_LENGTH: usize = 1024;

fn encode_length(value: usize) -> [u8; 2] {
    [(value % 256) as u8, ((value / 256) % 256) as u8]
}

fn decode_length(value: &[u8]) -> Option<usize> {
    Some(u16::from_le_bytes([*value.first()?, *value.get(1)?]) as usize)
}

pub(crate) fn derive_expand(master: &[u8], message: &[u8], length: usize) -> Result<Vec<u8>, String> {
    if !(1..=MAX_DERIVE_LENGTH).contains(&length) {
        return Err("derive length must be an integer from 1 to 1024".into());
    }
    if master.len() > MAX_INPUT || message.len() > MAX_INPUT {
        return Err("derive input is too large".into());
    }
    let raw_master = Sha256::digest(master);
    let mut output = Vec::with_capacity(length);
    let mut counter = 0u64;
    while output.len() < length {
        let size = 64.min(length - output.len());
        let mut input = Vec::with_capacity(8 + message.len());
        input.extend_from_slice(&counter.to_be_bytes());
        input.extend_from_slice(message);
        output.extend_from_slice(&blake2b(&input, &raw_master, size)?);
        counter += 1;
    }
    Ok(output)
}

const CUSTOM_CIPHERS: &[&str] = &[
    "aes-cbc", "aes-cfb", "aes-ctr", "aes-ofb", "aes-gcm", "aes-eax",
    "bf-cbc", "blowfish-cbc", "bf-cfb", "blowfish-cfb", "bf-ofb", "blowfish-ofb",
];

fn custom_cipher(name: &str) -> Result<String, String> {
    let normalized = name.to_ascii_lowercase().replace('_', "-");
    if !CUSTOM_CIPHERS.contains(&normalized.as_str()) {
        return Err(format!("unsupported encryption cipher: {normalized}"));
    }
    Ok(normalized)
}

fn iv16(value: &[u8]) -> Vec<u8> {
    let mut iv = value[..value.len().min(16)].to_vec();
    iv.resize(16, 0);
    iv
}

fn custom_tag_input(normalized: &str, iv: &[u8], ciphertext: &[u8]) -> Vec<u8> {
    let mut input = Vec::with_capacity(normalized.len() + 1 + iv.len() + ciphertext.len());
    input.extend_from_slice(normalized.as_bytes());
    input.push(0);
    input.extend_from_slice(iv);
    input.extend_from_slice(ciphertext);
    input
}

pub(crate) fn custom_encrypt(cipher: &str, data: &[u8], key: &[u8], iv: &[u8]) -> Result<Vec<u8>, String> {
    let normalized = custom_cipher(cipher)?;
    let raw_key = key32(key)?;
    let raw_iv = iv16(iv);
    let ciphertext = if normalized == "aes-cbc" {
        aes_cbc(data, &raw_key, &raw_iv, true)?
    } else {
        aes_ctr(data, &raw_key, &raw_iv)?
    };
    let tag = hmac_raw(&raw_key, &custom_tag_input(&normalized, &raw_iv, &ciphertext), "sha256")?;
    let mut output = ciphertext;
    output.extend_from_slice(&tag);
    Ok(output)
}

pub(crate) fn custom_decrypt(cipher: &str, data: &[u8], key: &[u8], iv: &[u8]) -> Result<Vec<u8>, String> {
    let normalized = custom_cipher(cipher)?;
    let raw_key = key32(key)?;
    let raw_iv = iv16(iv);
    if data.len() < 32 {
        return Err("custom.decrypt failed: ciphertext is invalid".into());
    }
    let (ciphertext, tag) = data.split_at(data.len() - 32);
    let expected = hmac_raw(&raw_key, &custom_tag_input(&normalized, &raw_iv, ciphertext), "sha256")?;
    if !constant_time_equal(&expected, tag) {
        return Err("custom.decrypt failed: authentication failed".into());
    }
    if normalized == "aes-cbc" {
        aes_cbc(ciphertext, &raw_key, &raw_iv, false)
    } else {
        aes_ctr(ciphertext, &raw_key, &raw_iv)
    }
}

pub(crate) fn seal_encrypt(data: &[u8], public_key: &[u8]) -> Result<Vec<u8>, String> {
    if !public_key.starts_with(SEAL_PUBLIC_PREFIX) {
        return v3_encrypt(data, public_key, b"seal");
    }
    let blob = &public_key[SEAL_PUBLIC_PREFIX.len()..];
    let data_key = random_bytes(32)?;
    let encrypted_key = rsa_encrypt(blob, &data_key)?;
    if encrypted_key.len() > u16::MAX as usize {
        return Err("seal key is too large".into());
    }
    let nonce = random_bytes(16)?;
    let ciphertext = aes_ctr(data, &data_key, &nonce)?;
    let mut mac_input = nonce.clone();
    mac_input.extend_from_slice(&ciphertext);
    let tag = hmac_raw(&data_key, &mac_input, "sha256")?;
    let mut output = Vec::with_capacity(2 + encrypted_key.len() + nonce.len() + tag.len() + ciphertext.len());
    output.extend_from_slice(&encode_length(encrypted_key.len()));
    output.extend_from_slice(&encrypted_key);
    output.extend_from_slice(&nonce);
    output.extend_from_slice(&tag);
    output.extend_from_slice(&ciphertext);
    Ok(output)
}

pub(crate) fn seal_decrypt(data: &[u8], public_key: &[u8], secret_key: &[u8]) -> Result<Vec<u8>, String> {
    if secret_key.starts_with(SEAL_SECRET_PREFIX) {
        if !public_key.starts_with(SEAL_PUBLIC_PREFIX) {
            return Err("invalid seal public key".into());
        }
        if data.len() < 54 {
            return Err("seal.decrypt failed: ciphertext is invalid".into());
        }
        let key_length = decode_length(data).ok_or("seal.decrypt failed: ciphertext is invalid")?;
        if key_length == 0 || data.len() < 2 + key_length + 48 {
            return Err("seal.decrypt failed: ciphertext is invalid".into());
        }
        let encrypted_key = &data[2..2 + key_length];
        let offset = 2 + key_length;
        let nonce = &data[offset..offset + 16];
        let tag = &data[offset + 16..offset + 48];
        let ciphertext = &data[offset + 48..];
        let data_key = rsa_decrypt(&secret_key[SEAL_SECRET_PREFIX.len()..], encrypted_key)?;
        let mut mac_input = nonce.to_vec();
        mac_input.extend_from_slice(ciphertext);
        let expected = hmac_raw(&data_key, &mac_input, "sha256")?;
        if !constant_time_equal(&expected, tag) {
            return Err("seal.decrypt failed: authentication failed".into());
        }
        return aes_ctr(ciphertext, &data_key, nonce);
    }
    if public_key != secret_key {
        return Err("seal.decrypt failed: invalid derived keypair".into());
    }
    v3_decrypt(data, secret_key, b"seal")
        .map_err(|_| "seal.decrypt failed: authentication failed".to_string())
}

pub(crate) fn sign_detached_create(data: &[u8], secret_key: &[u8]) -> Result<Vec<u8>, String> {
    if secret_key.starts_with(SIGN_SECRET_PREFIX) {
        return rsa_sign(&secret_key[SIGN_SECRET_PREFIX.len()..], data);
    }
    hmac_raw(secret_key, data, "sha256")
}

pub(crate) fn sign_detached_verify(data: &[u8], signature: &[u8], public_key: &[u8]) -> bool {
    if public_key.starts_with(SIGN_PUBLIC_PREFIX) {
        return rsa_verify(&public_key[SIGN_PUBLIC_PREFIX.len()..], data, signature)
            .unwrap_or(false);
    }
    match hmac_raw(public_key, data, "sha256") {
        Ok(expected) => constant_time_equal(&expected, signature),
        Err(_) => false,
    }
}

pub(crate) fn sign_create(data: &[u8], secret_key: &[u8]) -> Result<Vec<u8>, String> {
    let signature = sign_detached_create(data, secret_key)?;
    if signature.len() > u16::MAX as usize {
        return Err("signature is too large".into());
    }
    let mut output = Vec::with_capacity(2 + signature.len() + data.len());
    output.extend_from_slice(&encode_length(signature.len()));
    output.extend_from_slice(&signature);
    output.extend_from_slice(data);
    Ok(output)
}

pub(crate) fn sign_open(data: &[u8], public_key: &[u8]) -> Result<Vec<u8>, String> {
    if data.len() < 2 {
        return Err("sign.open failed: signed data is invalid".into());
    }
    let signature_length = decode_length(data).unwrap_or(0);
    if signature_length == 0 || data.len() < 2 + signature_length {
        return Err("sign.open failed: signed data is invalid".into());
    }
    let signature = &data[2..2 + signature_length];
    let message = &data[2 + signature_length..];
    if !sign_detached_verify(message, signature, public_key) {
        return Err("sign.open failed: signature verification failed".into());
    }
    Ok(message.to_vec())
}

fn user_key(mode: u8, extra: Option<&[u8]>, hwid: &[u8]) -> Result<Vec<u8>, String> {
    let mut base = Vec::new();
    base.extend_from_slice(b"synapse-x-user-v3:");
    base.extend_from_slice(mode.to_string().as_bytes());
    base.push(b':');
    base.extend_from_slice(hwid);
    if let Some(extra) = extra {
        base.push(0);
        base.extend_from_slice(extra);
    }
    blake2b(&base, b"", 32)
}

pub(crate) fn user_encrypt(data: &[u8], mode: u8, extra: Option<&[u8]>, hwid: &[u8]) -> Result<Vec<u8>, String> {
    let envelope = v3_encrypt(data, &user_key(mode, extra, hwid)?, format!("user:{mode}").as_bytes())?;
    let mut output = Vec::with_capacity(1 + envelope.len());
    output.push(mode);
    output.extend_from_slice(&envelope);
    Ok(output)
}

pub(crate) fn user_decrypt(ciphertext: &[u8], extra: Option<&[u8]>, hwid: &[u8]) -> Result<Vec<u8>, String> {
    if ciphertext.len() < 2 {
        return Err("syn.crypt.user.decrypt expects ciphertext".into());
    }
    let mode = ciphertext[0];
    if mode > 2 {
        return Err("syn.crypt.user.decrypt failed: ciphertext is invalid".into());
    }
    v3_decrypt(&ciphertext[1..], &user_key(mode, extra, hwid)?, format!("user:{mode}").as_bytes())
        .map_err(|_| "syn.crypt.user.decrypt failed: authentication failed".to_string())
}

fn aes_cbc(input: &[u8], key: &[u8], iv: &[u8], encrypt: bool) -> Result<Vec<u8>, String> {
    if key.len() != 32 || iv.len() != 16 || input.len() > MAX_INPUT {
        return Err("AES-CBC requires a 32-byte key and 16-byte IV".into());
    }
    let algorithm = Algorithm::open("AES")?;
    let mode = wide("ChainingModeCBC");
    ok(unsafe { BCryptSetProperty(algorithm.0, wide("ChainingMode").as_ptr(), mode.as_ptr() as *const u8, (mode.len() * 2) as u32, 0) })?;
    let mut object = vec![0u8; algorithm.property_u32("ObjectLength")? as usize];
    let mut handle = 0;
    ok(unsafe { BCryptGenerateSymmetricKey(algorithm.0, &mut handle, object.as_mut_ptr(), object.len() as u32, key.as_ptr(), key.len() as u32, 0) })?;
    let result = (|| {
        let mut iv_copy = iv.to_vec();
        let mut needed = 0u32;
        let call = |output: *mut u8, output_len: u32, written: &mut u32, iv: &mut Vec<u8>| unsafe {
            if encrypt {
                BCryptEncrypt(handle, input.as_ptr(), input.len() as u32, null(), iv.as_mut_ptr(), iv.len() as u32, output, output_len, written, BCRYPT_BLOCK_PADDING)
            } else {
                BCryptDecrypt(handle, input.as_ptr(), input.len() as u32, null(), iv.as_mut_ptr(), iv.len() as u32, output, output_len, written, BCRYPT_BLOCK_PADDING)
            }
        };
        ok(call(null_mut(), 0, &mut needed, &mut iv_copy))?;
        let mut output = vec![0u8; needed as usize];
        iv_copy.copy_from_slice(iv);
        let mut written = 0u32;
        ok(call(output.as_mut_ptr(), output.len() as u32, &mut written, &mut iv_copy))?;
        output.truncate(written as usize);
        Ok(output)
    })();
    unsafe { BCryptDestroyKey(handle); }
    result
}

fn gf_mul(mut a: u8, mut b: u8) -> u8 {
    let mut product = 0u8;
    for _ in 0..8 {
        if b & 1 != 0 { product ^= a; }
        let high = a & 0x80;
        a <<= 1;
        if high != 0 { a ^= 0x1b; }
        b >>= 1;
    }
    product
}

fn gf_pow(mut value: u8, mut exponent: u8) -> u8 {
    let mut result = 1u8;
    while exponent > 0 {
        if exponent & 1 != 0 { result = gf_mul(result, value); }
        value = gf_mul(value, value);
        exponent >>= 1;
    }
    result
}

fn rotl8(value: u8, amount: u32) -> u8 { value.rotate_left(amount) }

fn sbox_value(value: u8) -> u8 {
    let inverse = if value == 0 { 0 } else { gf_pow(value, 254) };
    inverse ^ rotl8(inverse, 1) ^ rotl8(inverse, 2) ^ rotl8(inverse, 3)
        ^ rotl8(inverse, 4) ^ 0x63
}

fn aes256_round_keys(key: &[u8; 32]) -> [[u8; 16]; 15] {
    let mut words = [[0u8; 4]; 60];
    for index in 0..8 {
        words[index].copy_from_slice(&key[index * 4..index * 4 + 4]);
    }
    let mut rcon = 1u8;
    for index in 8..60 {
        let mut temp = words[index - 1];
        if index % 8 == 0 {
            temp = [temp[1], temp[2], temp[3], temp[0]];
            for byte in &mut temp { *byte = sbox_value(*byte); }
            temp[0] ^= rcon;
            rcon = gf_mul(rcon, 2);
        } else if index % 8 == 4 {
            for byte in &mut temp { *byte = sbox_value(*byte); }
        }
        for byte in 0..4 {
            words[index][byte] = words[index - 8][byte] ^ temp[byte];
        }
    }
    let mut keys = [[0u8; 16]; 15];
    for round in 0..15 {
        for word in 0..4 {
            keys[round][word * 4..word * 4 + 4].copy_from_slice(&words[round * 4 + word]);
        }
    }
    keys
}

fn aes256_encrypt_block(input: &[u8; 16], keys: &[[u8; 16]; 15]) -> [u8; 16] {
    let mut state = *input;
    for index in 0..16 { state[index] ^= keys[0][index]; }
    for (round, round_key) in keys.iter().enumerate().take(15).skip(1) {
        for byte in &mut state { *byte = sbox_value(*byte); }
        let previous = state;
        for row in 0..4 {
            for column in 0..4 {
                state[row + column * 4] = previous[row + ((column + row) % 4) * 4];
            }
        }
        if round < 14 {
            for column in 0..4 {
                let offset = column * 4;
                let a = [state[offset], state[offset + 1], state[offset + 2], state[offset + 3]];
                let mixed = a[0] ^ a[1] ^ a[2] ^ a[3];
                state[offset] = a[0] ^ mixed ^ gf_mul(a[0] ^ a[1], 2);
                state[offset + 1] = a[1] ^ mixed ^ gf_mul(a[1] ^ a[2], 2);
                state[offset + 2] = a[2] ^ mixed ^ gf_mul(a[2] ^ a[3], 2);
                state[offset + 3] = a[3] ^ mixed ^ gf_mul(a[3] ^ a[0], 2);
            }
        }
        for index in 0..16 { state[index] ^= round_key[index]; }
    }
    state
}

fn aes_ctr(input: &[u8], key: &[u8], iv: &[u8]) -> Result<Vec<u8>, String> {
    if key.len() != 32 || iv.len() != 16 || input.len() > MAX_INPUT {
        return Err("AES-CTR requires a 32-byte key and 16-byte IV".into());
    }
    let key: [u8; 32] = key.try_into().map_err(|_| "invalid AES-256 key")?;
    let mut counter: [u8; 16] = iv.try_into().map_err(|_| "invalid AES-CTR IV")?;
    let keys = aes256_round_keys(&key);
    let mut output = Vec::with_capacity(input.len());
    for chunk in input.chunks(16) {
        let keystream = aes256_encrypt_block(&counter, &keys);
        for (index, byte) in chunk.iter().enumerate() { output.push(byte ^ keystream[index]); }
        for index in (0..16).rev() {
            let (next, carry) = counter[index].overflowing_add(1);
            counter[index] = next;
            if !carry { break; }
        }
    }
    Ok(output)
}

const BLAKE2B_IV: [u64; 8] = [
    0x6a09e667f3bcc908, 0xbb67ae8584caa73b, 0x3c6ef372fe94f82b, 0xa54ff53a5f1d36f1,
    0x510e527fade682d1, 0x9b05688c2b3e6c1f, 0x1f83d9abfb41bd6b, 0x5be0cd19137e2179,
];
const BLAKE2S_IV: [u32; 8] = [
    0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a,
    0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
];
const BLAKE_SIGMA: [[usize; 16]; 12] = [
    [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15],
    [14, 10, 4, 8, 9, 15, 13, 6, 1, 12, 0, 2, 11, 7, 5, 3],
    [11, 8, 12, 0, 5, 2, 15, 13, 10, 14, 3, 6, 7, 1, 9, 4],
    [7, 9, 3, 1, 13, 12, 11, 14, 2, 6, 5, 10, 4, 0, 15, 8],
    [9, 0, 5, 7, 2, 4, 10, 15, 14, 1, 11, 12, 6, 8, 3, 13],
    [2, 12, 6, 10, 0, 11, 8, 3, 4, 13, 7, 5, 15, 14, 1, 9],
    [12, 5, 1, 15, 14, 13, 4, 10, 0, 7, 6, 3, 9, 2, 8, 11],
    [13, 11, 7, 14, 12, 1, 3, 9, 5, 0, 15, 4, 8, 6, 2, 10],
    [6, 15, 14, 9, 11, 3, 0, 8, 12, 2, 13, 7, 1, 4, 10, 5],
    [10, 2, 8, 4, 7, 6, 1, 5, 15, 11, 9, 14, 3, 12, 13, 0],
    [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15],
    [14, 10, 4, 8, 9, 15, 13, 6, 1, 12, 0, 2, 11, 7, 5, 3],
];

fn blake2b_compress(h: &mut [u64; 8], block: &[u8; 128], count: u64, last: bool) {
    let mut m = [0u64; 16];
    for (index, word) in m.iter_mut().enumerate() {
        *word = u64::from_le_bytes(block[index * 8..index * 8 + 8].try_into().unwrap());
    }
    let mut v = [0u64; 16];
    v[..8].copy_from_slice(h);
    v[8..].copy_from_slice(&BLAKE2B_IV);
    v[12] ^= count;
    if last { v[14] = !v[14]; }
    for sigma in BLAKE_SIGMA.iter().take(12) {
        let mix = |v: &mut [u64; 16], a: usize, b: usize, c: usize, d: usize, x: u64, y: u64| {
            v[a] = v[a].wrapping_add(v[b]).wrapping_add(x);
            v[d] = (v[d] ^ v[a]).rotate_right(32);
            v[c] = v[c].wrapping_add(v[d]);
            v[b] = (v[b] ^ v[c]).rotate_right(24);
            v[a] = v[a].wrapping_add(v[b]).wrapping_add(y);
            v[d] = (v[d] ^ v[a]).rotate_right(16);
            v[c] = v[c].wrapping_add(v[d]);
            v[b] = (v[b] ^ v[c]).rotate_right(63);
        };
        mix(&mut v, 0, 4, 8, 12, m[sigma[0]], m[sigma[1]]);
        mix(&mut v, 1, 5, 9, 13, m[sigma[2]], m[sigma[3]]);
        mix(&mut v, 2, 6, 10, 14, m[sigma[4]], m[sigma[5]]);
        mix(&mut v, 3, 7, 11, 15, m[sigma[6]], m[sigma[7]]);
        mix(&mut v, 0, 5, 10, 15, m[sigma[8]], m[sigma[9]]);
        mix(&mut v, 1, 6, 11, 12, m[sigma[10]], m[sigma[11]]);
        mix(&mut v, 2, 7, 8, 13, m[sigma[12]], m[sigma[13]]);
        mix(&mut v, 3, 4, 9, 14, m[sigma[14]], m[sigma[15]]);
    }
    for index in 0..8 { h[index] ^= v[index] ^ v[index + 8]; }
}

pub(crate) fn blake2b(data: &[u8], key: &[u8], outlen: usize) -> Result<Vec<u8>, String> {
    if outlen == 0 || outlen > 64 || key.len() > MAX_HASH_KEY || data.len() > MAX_INPUT {
        return Err("invalid Blake2b parameters".into());
    }
    let mut h = BLAKE2B_IV;
    h[0] ^= 0x0101_0000 ^ ((key.len() as u64) << 8) ^ (outlen as u64);
    let mut count: u64 = 0;
    let mut buffer = [0u8; 128];
    let mut buffered = 0usize;
    if !key.is_empty() {
        buffer[..key.len()].copy_from_slice(key);
        count = 128;
        let last = data.is_empty();
        blake2b_compress(&mut h, &buffer, count, last);
        buffer = [0u8; 128];
        if last {
            return Ok(h.iter().flat_map(|word| word.to_le_bytes()).take(outlen).collect());
        }
    }
    let mut offset = 0usize;
    while offset < data.len() {
        let take = (128 - buffered).min(data.len() - offset);
        buffer[buffered..buffered + take].copy_from_slice(&data[offset..offset + take]);
        buffered += take;
        offset += take;
        if buffered == 128 && offset < data.len() {
            count = count.wrapping_add(128);
            blake2b_compress(&mut h, &buffer, count, false);
            buffer = [0u8; 128];
            buffered = 0;
        }
    }
    count = count.wrapping_add(buffered as u64);
    blake2b_compress(&mut h, &buffer, count, true);
    Ok(h.iter().flat_map(|word| word.to_le_bytes()).take(outlen).collect())
}

fn blake2s_compress(h: &mut [u32; 8], block: &[u8; 64], count: u64, last: bool) {
    let mut m = [0u32; 16];
    for (index, word) in m.iter_mut().enumerate() {
        *word = u32::from_le_bytes(block[index * 4..index * 4 + 4].try_into().unwrap());
    }
    let mut v = [0u32; 16];
    v[..8].copy_from_slice(h);
    v[8..].copy_from_slice(&BLAKE2S_IV);
    v[12] ^= count as u32;
    v[13] ^= (count >> 32) as u32;
    if last { v[14] = !v[14]; }
    for sigma in BLAKE_SIGMA.iter().take(10) {
        let mix = |v: &mut [u32; 16], a: usize, b: usize, c: usize, d: usize, x: u32, y: u32| {
            v[a] = v[a].wrapping_add(v[b]).wrapping_add(x);
            v[d] = (v[d] ^ v[a]).rotate_right(16);
            v[c] = v[c].wrapping_add(v[d]);
            v[b] = (v[b] ^ v[c]).rotate_right(12);
            v[a] = v[a].wrapping_add(v[b]).wrapping_add(y);
            v[d] = (v[d] ^ v[a]).rotate_right(8);
            v[c] = v[c].wrapping_add(v[d]);
            v[b] = (v[b] ^ v[c]).rotate_right(7);
        };
        mix(&mut v, 0, 4, 8, 12, m[sigma[0]], m[sigma[1]]);
        mix(&mut v, 1, 5, 9, 13, m[sigma[2]], m[sigma[3]]);
        mix(&mut v, 2, 6, 10, 14, m[sigma[4]], m[sigma[5]]);
        mix(&mut v, 3, 7, 11, 15, m[sigma[6]], m[sigma[7]]);
        mix(&mut v, 0, 5, 10, 15, m[sigma[8]], m[sigma[9]]);
        mix(&mut v, 1, 6, 11, 12, m[sigma[10]], m[sigma[11]]);
        mix(&mut v, 2, 7, 8, 13, m[sigma[12]], m[sigma[13]]);
        mix(&mut v, 3, 4, 9, 14, m[sigma[14]], m[sigma[15]]);
    }
    for index in 0..8 { h[index] ^= v[index] ^ v[index + 8]; }
}

pub(crate) fn blake2s(data: &[u8], key: &[u8], outlen: usize) -> Result<Vec<u8>, String> {
    if outlen == 0 || outlen > 32 || key.len() > 32 || data.len() > MAX_INPUT {
        return Err("invalid Blake2s parameters".into());
    }
    let mut h = BLAKE2S_IV;
    h[0] ^= 0x0101_0000 ^ ((key.len() as u32) << 8) ^ (outlen as u32);
    let mut count: u64 = 0;
    let mut buffer = [0u8; 64];
    let mut buffered = 0usize;
    if !key.is_empty() {
        buffer[..key.len()].copy_from_slice(key);
        count = 64;
        let last = data.is_empty();
        blake2s_compress(&mut h, &buffer, count, last);
        buffer = [0u8; 64];
        if last {
            return Ok(h.iter().flat_map(|word| word.to_le_bytes()).take(outlen).collect());
        }
    }
    let mut offset = 0usize;
    while offset < data.len() {
        let take = (64 - buffered).min(data.len() - offset);
        buffer[buffered..buffered + take].copy_from_slice(&data[offset..offset + take]);
        buffered += take;
        offset += take;
        if buffered == 64 && offset < data.len() {
            count = count.wrapping_add(64);
            blake2s_compress(&mut h, &buffer, count, false);
            buffer = [0u8; 64];
            buffered = 0;
        }
    }
    count = count.wrapping_add(buffered as u64);
    blake2s_compress(&mut h, &buffer, count, true);
    Ok(h.iter().flat_map(|word| word.to_le_bytes()).take(outlen).collect())
}

fn hmac_sha256_pads(ipad: &[u8; 64], opad: &[u8; 64], data: &[u8]) -> [u8; 32] {
    let mut inner = Sha256::new();
    inner.update(ipad);
    inner.update(data);
    let inner = inner.finalize();
    let mut outer = Sha256::new();
    outer.update(opad);
    outer.update(inner);
    let output = outer.finalize();
    let mut bytes = [0u8; 32];
    bytes.copy_from_slice(&output);
    bytes
}

fn pbkdf2_hmac_sha256(password: &[u8], salt: &[u8], iterations: u32, length: usize) -> Result<Vec<u8>, String> {
    if iterations == 0 || iterations > MAX_PBKDF2_ITERATIONS
        || length == 0 || length > MAX_PBKDF2_OUTPUT
        || password.len() > MAX_INPUT || salt.len() > MAX_INPUT {
        return Err("invalid PBKDF2 parameters".into());
    }
    let mut key_block = [0u8; 64];
    if password.len() > 64 {
        let digest = Sha256::digest(password);
        key_block[..32].copy_from_slice(&digest);
    } else {
        key_block[..password.len()].copy_from_slice(password);
    }
    let mut ipad = [0x36u8; 64];
    let mut opad = [0x5cu8; 64];
    for index in 0..64 {
        ipad[index] ^= key_block[index];
        opad[index] ^= key_block[index];
    }
    let mut output = Vec::with_capacity(length);
    let mut block_index = 1u32;
    let mut message = Vec::with_capacity(salt.len() + 4);
    while output.len() < length {
        message.clear();
        message.extend_from_slice(salt);
        message.extend_from_slice(&block_index.to_be_bytes());
        let mut u = hmac_sha256_pads(&ipad, &opad, &message);
        let mut accumulator = u;
        for _ in 1..iterations {
            u = hmac_sha256_pads(&ipad, &opad, &u);
            for index in 0..32 { accumulator[index] ^= u[index]; }
        }
        let take = (length - output.len()).min(32);
        output.extend_from_slice(&accumulator[..take]);
        block_index = block_index.checked_add(1).ok_or("PBKDF2 output is too large")?;
    }
    Ok(output)
}

struct CngKey(usize);
impl Drop for CngKey { fn drop(&mut self) { unsafe { BCryptDestroyKey(self.0); } } }

fn rsa_keygen() -> Result<(Vec<u8>, Vec<u8>), String> {
    let algorithm = Algorithm::open("RSA")?;
    let mut raw = 0usize;
    ok(unsafe { BCryptGenerateKeyPair(algorithm.0, &mut raw, RSA_KEY_BITS, 0) })?;
    let key = CngKey(raw);
    ok(unsafe { BCryptFinalizeKeyPair(key.0, 0) })?;
    let export = |blob_type: &str| -> Result<Vec<u8>, String> {
        let kind = wide(blob_type);
        let mut size = 0u32;
        ok(unsafe { BCryptExportKey(key.0, 0, kind.as_ptr(), null_mut(), 0, &mut size, 0) })?;
        if size == 0 || size as usize > MAX_RSA_BLOB { return Err("RSA key blob is too large".into()); }
        let mut blob = vec![0u8; size as usize];
        ok(unsafe { BCryptExportKey(key.0, 0, kind.as_ptr(), blob.as_mut_ptr(), size, &mut size, 0) })?;
        blob.truncate(size as usize);
        Ok(blob)
    };
    Ok((export("RSAPUBLICBLOB")?, export("RSAPRIVATEBLOB")?))
}

fn rsa_import(algorithm: &Algorithm, blob: &[u8], private: bool) -> Result<CngKey, String> {
    if blob.is_empty() || blob.len() > MAX_RSA_BLOB { return Err("invalid RSA key blob".into()); }
    let kind = wide(if private { "RSAPRIVATEBLOB" } else { "RSAPUBLICBLOB" });
    let mut raw = 0usize;
    ok(unsafe { BCryptImportKeyPair(algorithm.0, 0, kind.as_ptr(), &mut raw,
        blob.as_ptr(), blob.len() as u32, 0) })?;
    Ok(CngKey(raw))
}

fn rsa_encrypt(public_blob: &[u8], data: &[u8]) -> Result<Vec<u8>, String> {
    if data.is_empty() || data.len() > MAX_RSA_DATA { return Err("invalid RSA plaintext length".into()); }
    let algorithm = Algorithm::open("RSA")?;
    let key = rsa_import(&algorithm, public_blob, false)?;
    let mut output = vec![0u8; MAX_RSA_DATA];
    let mut written = 0u32;
    ok(unsafe { BCryptEncrypt(key.0, data.as_ptr(), data.len() as u32, null(),
        null_mut(), 0, output.as_mut_ptr(), output.len() as u32, &mut written, BCRYPT_PAD_PKCS1) })?;
    output.truncate(written as usize);
    Ok(output)
}

fn rsa_decrypt(private_blob: &[u8], data: &[u8]) -> Result<Vec<u8>, String> {
    if data.is_empty() || data.len() > MAX_RSA_DATA { return Err("invalid RSA ciphertext length".into()); }
    let algorithm = Algorithm::open("RSA")?;
    let key = rsa_import(&algorithm, private_blob, true)?;
    let mut output = vec![0u8; MAX_RSA_DATA];
    let mut written = 0u32;
    ok(unsafe { BCryptDecrypt(key.0, data.as_ptr(), data.len() as u32, null(),
        null_mut(), 0, output.as_mut_ptr(), output.len() as u32, &mut written, BCRYPT_PAD_PKCS1) })?;
    output.truncate(written as usize);
    Ok(output)
}

#[repr(C)]
struct Pkcs1PaddingInfo { algorithm: *const u16 }

fn rsa_sign(private_blob: &[u8], data: &[u8]) -> Result<Vec<u8>, String> {
    let algorithm = Algorithm::open("RSA")?;
    let key = rsa_import(&algorithm, private_blob, true)?;
    let digest = Sha256::digest(data);
    let hash_algorithm = wide("SHA256");
    let padding = Pkcs1PaddingInfo { algorithm: hash_algorithm.as_ptr() };
    let mut signature = vec![0u8; MAX_RSA_DATA];
    let mut written = 0u32;
    ok(unsafe { BCryptSignHash(key.0, &padding as *const _ as *const c_void,
        digest.as_ptr(), digest.len() as u32, signature.as_mut_ptr(),
        signature.len() as u32, &mut written, BCRYPT_PAD_PKCS1) })?;
    signature.truncate(written as usize);
    Ok(signature)
}

fn rsa_verify(public_blob: &[u8], data: &[u8], signature: &[u8]) -> Result<bool, String> {
    if signature.is_empty() || signature.len() > MAX_RSA_DATA { return Ok(false); }
    let algorithm = Algorithm::open("RSA")?;
    let key = rsa_import(&algorithm, public_blob, false)?;
    let digest = Sha256::digest(data);
    let hash_algorithm = wide("SHA256");
    let padding = Pkcs1PaddingInfo { algorithm: hash_algorithm.as_ptr() };
    let status = unsafe { BCryptVerifySignature(key.0, &padding as *const _ as *const c_void,
        digest.as_ptr(), digest.len() as u32, signature.as_ptr(),
        signature.len() as u32, BCRYPT_PAD_PKCS1) };
    Ok(status == 0)
}

struct FsRestore(usize);
impl FsRestore {
    fn new() -> Self {
        let mut base = 0;
        unsafe { asm!("rdfsbase {}", out(reg) base, options(nostack, preserves_flags)); }
        if base == 0 { base = elixir_win::guard::expected_guest_fs(); }
        Self(base)
    }
    fn restore(&self) { unsafe { asm!("wrfsbase {}", in(reg) self.0, options(nostack, preserves_flags)); } }
}
impl Drop for FsRestore { fn drop(&mut self) { self.restore(); } }

fn argument(lua_state: usize, index: usize) -> Option<(usize, u32)> {
    let base = read_ptr(lua_state + LS_BASE)?;
    let top = read_ptr(lua_state + LS_TOP)?;
    let slot = base.checked_add((index - 1).checked_mul(TVALUE_STRIDE)?)?;
    if top < slot + TVALUE_STRIDE { return None; }
    Some((slot, read_u32(slot + 12)?))
}
fn string_arg(lua_state: usize, index: usize) -> Option<Vec<u8>> {
    let (slot, tag) = argument(lua_state, index)?;
    if tag != TAG_STRING { return None; }
    let string = read_ptr(slot)?;
    let length = read_u32(string + TSTRING_LEN)? as usize;
    if length > MAX_INPUT { return None; }
    let data = read_window(string + TSTRING_DATA, length);
    (data.len() == length).then_some(data)
}
fn number_arg(lua_state: usize, index: usize) -> Option<usize> {
    let (slot, tag) = argument(lua_state, index)?;
    if tag != TAG_NUMBER { return None; }
    let bits = read_ptr(slot)? as u64;
    let value = f64::from_bits(bits);
    (value.is_finite() && value >= 0.0 && value <= MAX_INPUT as f64 && value.fract() == 0.0).then_some(value as usize)
}
fn push_string(lua_state: usize, data: &[u8]) -> i32 {
    let Some(base) = IMAGE_BASE.get().copied() else { return 0; };
    let push: unsafe extern "sysv64" fn(usize, *const u8, usize) = unsafe { std::mem::transmute(base + PUSH_LSTRING_RVA) };
    guest::exec::with_guest_fs(|| unsafe { push(lua_state, data.as_ptr(), data.len()); });
    1
}
fn push_nil(lua_state: usize) -> bool {
    let Some(top) = read_ptr(lua_state + LS_TOP) else { return false; };
    write_raw(top, &[0u8; TVALUE_STRIDE]) && write_ptr(lua_state + LS_TOP, top + TVALUE_STRIDE)
}
fn result_string(lua_state: usize, result: Result<Vec<u8>, String>) -> i32 {
    match result {
        Ok(bytes) => push_string(lua_state, &bytes),
        Err(message) => {
            if !push_nil(lua_state) { return 0; }
            if push_string(lua_state, message.as_bytes()) == 1 { 2 } else { 1 }
        }
    }
}
type Callback = unsafe extern "sysv64" fn(usize) -> i32;
static IMAGE_BASE: OnceLock<usize> = OnceLock::new();

unsafe extern "sysv64" fn random_callback(lua_state: usize) -> i32 {
    let fs = FsRestore::new();
    let result = number_arg(lua_state, 1).ok_or("expected a nonnegative byte count".to_string()).and_then(random_bytes);
    fs.restore();
    result_string(lua_state, result)
}
unsafe extern "sysv64" fn hash_callback(lua_state: usize) -> i32 {
    let fs = FsRestore::new();
    let result = (|| {
        let data = string_arg(lua_state, 1).ok_or("expected data string")?;
        let name = string_arg(lua_state, 2).ok_or("expected hash algorithm")?;
        let name = std::str::from_utf8(&name).map_err(|_| "invalid algorithm")?;
        hash_bytes(&data, name)
    })();
    fs.restore();
    result_string(lua_state, result.map(|s| s.into_bytes()))
}
fn aes_callback(lua_state: usize, encrypt: bool) -> i32 {
    let fs = FsRestore::new();
    let result = (|| {
        let data = string_arg(lua_state, 1).ok_or("expected data string")?;
        let key = string_arg(lua_state, 2).ok_or("expected key string")?;
        let iv = string_arg(lua_state, 3).ok_or("expected IV string")?;
        aes_cbc(&data, &key, &iv, encrypt)
    })();
    fs.restore();
    result_string(lua_state, result)
}
unsafe extern "sysv64" fn encrypt_callback(lua_state: usize) -> i32 { aes_callback(lua_state, true) }
unsafe extern "sysv64" fn decrypt_callback(lua_state: usize) -> i32 { aes_callback(lua_state, false) }
unsafe extern "sysv64" fn aes_ctr_callback(lua_state: usize) -> i32 {
    let fs = FsRestore::new();
    let result = (|| {
        let data = string_arg(lua_state, 1).ok_or("expected data string")?;
        let key = string_arg(lua_state, 2).ok_or("expected key string")?;
        let iv = string_arg(lua_state, 3).ok_or("expected IV string")?;
        aes_ctr(&data, &key, &iv)
    })();
    fs.restore();
    result_string(lua_state, result)
}

fn level_arg(lua_state: usize) -> Result<i32, String> {
    let Some((slot, tag)) = argument(lua_state, 2) else { return Ok(0); };
    if tag != TAG_NUMBER { return Ok(0); }
    let bits = read_ptr(slot).ok_or("zstdcompress level is unreadable")? as u64;
    let value = f64::from_bits(bits);
    if !value.is_finite() || value < i32::MIN as f64 || value > i32::MAX as f64 {
        return Err("zstdcompress level is invalid".into());
    }
    Ok(value.trunc() as i32)
}
fn optional_string_arg(lua_state: usize, index: usize) -> Result<Option<Vec<u8>>, String> {
    match argument(lua_state, index) {
        None => Ok(None),
        Some((_, TAG_NIL)) => Ok(None),
        Some((_, TAG_STRING)) => string_arg(lua_state, index).map(Some)
            .ok_or_else(|| "string argument is unreadable".to_string()),
        _ => Err("expected a string argument".into()),
    }
}

fn push_bool(lua_state: usize, value: bool) -> i32 {
    let Some(top) = read_ptr(lua_state + LS_TOP).filter(|&p| p != 0) else { return 0; };
    let mut cell = [0u8; TVALUE_STRIDE];
    cell[..8].copy_from_slice(&u64::from(value).to_le_bytes());
    cell[12..].copy_from_slice(&1u32.to_le_bytes());
    if write_raw(top, &cell) && write_ptr(lua_state + LS_TOP, top + TVALUE_STRIDE) { 1 } else { 0 }
}

fn result_bool(lua_state: usize, result: Result<bool, String>) -> i32 {
    match result {
        Ok(value) => push_bool(lua_state, value),
        Err(message) => {
            if !push_nil(lua_state) { return 0; }
            if push_string(lua_state, message.as_bytes()) == 1 { 2 } else { 1 }
        }
    }
}

fn blake_callback(lua_state: usize, wide: bool) -> i32 {
    let fs = FsRestore::new();
    let result = (|| {
        let data = string_arg(lua_state, 1).ok_or("expected data string")?;
        let key = optional_string_arg(lua_state, 2)?.unwrap_or_default();
        let outlen = match argument(lua_state, 3) {
            None | Some((_, TAG_NIL)) => 32usize,
            Some((_, TAG_NUMBER)) => number_arg(lua_state, 3)
                .filter(|&value| value >= 1 && value <= if wide { 64 } else { 32 })
                .ok_or("invalid hash output length")?,
            _ => return Err("hash output length must be a number".into()),
        };
        if key.len() > if wide { 64 } else { 32 } {
            return Err("hash key is too long".into());
        }
        if wide { blake2b(&data, &key, outlen) } else { blake2s(&data, &key, outlen) }
    })();
    fs.restore();
    result_string(lua_state, result)
}
unsafe extern "sysv64" fn blake2b_callback(lua_state: usize) -> i32 { blake_callback(lua_state, true) }
unsafe extern "sysv64" fn blake2s_callback(lua_state: usize) -> i32 { blake_callback(lua_state, false) }

unsafe extern "sysv64" fn pbkdf2_callback(lua_state: usize) -> i32 {
    let fs = FsRestore::new();
    let result = (|| {
        let password = string_arg(lua_state, 1).ok_or("expected password string")?;
        let salt = string_arg(lua_state, 2).ok_or("expected salt string")?;
        let iterations = number_arg(lua_state, 3).ok_or("expected iteration count")?;
        let iterations = u32::try_from(iterations).map_err(|_| "iteration count is too large")?;
        let length = number_arg(lua_state, 4).ok_or("expected output length")?;
        pbkdf2_hmac_sha256(&password, &salt, iterations, length)
    })();
    fs.restore();
    result_string(lua_state, result)
}

unsafe extern "sysv64" fn hmac_callback(lua_state: usize) -> i32 {
    let fs = FsRestore::new();
    let result = (|| {
        let key = string_arg(lua_state, 1).ok_or("hmac expects key and text")?;
        let data = string_arg(lua_state, 2).ok_or("hmac expects key and text")?;
        let algorithm = optional_string_arg(lua_state, 3)?
            .unwrap_or_else(|| b"sha256".to_vec());
        let algorithm = std::str::from_utf8(&algorithm).map_err(|_| "invalid hmac algorithm")?;
        hmac_raw(&key, &data, algorithm)
    })();
    fs.restore();
    result_string(lua_state, result)
}

unsafe extern "sysv64" fn hex_encode_callback(lua_state: usize) -> i32 {
    let fs = FsRestore::new();
    let result = string_arg(lua_state, 1).ok_or_else(|| "hex.encode expects a string".to_string())
        .map(|data| hex_encode(&data).into_bytes());
    fs.restore();
    result_string(lua_state, result)
}

unsafe extern "sysv64" fn hex_decode_callback(lua_state: usize) -> i32 {
    let fs = FsRestore::new();
    let result = string_arg(lua_state, 1).ok_or_else(|| "hex.decode expects a string".to_string())
        .and_then(|data| hex_decode(&data));
    fs.restore();
    result_string(lua_state, result)
}

unsafe extern "sysv64" fn url_encode_callback(lua_state: usize) -> i32 {
    let fs = FsRestore::new();
    let result = string_arg(lua_state, 1).ok_or_else(|| "url.encode expects a string".to_string())
        .map(|data| url_encode(&data));
    fs.restore();
    result_string(lua_state, result)
}

unsafe extern "sysv64" fn url_decode_callback(lua_state: usize) -> i32 {
    let fs = FsRestore::new();
    let result = string_arg(lua_state, 1).ok_or_else(|| "url.decode expects a string".to_string())
        .map(|data| url_decode(&data));
    fs.restore();
    result_string(lua_state, result)
}

unsafe extern "sysv64" fn constant_time_equal_callback(lua_state: usize) -> i32 {
    let fs = FsRestore::new();
    let result = (|| {
        let left = string_arg(lua_state, 1).ok_or("expected first string argument")?;
        let right = string_arg(lua_state, 2).ok_or("expected second string argument")?;
        Ok(constant_time_equal(&left, &right))
    })();
    fs.restore();
    result_bool(lua_state, result)
}

unsafe extern "sysv64" fn v3_encrypt_callback(lua_state: usize) -> i32 {
    let fs = FsRestore::new();
    let result = (|| {
        let data = string_arg(lua_state, 1).ok_or("expected data string")?;
        let key = string_arg(lua_state, 2).ok_or("expected key string")?;
        let additional = optional_string_arg(lua_state, 3)?.unwrap_or_default();
        v3_encrypt(&data, &key, &additional)
    })();
    fs.restore();
    result_string(lua_state, result)
}

unsafe extern "sysv64" fn v3_decrypt_callback(lua_state: usize) -> i32 {
    let fs = FsRestore::new();
    let result = (|| {
        let data = string_arg(lua_state, 1).ok_or("expected ciphertext string")?;
        let key = string_arg(lua_state, 2).ok_or("expected key string")?;
        let additional = optional_string_arg(lua_state, 3)?.unwrap_or_default();
        v3_decrypt(&data, &key, &additional)
    })();
    fs.restore();
    result_string(lua_state, result)
}

unsafe extern "sysv64" fn user_sign_callback(lua_state: usize) -> i32 {
    let fs = FsRestore::new();
    let result = string_arg(lua_state, 1).ok_or_else(|| "expected data string".to_string())
        .and_then(|data| user_sign(&data));
    fs.restore();
    result_string(lua_state, result)
}

unsafe extern "sysv64" fn user_verify_callback(lua_state: usize) -> i32 {
    let fs = FsRestore::new();
    let result = (|| {
        let data = string_arg(lua_state, 1).ok_or("expected data string")?;
        let signature = string_arg(lua_state, 2).ok_or("expected signature string")?;
        user_verify(&data, &signature)
    })();
    fs.restore();
    result_bool(lua_state, result)
}

unsafe extern "sysv64" fn derive_expand_callback(lua_state: usize) -> i32 {
    let fs = FsRestore::new();
    let result = (|| {
        let master = string_arg(lua_state, 1).ok_or("expected master string")?;
        let message = string_arg(lua_state, 2).ok_or("expected message string")?;
        let length = number_arg(lua_state, 3).ok_or("expected output length")?;
        derive_expand(&master, &message, length)
    })();
    fs.restore();
    result_string(lua_state, result)
}

unsafe extern "sysv64" fn custom_hash_callback(lua_state: usize) -> i32 {
    let fs = FsRestore::new();
    let result = (|| {
        let algorithm = string_arg(lua_state, 1).ok_or("expected algorithm string")?;
        let data = string_arg(lua_state, 2).ok_or("expected data string")?;
        let algorithm = std::str::from_utf8(&algorithm).map_err(|_| "invalid algorithm")?;
        hash_raw(&data, algorithm)
    })();
    fs.restore();
    result_string(lua_state, result)
}

unsafe extern "sysv64" fn custom_encrypt_callback(lua_state: usize) -> i32 {
    let fs = FsRestore::new();
    let result = (|| {
        let cipher = string_arg(lua_state, 1).ok_or("expected cipher string")?;
        let data = string_arg(lua_state, 2).ok_or("expected data string")?;
        let key = string_arg(lua_state, 3).ok_or("expected key string")?;
        let iv = string_arg(lua_state, 4).ok_or("expected IV string")?;
        let cipher = std::str::from_utf8(&cipher).map_err(|_| "invalid cipher name")?;
        custom_encrypt(cipher, &data, &key, &iv)
    })();
    fs.restore();
    result_string(lua_state, result)
}

unsafe extern "sysv64" fn custom_decrypt_callback(lua_state: usize) -> i32 {
    let fs = FsRestore::new();
    let result = (|| {
        let cipher = string_arg(lua_state, 1).ok_or("expected cipher string")?;
        let data = string_arg(lua_state, 2).ok_or("expected ciphertext string")?;
        let key = string_arg(lua_state, 3).ok_or("expected key string")?;
        let iv = string_arg(lua_state, 4).ok_or("expected IV string")?;
        let cipher = std::str::from_utf8(&cipher).map_err(|_| "invalid cipher name")?;
        custom_decrypt(cipher, &data, &key, &iv)
    })();
    fs.restore();
    result_string(lua_state, result)
}

unsafe extern "sysv64" fn seal_encrypt_callback(lua_state: usize) -> i32 {
    let fs = FsRestore::new();
    let result = (|| {
        let data = string_arg(lua_state, 1).ok_or("expected data string")?;
        let public = string_arg(lua_state, 2).ok_or("expected public key string")?;
        seal_encrypt(&data, &public)
    })();
    fs.restore();
    result_string(lua_state, result)
}

unsafe extern "sysv64" fn seal_decrypt_callback(lua_state: usize) -> i32 {
    let fs = FsRestore::new();
    let result = (|| {
        let data = string_arg(lua_state, 1).ok_or("expected ciphertext string")?;
        let public = string_arg(lua_state, 2).ok_or("expected public key string")?;
        let secret = string_arg(lua_state, 3).ok_or("expected secret key string")?;
        seal_decrypt(&data, &public, &secret)
    })();
    fs.restore();
    result_string(lua_state, result)
}

unsafe extern "sysv64" fn sign_detached_create_callback(lua_state: usize) -> i32 {
    let fs = FsRestore::new();
    let result = (|| {
        let data = string_arg(lua_state, 1).ok_or("expected data string")?;
        let secret = string_arg(lua_state, 2).ok_or("expected secret key string")?;
        sign_detached_create(&data, &secret)
    })();
    fs.restore();
    result_string(lua_state, result)
}

unsafe extern "sysv64" fn sign_detached_verify_callback(lua_state: usize) -> i32 {
    let fs = FsRestore::new();
    let result = (|| -> Result<bool, String> {
        let data = string_arg(lua_state, 1).ok_or("expected data string")?;
        let signature = string_arg(lua_state, 2).ok_or("expected signature string")?;
        let public = string_arg(lua_state, 3).ok_or("expected public key string")?;
        Ok(sign_detached_verify(&data, &signature, &public))
    })();
    fs.restore();
    result_bool(lua_state, result)
}

unsafe extern "sysv64" fn sign_create_callback(lua_state: usize) -> i32 {
    let fs = FsRestore::new();
    let result = (|| {
        let data = string_arg(lua_state, 1).ok_or("expected data string")?;
        let secret = string_arg(lua_state, 2).ok_or("expected secret key string")?;
        sign_create(&data, &secret)
    })();
    fs.restore();
    result_string(lua_state, result)
}

unsafe extern "sysv64" fn sign_open_callback(lua_state: usize) -> i32 {
    let fs = FsRestore::new();
    let result = (|| {
        let data = string_arg(lua_state, 1).ok_or("expected signed data string")?;
        let public = string_arg(lua_state, 2).ok_or("expected public key string")?;
        sign_open(&data, &public)
    })();
    fs.restore();
    result_string(lua_state, result)
}

unsafe extern "sysv64" fn user_encrypt_callback(lua_state: usize) -> i32 {
    let fs = FsRestore::new();
    let result = (|| {
        let data = string_arg(lua_state, 1).ok_or("expected data string")?;
        let mode = number_arg(lua_state, 2).ok_or("expected mode number")?;
        let mode = u8::try_from(mode).map_err(|_| "invalid user encryption mode")?;
        let extra = optional_string_arg(lua_state, 3)?;
        let hwid = optional_string_arg(lua_state, 4)?.unwrap_or_default();
        user_encrypt(&data, mode, extra.as_deref(), &hwid)
    })();
    fs.restore();
    result_string(lua_state, result)
}

unsafe extern "sysv64" fn user_decrypt_callback(lua_state: usize) -> i32 {
    let fs = FsRestore::new();
    let result = (|| {
        let data = string_arg(lua_state, 1).ok_or("expected ciphertext string")?;
        let extra = optional_string_arg(lua_state, 2)?;
        let hwid = optional_string_arg(lua_state, 3)?.unwrap_or_default();
        user_decrypt(&data, extra.as_deref(), &hwid)
    })();
    fs.restore();
    result_string(lua_state, result)
}

unsafe extern "sysv64" fn rsa_keygen_callback(lua_state: usize) -> i32 {
    let fs = FsRestore::new();
    let result = rsa_keygen();
    fs.restore();
    match result {
        Ok((public, private)) => {
            if push_string(lua_state, &public) == 0 { return 0; }
            if push_string(lua_state, &private) == 0 { return 1; }
            2
        }
        Err(message) => {
            if !push_nil(lua_state) { return 0; }
            if push_string(lua_state, message.as_bytes()) == 1 { 2 } else { 1 }
        }
    }
}

type PairOperation = fn(&[u8], &[u8]) -> Result<Vec<u8>, String>;

fn pair_bytes_callback(lua_state: usize, operation: PairOperation) -> i32 {
    let fs = FsRestore::new();
    let result = (|| {
        let first = string_arg(lua_state, 1).ok_or("expected first string argument")?;
        let second = string_arg(lua_state, 2).ok_or("expected second string argument")?;
        operation(&first, &second)
    })();
    fs.restore();
    result_string(lua_state, result)
}
unsafe extern "sysv64" fn rsa_encrypt_callback(lua_state: usize) -> i32 {
    pair_bytes_callback(lua_state, rsa_encrypt)
}
unsafe extern "sysv64" fn rsa_decrypt_callback(lua_state: usize) -> i32 {
    pair_bytes_callback(lua_state, rsa_decrypt)
}
unsafe extern "sysv64" fn rsa_sign_callback(lua_state: usize) -> i32 {
    pair_bytes_callback(lua_state, |data, private| rsa_sign(private, data))
}
unsafe extern "sysv64" fn rsa_verify_callback(lua_state: usize) -> i32 {
    let fs = FsRestore::new();
    let result = (|| {
        let data = string_arg(lua_state, 1).ok_or("expected data string")?;
        let signature = string_arg(lua_state, 2).ok_or("expected signature string")?;
        let public = string_arg(lua_state, 3).ok_or("expected public key string")?;
        rsa_verify(&public, &data, &signature)
    })();
    fs.restore();
    result_bool(lua_state, result)
}

unsafe extern "sysv64" fn zstd_compress_callback(lua_state: usize) -> i32 {
    let fs = FsRestore::new();
    let result: Result<Vec<u8>, String> = (|| {
        let data = string_arg(lua_state, 1).ok_or("zstdcompress expects a string".to_string())?;
        let _level = level_arg(lua_state)?;
        // Pure-Rust framing; the level is accepted but has no effect because
        // the encoder emits uncompressed raw/RLE blocks.
        Ok(crate::native::zstd_codec::compress(&data))
    })();
    fs.restore();
    result_string(lua_state, result)
}
unsafe extern "sysv64" fn zstd_decompress_callback(lua_state: usize) -> i32 {
    let fs = FsRestore::new();
    let result: Result<Vec<u8>, String> = (|| {
        const MAX_DECOMPRESSED: usize = 256 * 1024 * 1024;
        let data = string_arg(lua_state, 1).ok_or("zstddecompress expects a string".to_string())?;
        crate::native::zstd_codec::decompress_bounded(&data, MAX_DECOMPRESSED)
    })();
    fs.restore();
    result_string(lua_state, result)
}

pub fn register() -> Result<(), String> {
    let snapshot = guest::exec::ready_snapshot()?;
    IMAGE_BASE.get_or_init(|| snapshot.image_base);
    let callbacks: &[(&str, Callback)] = &[
        ("__synx_random_bytes", random_callback),
        ("__synx_hash", hash_callback),
        ("__synx_aes_encrypt", encrypt_callback),
        ("__synx_aes_decrypt", decrypt_callback),
        ("__synx_aes_ctr", aes_ctr_callback),
        ("__synx_zstd_compress_raw", zstd_compress_callback),
        ("__synx_zstd_decompress_raw", zstd_decompress_callback),
        ("__synx_blake2b_raw", blake2b_callback),
        ("__synx_blake2s_raw", blake2s_callback),
        ("__synx_hmac", hmac_callback),
        ("__synx_hex_encode", hex_encode_callback),
        ("__synx_hex_decode", hex_decode_callback),
        ("__synx_url_encode", url_encode_callback),
        ("__synx_url_decode", url_decode_callback),
        ("__synx_constant_time_equal", constant_time_equal_callback),
        ("__synx_v3crypt_encrypt_raw", v3_encrypt_callback),
        ("__synx_v3crypt_decrypt_raw", v3_decrypt_callback),
        ("__synx_user_sign_raw", user_sign_callback),
        ("__synx_user_verify_raw", user_verify_callback),
        ("__synx_derive_expand_raw", derive_expand_callback),
        ("__synx_custom_hash_raw", custom_hash_callback),
        ("__synx_custom_encrypt_raw", custom_encrypt_callback),
        ("__synx_custom_decrypt_raw", custom_decrypt_callback),
        ("__synx_seal_encrypt_raw", seal_encrypt_callback),
        ("__synx_seal_decrypt_raw", seal_decrypt_callback),
        ("__synx_sign_detached_create_raw", sign_detached_create_callback),
        ("__synx_sign_detached_verify_raw", sign_detached_verify_callback),
        ("__synx_sign_create_raw", sign_create_callback),
        ("__synx_sign_open_raw", sign_open_callback),
        ("__synx_user_encrypt_raw", user_encrypt_callback),
        ("__synx_user_decrypt_raw", user_decrypt_callback),
        ("__synx_crypto_pbkdf2_raw", pbkdf2_callback),
        ("__synx_crypto_seal_keygen_raw", rsa_keygen_callback),
        ("__synx_crypto_seal_encrypt_raw", rsa_encrypt_callback),
        ("__synx_crypto_seal_decrypt_raw", rsa_decrypt_callback),
        ("__synx_crypto_sign_keygen_raw", rsa_keygen_callback),
        ("__synx_crypto_sign_create_raw", rsa_sign_callback),
        ("__synx_crypto_sign_verify_raw", rsa_verify_callback),
    ];
    guest::exec::with_guest_fs(|| unsafe {
        let push: unsafe extern "sysv64" fn(usize, Callback, *const c_char, i32, usize) =
            std::mem::transmute(snapshot.image_base + PUSH_CCLOSURE_RVA);
        let set: unsafe extern "sysv64" fn(usize, i32, *const c_char) =
            std::mem::transmute(snapshot.image_base + SET_FIELD_RVA);
        for (name, callback) in callbacks {
            let name = CString::new(*name).map_err(|error| error.to_string())?;
            push(snapshot.lua_state, *callback, name.as_ptr(), 0, 0);
            set(snapshot.lua_state, LUA_GLOBALSINDEX, name.as_ptr());
        }
        Ok(())
    })
}

            
           
                 

                                                                            
                                                                              
                       
                                                            
                                                    
                                                             
                                                       
                                                                 
                                                                                                                      
                                                            
                                                                                                  
                                                                      
                                                                                                    
                                                         
                                                    
     

           
                                        
                                                                  
                                                         
                                                                               
                                                                                                  
                             
                                                                                                                                                  
                                       
          
                                                              
                
                                        
                                      
                                 
                                                                                                                       
                                                                                       
                            
                                                         
                                                                               
                                                                                          
              
                              
                                              
                                                            
         
     

           
                                              
                                                               
                                                      
                             
                            
                                                  
                                                            
                                                                                 
                                                                
                                                                                         
         
                                                                  
                                                                  
                                                                  
                                                         
                                                           
                                                                                
                                                         
                                                                                                                                                
     
           
                                            
                                                                                                      
                                                        
                                                          
                                                                                
                                                                                                       
                                                                              
         
                                            
                                           
                                                                    
                                                                             
     
 

/// The `crypt`/`base64` alias tables built over the published codecs.
///
/// Startup stage `crypto_aliases`; the shared prelude state is in scope.
pub(crate) const PRELUDE_ALIAS_SOURCE: &str = r#"crypt = crypt or {}
crypt.base64encode = base64encode
crypt.base64decode = base64decode
crypt.base64_encode = base64encode
crypt.base64_decode = base64decode
crypt.base64 = { encode = base64encode, decode = base64decode }
base64 = { encode = base64encode, decode = base64decode }
base64_encode = base64encode
base64_decode = base64decode"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blake2_known_vectors() {
        assert_eq!(hex_encode(&blake2b(b"", b"", 64).unwrap()),
            "786a02f742015903c6c6fd852552d272912f4740e15847618a86e217f71f5419d25e1031afee585313896444934eb04b903a685b1448b755d56f701afe9be2ce");
        assert_eq!(hex_encode(&blake2b(b"", b"", 32).unwrap()),
            "0e5751c026e543b2e8ab2eb06099daa1d1e5df47778f7787faab45cdf12fe3a8");
        assert_eq!(hex_encode(&blake2b(b"abc", b"secret", 32).unwrap()),
            "e23c35713e7249f369b7c6f60291c0af9d6ac0231d80f46e13b1313fe7f4a4d5");
        assert_eq!(hex_encode(&blake2s(b"", b"", 32).unwrap()),
            "69217a3079908094e11121d042354a7c1f55b6482ca1a51e1b250dfd1ed0eef9");
        assert_eq!(hex_encode(&blake2s(b"abc", b"", 32).unwrap()),
            "508c5e8c327c14e2e1a72ba34eeb452f37458b209ed63a294d999b4c86675982");
        assert_eq!(hex_encode(&blake2s(b"abc", b"secret", 32).unwrap()),
            "d7d0d1441d31d042d6c1ef68ce5162e56f3b2a208de82b727b7c30c709b7bff2");
    }

    #[test]
    fn pbkdf2_known_vectors() {
        assert_eq!(hex_encode(&pbkdf2_hmac_sha256(b"password", b"salt", 1000, 32).unwrap()),
            "632c2812e46d4604102ba7618e9d6d7d2f8128f6266b4a03264d2a0460b7dcb3");
        assert_eq!(hex_encode(&pbkdf2_hmac_sha256(b"password", b"salt", 1000, 64).unwrap()),
            "632c2812e46d4604102ba7618e9d6d7d2f8128f6266b4a03264d2a0460b7dcb388b3b1131f741bcbeb02541c8c2e97bd8bed62ab6425542e45512b7312f440eb");
    }

    fn reference_hmac(key: &[u8], data: &[u8], block: usize,
        digest: impl Fn(&[u8]) -> Vec<u8>) -> Vec<u8> {
        let key = if key.len() > block { digest(key) } else { key.to_vec() };
        let mut padded = vec![0u8; block];
        padded[..key.len()].copy_from_slice(&key);
        let mut inner = padded.iter().map(|byte| byte ^ 0x36).collect::<Vec<_>>();
        inner.extend_from_slice(data);
        let inner = digest(&inner);
        let mut outer = padded.iter().map(|byte| byte ^ 0x5c).collect::<Vec<_>>();
        outer.extend_from_slice(&inner);
        digest(&outer)
    }

    #[test]
    fn hmac_known_vectors() {
        // RFC 4231 test case 1: 20-byte 0x0b key.
        let key = [0x0bu8; 20];
        assert_eq!(hex_encode(&hmac_raw(&key, b"Hi There", "sha256").unwrap()),
            "b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7");
        assert_eq!(hex_encode(&hmac_raw(&key, b"Hi There", "sha384").unwrap()),
            "afd03944d84895626b0825f4ab46907f15f9dadbe4101ec682aa034c7cebc59cfaea9ea9076ede7f4af152e8b2fa9cb6");
        assert_eq!(hex_encode(&hmac_raw(&key, b"Hi There", "sha512").unwrap()),
            "87aa7cdea5ef619d4ff0b4241a1d6cb02379f4e2ce4ec2787ad0b30545e17cdedaa833b7d6b8a702038b274eaea3f4e4be9d914eeb61f1702e696c203a126854");
        // RFC 4231 test case 2.
        assert_eq!(hex_encode(&hmac_raw(b"Jefe", b"what do ya want for nothing?", "sha256").unwrap()),
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843");
        // RFC 2202 vectors for the CNG-backed hashes.
        assert_eq!(hex_encode(&hmac_raw(b"Jefe", b"what do ya want for nothing?", "md5").unwrap()),
            "750c783e6ab0b503eaa86e310a5db738");
        assert_eq!(hex_encode(&hmac_raw(b"Jefe", b"what do ya want for nothing?", "sha1").unwrap()),
            "effcdf6ae5eb2fa2d27416d5f184df9c259a7c79");
        // RFC 4231 test case 6: a key longer than the block is hashed first.
        let long_key = [0xaau8; 131];
        assert_eq!(hex_encode(&hmac_raw(&long_key,
            b"Test Using Larger Than Block-Size Key - Hash Key First", "sha256").unwrap()),
            "60e431591ee0b67f0d8a26aacbf5b77f8e0bc6213728c5140546040f0ee37f54");
        assert_eq!(hex_encode(&hmac_raw(&[0xaau8; 80],
            b"Test Using Larger Than Block-Size Key - Hash Key First", "sha1").unwrap()),
            "aa4ae5e15272d00e95705637ce8a3b55ed402112");
    }

    #[test]
    fn hmac_sponge_block_sizes() {
        let key = b"key";
        let data = b"data";
        for (name, block, digest_size) in [
            ("sha3-224", 144usize, 28usize),
            ("sha3-256", 136, 32),
            ("sha3-384", 104, 48),
            ("sha3-512", 72, 64),
        ] {
            let expected = reference_hmac(key, data, block, |input| hash_raw(input, name).unwrap());
            let actual = hmac_raw(key, data, name).unwrap();
            assert_eq!(actual, expected, "{name}");
            assert_eq!(actual.len(), digest_size, "{name}");
        }
        let expected = reference_hmac(key, data, 64, |input| hash_raw(input, "blake2b").unwrap());
        assert_eq!(hmac_raw(key, data, "blake2b").unwrap(), expected);
    }

    #[test]
    fn hex_and_url_codecs() {
        let sample = b"\x00\x01\xfe\xffabc";
        assert_eq!(hex_encode(sample), "0001feff616263");
        assert_eq!(hex_decode(hex_encode(sample).as_bytes()).unwrap(), sample);
        assert!(hex_decode(b"0g").is_err());
        assert!(hex_decode(b"abc").is_err());
        assert_eq!(url_encode(b"a b/c?d=1&x"), b"a%20b%2Fc%3Fd%3D1%26x");
        assert_eq!(url_decode(b"a%20b%2Fc%3Fd%3D1%26x"), b"a b/c?d=1&x");
        assert_eq!(url_decode(b"%zz%2%"), b"%zz%2%");
        assert_eq!(url_decode(b"%41%42"), b"AB");
        assert_eq!(url_encode(b"-_.~"), b"-_.~");
    }

    #[test]
    fn v3crypt_envelope_roundtrip() {
        let key = b"a short key";
        let message = b"secret message";
        let sealed = v3_encrypt(message, key, b"").unwrap();
        assert_eq!(sealed.len(), 16 + 32 + message.len());
        assert_eq!(v3_decrypt(&sealed, key, b"").unwrap(), message);
        assert_ne!(v3_encrypt(message, key, b"").unwrap(), sealed);
        let mut tampered = sealed.clone();
        let last = tampered.len() - 1;
        tampered[last] ^= 1;
        assert!(v3_decrypt(&tampered, key, b"").is_err());
        assert!(v3_decrypt(&sealed, key, b"other").is_err());
        assert!(v3_decrypt(&sealed[..47], key, b"").is_err());
        let with_additional = v3_encrypt(message, key, b"associated").unwrap();
        assert_eq!(v3_decrypt(&with_additional, key, b"associated").unwrap(), message);
        assert!(v3_decrypt(&with_additional, key, b"").is_err());
        assert_eq!(v3_decrypt(&v3_encrypt(b"x", b"short", b"").unwrap(), b"short", b"").unwrap(), b"x");
    }

    #[test]
    fn user_signatures_verify() {
        let signature = user_sign(b"payload").unwrap();
        assert_eq!(signature.len(), 32);
        assert!(user_verify(b"payload", &signature).unwrap());
        assert!(!user_verify(b"payload2", &signature).unwrap());
        assert_eq!(user_sign(b"payload").unwrap(), signature);
    }

    #[test]
    fn derive_expand_counter_layout() {
        let master = b"master";
        let message = b"message";
        let derived = derive_expand(master, message, 48).unwrap();
        assert_eq!(derived.len(), 48);
        assert_eq!(derive_expand(master, message, 48).unwrap(), derived);
        assert_ne!(derive_expand(master, b"other", 48).unwrap(), derived);
        assert_ne!(derive_expand(b"other", message, 48).unwrap(), derived);
        let key = Sha256::digest(master);
        assert_eq!(&derived[..48], &blake2b(&[&0u64.to_be_bytes()[..], message].concat(), &key, 48).unwrap()[..]);
        let long = derive_expand(master, message, 80).unwrap();
        assert_eq!(&long[..64], &blake2b(&[&0u64.to_be_bytes()[..], message].concat(), &key, 64).unwrap()[..]);
        assert_eq!(&long[64..], &blake2b(&[&1u64.to_be_bytes()[..], message].concat(), &key, 16).unwrap()[..]);
        assert!(derive_expand(master, message, 0).is_err());
        assert!(derive_expand(master, message, 1025).is_err());
    }

    #[test]
    fn custom_cipher_roundtrip_and_tamper() {
        let key = b"0123456789ABCDEF0123456789ABCDEF";
        let iv = b"Agd13KuKIL2$";
        for cipher in ["aes-gcm", "aes_cbc", "blowfish_cfb"] {
            let sealed = custom_encrypt(cipher, b"hi gamers!", key, iv).unwrap();
            assert_eq!(custom_decrypt(cipher, &sealed, key, iv).unwrap(), b"hi gamers!");
            let mut tampered = sealed.clone();
            let last = tampered.len() - 1;
            tampered[last] ^= 1;
            assert!(custom_decrypt(cipher, &tampered, key, iv).is_err());
        }
        assert!(custom_encrypt("rot13", b"x", key, iv).is_err());
        assert!(custom_decrypt("aes-gcm", b"short", key, iv).is_err());
    }

    #[test]
    fn seal_and_sign_roundtrip() {
        let (public, private) = rsa_keygen().unwrap();
        let public = [b"SYNSL-PUB1:".as_slice(), public.as_slice()].concat();
        let private = [b"SYNSL-SEC1:".as_slice(), private.as_slice()].concat();
        let sealed = seal_encrypt(b"sealed data", &public).unwrap();
        assert_eq!(seal_decrypt(&sealed, &public, &private).unwrap(), b"sealed data");
        let mut tampered = sealed.clone();
        let last = tampered.len() - 1;
        tampered[last] ^= 1;
        assert!(seal_decrypt(&tampered, &public, &private).is_err());
        let derived = seal_encrypt(b"derived", b"my-seal-key").unwrap();
        assert_eq!(seal_decrypt(&derived, b"my-seal-key", b"my-seal-key").unwrap(), b"derived");
        assert!(seal_decrypt(&derived, b"other", b"other").is_err());

        let (sign_public, sign_private) = rsa_keygen().unwrap();
        let sign_public = [b"SYNSG-PUB1:".as_slice(), sign_public.as_slice()].concat();
        let sign_private = [b"SYNSG-SEC1:".as_slice(), sign_private.as_slice()].concat();
        let detached = sign_detached_create(b"message", &sign_private).unwrap();
        assert!(sign_detached_verify(b"message", &detached, &sign_public));
        assert!(!sign_detached_verify(b"other", &detached, &sign_public));
        let combined = sign_create(b"message", &sign_private).unwrap();
        assert_eq!(sign_open(&combined, &sign_public).unwrap(), b"message");
        assert!(sign_open(&[&combined[..combined.len() - 1], b"!".as_slice()].concat(), &sign_public).is_err());
        let hmac_signature = sign_detached_create(b"dm", b"seed").unwrap();
        assert!(sign_detached_verify(b"dm", &hmac_signature, b"seed"));
        assert_eq!(sign_open(&sign_create(b"dm", b"seed").unwrap(), b"seed").unwrap(), b"dm");
    }

    #[test]
    fn user_envelope_roundtrip() {
        let sealed = user_encrypt(b"user secret", 2, Some(b"extra"), b"HWID").unwrap();
        assert_eq!(sealed[0], 2);
        assert_eq!(user_decrypt(&sealed, Some(b"extra"), b"HWID").unwrap(), b"user secret");
        assert!(user_decrypt(&sealed, Some(b"wrong"), b"HWID").is_err());
        assert!(user_decrypt(&sealed, Some(b"extra"), b"OTHER").is_err());
        let plain = user_encrypt(b"n", 0, None, b"").unwrap();
        assert_eq!(user_decrypt(&plain, None, b"").unwrap(), b"n");
        assert!(user_decrypt(b"\x03", None, b"").is_err());
    }

    #[test]
    fn constant_time_comparison() {
        assert!(constant_time_equal(b"same", b"same"));
        assert!(!constant_time_equal(b"same", b"diff"));
        assert!(!constant_time_equal(b"short", b"longer"));
        assert!(constant_time_equal(b"", b""));
    }

    #[test]
    fn rsa_seal_and_sign_roundtrip() {
        let (public, private) = rsa_keygen().expect("rsa keygen");
        assert!(public.len() > 128 && private.len() > 256);
        let ciphertext = rsa_encrypt(&public, b"session-key-32-bytes").expect("rsa encrypt");
        assert_eq!(rsa_decrypt(&private, &ciphertext).expect("rsa decrypt"), b"session-key-32-bytes");
        let signature = rsa_sign(&private, b"signed payload").expect("rsa sign");
        assert!(rsa_verify(&public, b"signed payload", &signature).expect("rsa verify"));
        assert!(!rsa_verify(&public, b"tampered payload", &signature).expect("rsa verify tamper"));
        assert!(rsa_encrypt(&public, b"").is_err());
    }
}

/// Former `-- @wrapper crypto.WRAPPER` block, now owned by this module.
pub(crate) const WRAPPER_SOURCE: &str = r#"crypt = crypt or {}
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
rawset(getgenv(), "__synx_v3_crypt", v3crypt)"#;

#[cfg(test)]
mod wrapper_tests {
    use super::WRAPPER_SOURCE;

    #[test]
    fn wrapper_source_republishes_the_crypt_namespace() {
        for needle in [
            "crypt.custom = custom",
            "v3crypt.user = user",
            "v3crypt.seal = seal",
            "v3crypt.sign = sign",
            "syn_table.crypt = v3crypt",
            r#"rawset(getgenv(), "__synx_v3_crypt", v3crypt)"#,
        ] {
            assert!(WRAPPER_SOURCE.contains(needle), "crypto wrapper lost {needle:?}");
        }
        crate::scripts::luau::compile(WRAPPER_SOURCE).expect("crypto wrapper source compiles");
    }
}