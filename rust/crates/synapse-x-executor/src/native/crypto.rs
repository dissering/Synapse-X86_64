                                                       

use std::arch::asm;
use std::ffi::{c_char, CString};
use std::io::Read;
use std::ptr::{null, null_mut};
use std::sync::OnceLock;
use sha3::{Digest, Sha3_224, Sha3_256, Sha3_512};

use guest;
use guest::layout::{LS_BASE, LS_TOP, TAG_NUMBER, TAG_STRING, TSTRING_DATA, TSTRING_LEN, TVALUE_STRIDE};
use guest::memory::{read_ptr, read_u32, read_window, write_ptr, write_raw};

const PUSH_CCLOSURE_RVA: usize = 0x236_554f;
const SET_FIELD_RVA: usize = 0x236_4694;
const PUSH_LSTRING_RVA: usize = 0x236_4f3d;
const LUA_GLOBALSINDEX: i32 = -10002;
const MAX_INPUT: usize = 4 * 1024 * 1024;
const BCRYPT_USE_SYSTEM_PREFERRED_RNG: u32 = 2;
const BCRYPT_BLOCK_PADDING: u32 = 1;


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
    fn BCryptEncrypt(key: usize, input: *const u8, length: u32, padding_info: usize, iv: *mut u8, iv_len: u32, output: *mut u8, output_len: u32, result: *mut u32, flags: u32) -> i32;
    fn BCryptDecrypt(key: usize, input: *const u8, length: u32, padding_info: usize, iv: *mut u8, iv_len: u32, output: *mut u8, output_len: u32, result: *mut u32, flags: u32) -> i32;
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

pub(crate) fn hash_bytes(data: &[u8], name: &str) -> Result<String, String> {
    let sha3 = match name.to_ascii_lowercase().as_str() {
        "sha3-224" => Some(Sha3_224::digest(data).to_vec()),
        "sha3-256" => Some(Sha3_256::digest(data).to_vec()),
        "sha3-512" => Some(Sha3_512::digest(data).to_vec()),
        _ => None,
    };
    if let Some(bytes) = sha3 {
        return Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect());
    }
    let canonical = match name.to_ascii_lowercase().as_str() {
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
                BCryptEncrypt(handle, input.as_ptr(), input.len() as u32, 0, iv.as_mut_ptr(), iv.len() as u32, output, output_len, written, BCRYPT_BLOCK_PADDING)
            } else {
                BCryptDecrypt(handle, input.as_ptr(), input.len() as u32, 0, iv.as_mut_ptr(), iv.len() as u32, output, output_len, written, BCRYPT_BLOCK_PADDING)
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

fn rotl8(value: u8, amount: u32) -> u8 { (value << amount) | (value >> (8 - amount)) }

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
    for round in 1..15 {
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
        for index in 0..16 { state[index] ^= keys[round][index]; }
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

            
           
                 

                                                                            
                                                                              
                       
                                                            
                                                    
                                                             
                                                       
                                                                 
                                                                                                                      
                                                            
                                                                                                  
                                                                      
                                                                                                    
                                                         
                                                    
     

           
                                        
                                                                  
                                                         
                                                                               
                                                                                                  
                             
                                                                                                                                                  
                                       
          
                                                              
                
                                        
                                      
                                 
                                                                                                                       
                                                                                       
                            
                                                         
                                                                               
                                                                                          
              
                              
                                              
                                                            
         
     

           
                                              
                                                               
                                                      
                             
                            
                                                  
                                                            
                                                                                 
                                                                
                                                                                         
         
                                                                  
                                                                  
                                                                  
                                                         
                                                           
                                                                                
                                                         
                                                                                                                                                
     
           
                                            
                                                                                                      
                                                        
                                                          
                                                                                
                                                                                                       
                                                                              
         
                                            
                                           
                                                                    
                                                                             
     
 
