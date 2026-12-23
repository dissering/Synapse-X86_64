# Syn V3 crypto

`syn.crypt` is the V3 crypto namespace; `syn.crypto` is the same table. It
carries codec helpers (`base64`, `hex`, `url`, `lz4`, `zstd`), random bytes and
keys, authenticated encryption, hashing, and the key-derivation, sealing and
signing sub-namespaces.

The table is also listed under [Syn](index.md); this page is only the crypto
part.

## Reference

### `syn.crypt` (V3 crypto)

| Member | Signature | Description | Status |
| --- | --- | --- | --- |
| `syn.crypt.base64` | `{encode, decode}` | Base64 helpers; also `base64encode`/`base64decode` and the `_` spellings. | existing |
| `syn.crypt.hex` | `hex.encode(data)`, `hex.decode(hex)` | Hex encoding and strict decoding. | existing |
| `syn.crypt.url` | `url.encode(text)`, `url.decode(text)` | URL percent-encoding. | existing |
| `syn.crypt.lz4` | `lz4.compress(data)`, `lz4.decompress(data, size)` | LZ4 shortcuts. | existing |
| `syn.crypt.zstd` | `zstd.compress(data, level?)`, `zstd.decompress(data)` | Zstandard shortcuts. | existing |
| `syn.crypt.generatebytes` | `generatebytes(size: number): string` | Base64 random bytes. | existing |
| `syn.crypt.generatekey` | `generatekey(): string` | Base64 32-byte key. | existing |
| `syn.crypt.random` | `random(size: number): string` | Raw random bytes, 0-1024. | existing |
| `syn.crypt.encrypt` | `encrypt(data: string, key: string, additionalData?: string): string` | Authenticated encryption. | existing |
| `syn.crypt.decrypt` | `decrypt(ciphertext: string, key: string, additionalData?: string): string` | Inverse of `syn.crypt.encrypt`. | existing |
| `syn.crypt.hash` | `hash(data: string, key?: string): string` | BLAKE2b-256, optionally keyed. | existing |
| `syn.crypt.hmac` | `hmac(data: string, key: string): string` | Base64 HMAC-SHA256. | existing |
| `syn.crypt.derive.key` | `derive.key(length: number, key: string, idOrSubkey: (string \| number), context?: string): string` | Key derivation, 1-1024 bytes. | existing |
| `syn.crypt.derive.password` | `derive.password(length: number, password: string, salt: string, modeOrOps: (string \| number), memLimit?: number): string` | PBKDF2 from a password and 16-byte salt. | existing |
| `syn.crypt.user` | `user.encrypt(data, mode, key?)`, `user.decrypt(ciphertext, key?)`, `user.sign(data)`, `user.verify(data, signature)` | Machine/account-bound encryption and signatures; `user.prompt.*` are yielding variants. | existing |
| `syn.crypt.seal` | `seal.keygen()`, `seal.derive(key)`, `seal.encrypt(data, publicKey)`, `seal.decrypt(data, publicKey, secretKey)` | Public-key sealing. | existing |
| `syn.crypt.sign` | `sign.keygen()`, `sign.derive(key)`, `sign.create(data, secretKey)`, `sign.open(data, publicKey)`, `sign.detached.create(data, secretKey)`, `sign.detached.verify(data, signature, publicKey)` | Signed envelopes and detached signatures. | existing |

## Examples

### Hash and seal

```lua
local digest = syn.crypt.hash("hello")
print(#digest > 0)

local public_key, secret_key = syn.crypt.seal.keygen()
local sealed = syn.crypt.seal.encrypt("secret", public_key)
print(syn.crypt.seal.decrypt(sealed, public_key, secret_key))
```

## Notes

`syn.crypt.user.*` is machine/account-bound; the `user.prompt.*` variants yield.
`derive.key` and `derive.password` take explicit output lengths and are bounded
(1-1024 bytes for key derivation).
