                                                       

use std::arch::asm;
use std::ffi::{c_char, c_void, CString};
use std::io::Read;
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

pub(crate) fn hash_bytes(data: &[u8], name: &str) -> Result<String, String> {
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
        return Ok(hex_encode(&bytes));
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
    Ok(output.iter().map(|byte| format!("{byte:02x}")).collect())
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
        let level = level_arg(lua_state)?;
        zstd::bulk::compress(&data, level).map_err(|error| format!("zstdcompress failed: {error}"))
    })();
    fs.restore();
    result_string(lua_state, result)
}
unsafe extern "sysv64" fn zstd_decompress_callback(lua_state: usize) -> i32 {
    let fs = FsRestore::new();
    let result: Result<Vec<u8>, String> = (|| {
        const MAX_DECOMPRESSED: usize = 256 * 1024 * 1024;
        let data = string_arg(lua_state, 1).ok_or("zstddecompress expects a string".to_string())?;
        let mut decoder = zstd::stream::read::Decoder::new(&data[..])
            .map_err(|_| "invalid zstd data".to_string())?;
        let mut output = Vec::new();
        let mut buffer = [0u8; 64 * 1024];
        loop {
            let read = decoder.read(&mut buffer).map_err(|_| "invalid zstd data".to_string())?;
            if read == 0 { break; }
            if output.len().saturating_add(read) > MAX_DECOMPRESSED {
                return Err("zstd payload too large".to_string());
            }
            output.extend_from_slice(&buffer[..read]);
        }
        Ok(output)
    })();
    fs.restore();
    result_string(lua_state, result)
}

pub fn register() -> Result<(), String> {
    let snapshot = guest::exec::ready_snapshot()?;
    IMAGE_BASE.get_or_init(|| snapshot.image_base);
    let callbacks: &[(&str, Callback)] = &[
        ("__elixir_random_bytes", random_callback),
        ("__elixir_hash", hash_callback),
        ("__elixir_aes_encrypt", encrypt_callback),
        ("__elixir_aes_decrypt", decrypt_callback),
        ("__elixir_aes_ctr", aes_ctr_callback),
        ("__elixir_zstd_compress_raw", zstd_compress_callback),
        ("__elixir_zstd_decompress_raw", zstd_decompress_callback),
        ("__elixir_blake2b_raw", blake2b_callback),
        ("__elixir_blake2s_raw", blake2s_callback),
        ("__elixir_crypto_pbkdf2_raw", pbkdf2_callback),
        ("__elixir_crypto_seal_keygen_raw", rsa_keygen_callback),
        ("__elixir_crypto_seal_encrypt_raw", rsa_encrypt_callback),
        ("__elixir_crypto_seal_decrypt_raw", rsa_decrypt_callback),
        ("__elixir_crypto_sign_keygen_raw", rsa_keygen_callback),
        ("__elixir_crypto_sign_create_raw", rsa_sign_callback),
        ("__elixir_crypto_sign_verify_raw", rsa_verify_callback),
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
