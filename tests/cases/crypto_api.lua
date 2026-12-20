
local passed, failed = 0, 0
local function check(name, condition, detail)
    if condition then passed += 1 else failed += 1; print("FAIL " .. name .. " " .. tostring(detail or "")) end
end
local pack = table.pack
local env = { syn = {} }
function getgenv() return env end
local native_random_counter = 0
function __elixir_random_bytes(size)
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
function __elixir_hash(data, algorithm)
    if type(data) ~= "string" or type(algorithm) ~= "string" then return nil, "bad hash args" end
    local size = digest_sizes[algorithm]
    if not size then return nil, "unsupported hash" end
    return to_hex(bytes_for_key(algorithm .. "\0" .. data, 7, size))
end
function __elixir_blake2b_raw(data, key, outlen)
    if type(data) ~= "string" or type(key) ~= "string" or type(outlen) ~= "number" then return nil, "bad blake args" end
    return bytes_for_key("b2b\0" .. data .. "\0" .. key, 17, outlen)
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
function __elixir_aes_ctr(data, key, iv) return xor_stream(data, key, iv) end
function __elixir_aes_encrypt(data, key, iv) return "\1" .. xor_stream(data, key .. "e", iv) end
function __elixir_aes_decrypt(data, key, iv)
    if string.sub(data, 1, 1) ~= "\1" then return nil, "bad cbc" end
    return xor_stream(string.sub(data, 2), key .. "e", iv)
end
function __elixir_crypto_pbkdf2_raw(password, salt, iterations, length)
    if type(password) ~= "string" or type(salt) ~= "string" then return nil, "bad pbkdf args" end
    return bytes_for_key("pbkdf\0" .. password .. "\0" .. salt .. "\0" .. tostring(iterations), 23, length)
end
local rsa_counter = 0
function __elixir_crypto_seal_keygen_raw()
    rsa_counter += 1
    return "PUB" .. tostring(rsa_counter), "SEC" .. tostring(rsa_counter)
end
function __elixir_crypto_seal_encrypt_raw(public_blob, data)
    if type(public_blob) ~= "string" or type(data) ~= "string" or string.sub(public_blob, 1, 3) ~= "PUB" then return nil, "bad public key" end
    return "E|" .. public_blob .. "|" .. data
end
function __elixir_crypto_seal_decrypt_raw(secret_blob, encrypted)
    if type(secret_blob) ~= "string" or type(encrypted) ~= "string" or string.sub(secret_blob, 1, 3) ~= "SEC" then return nil, "bad secret key" end
    local pub, data = string.match(encrypted, "^E|([^|]+)|(.*)$")
    if not pub or string.sub(pub, 4) ~= string.sub(secret_blob, 4) then return nil, "key mismatch" end
    return data
end
function __elixir_crypto_sign_keygen_raw()
    rsa_counter += 1
    return "SPUB" .. tostring(rsa_counter), "SSEC" .. tostring(rsa_counter)
end
function __elixir_crypto_sign_create_raw(data, secret_blob)
    if type(data) ~= "string" or type(secret_blob) ~= "string" or string.sub(secret_blob, 1, 4) ~= "SSEC" then return nil, "bad signing key" end
    return "SIG|" .. string.sub(secret_blob, 5) .. "|" .. data
end
function __elixir_crypto_sign_verify_raw(data, signature, public_blob)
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

-- @@INSERT_CRYPTO_WRAPPER@@


local syn_crypt = rawget(env, "syn").crypt
check("syn.crypt alias", syn_crypt == rawget(env, "syn").crypto and type(syn_crypt) == "table")
check("v3 table", syn_crypt == rawget(env, "__elixir_v3_crypt"))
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
