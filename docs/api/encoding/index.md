---
title: "Encoding"
---

# Encoding

The codec functions as their own category view. They are the same
registrations listed in [Crypt](../crypt/index.md): base64 on the global and
`crypt.base64` / `base64` tables, LZ4 and Zstandard on both the globals and the
crypt tables.

## Reference

### Codec view

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `base64encode` | `base64encode(data: string): string` | Base64 encode. Also `crypt.base64encode`, `crypt.base64.encode`, `base64.encode`, `base64_encode`. | existing |
| `base64decode` | `base64decode(data: string): string` | Base64 decode. Also `crypt.base64decode`, `crypt.base64.decode`, `base64.decode`, `base64_decode`. | existing |
| `lz4compress` | `lz4compress(data: string): string` | LZ4 compress. | existing |
| `lz4decompress` | `lz4decompress(data: string, size: number): string` | LZ4 decompress to a known size. | existing |
| `zstdcompress` | `zstdcompress(data: string, level?: number): string` | Zstandard compress. | existing |
| `zstddecompress` | `zstddecompress(data: string): string` | Zstandard decompress. | existing |

## Examples

### Round-trip a codec

```lua
local encoded = base64encode("hello")
print(encoded) -- aGVsbG8=
print(base64decode(encoded)) -- hello

local packed = zstdcompress(string.rep("x", 1024))
print(#zstddecompress(packed)) -- 1024
```

## See also

- [Crypt](../crypt/index.md)
