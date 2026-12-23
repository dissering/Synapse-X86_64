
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
