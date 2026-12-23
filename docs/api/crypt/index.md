---
title: "Crypt"
---

# Crypt

Hashing, HMAC, randomness and AES through the `crypt` table. The codec
functions (base64, LZ4, Zstandard) are registered on the same tables and have
their own category view under [Encoding](../encoding/index.md).

Algorithms are chosen by name, both through the fixed helpers (`crypt.hash`,
`crypt.hmac`) and the explicit `crypt.custom.*` forms.

## Reference

### Codecs

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `base64encode` | `base64encode(data: string): string` | Base64 encode. Also `crypt.base64encode`, `crypt.base64.encode`, `base64.encode`, `base64_encode`. | existing |
| `base64decode` | `base64decode(data: string): string` | Base64 decode. Also `crypt.base64decode`, `crypt.base64.decode`, `base64.decode`, `base64_decode`. | existing |
| `lz4compress` | `lz4compress(data: string): string` | LZ4 compress. | existing |
| `lz4decompress` | `lz4decompress(data: string, size: number): string` | LZ4 decompress to a known size. | existing |
| `zstdcompress` | `zstdcompress(data: string, level?: number): string` | Zstandard compress. | existing |
| `zstddecompress` | `zstddecompress(data: string): string` | Zstandard decompress. | existing |

### Hashing

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `crypt.hash` | `crypt.hash(data: string, algorithm?: string): string` | Hex digest (default SHA-384). | existing |
| `crypt.hmac` | `crypt.hmac(key: string, text: string, algorithm?: string): string` | Base64 HMAC (default SHA-256). | existing |
| `crypt.custom.hash` | `crypt.custom.hash(algorithm: string, data: string): string` | Hash with an explicitly named algorithm. | existing |
| `crypt.custom.hmac` | `crypt.custom.hmac(algorithm: string, data: string, key: string): string` | HMAC with an explicitly named algorithm. | existing |

### Random

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `crypt.generatebytes` | `crypt.generatebytes(size: number): string` | Base64 of `size` random bytes. | existing |
| `crypt.generatekey` | `crypt.generatekey(): string` | Base64 of 32 random bytes. | existing |
| `crypt.random` | `crypt.random(size: number): string` | Raw random bytes, size 0-1024. | existing |

### Encryption

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `crypt.encrypt` | `crypt.encrypt(data: string, key: string, iv?: string, mode?: string): (string, string)` | AES-CBC (default) or AES-CTR; returns ciphertext and IV, both base64. | existing |
| `crypt.decrypt` | `crypt.decrypt(data: string, key: string, iv: string, mode?: string): string` | Inverse of `crypt.encrypt`; CBC/CTR only. | partial |
| `crypt.custom.encrypt` | `crypt.custom.encrypt(cipher: string, data: string, key: string, iv: string): string` | Cipher by name (`aes-cbc`, `aes-gcm`, `bf-cbc`, ...); returns base64. | existing |
| `crypt.custom.decrypt` | `crypt.custom.decrypt(cipher: string, data: string, key: string, iv: string): string` | Inverse of `crypt.custom.encrypt`. | existing |

**partial** marks a function that is registered but whose contract differs from the documented one; the difference is stated in its description.

## Examples

### Hash, encrypt, decrypt

```lua
print(crypt.hash("hello")) -- SHA-384 hex by default
print(crypt.hmac("key", "hello")) -- base64 HMAC-SHA256

local key = crypt.generatekey()
local ciphertext, iv = crypt.encrypt("secret", key)
print(crypt.decrypt(ciphertext, key, iv)) -- secret
```

## Notes

`crypt.decrypt` is **partial**: CBC and CTR are accepted here, while GCM raises
a bad-tag error in the documented form (GCM is available under
`crypt.custom`). `crypt.random` caps its size at 1024 bytes.

## See also

- [Encoding](../encoding/index.md)
- [Syn V3 crypto](../syn/crypt.md)
