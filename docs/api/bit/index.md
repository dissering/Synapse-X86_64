---
title: "Bit"
---

# Bit

The 32-bit bit library (the LuaJIT-style `bit` table): wrapping arithmetic,
bitwise operations, rotates and shifts. Every operation works on the low 32
bits of its arguments, and results come back as signed 32-bit numbers.

## Reference

### Arithmetic

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `bit.badd` | `bit.badd(...: number): number` | Adds with 32-bit wrap-around. | existing |
| `bit.bsub` | `bit.bsub(...: number): number` | Subtracts with 32-bit wrap-around. | existing |
| `bit.bmul` | `bit.bmul(...: number): number` | Multiplies with 32-bit wrap-around. | existing |
| `bit.bdiv` | `bit.bdiv(...: number): number` | Divides with 32-bit wrap-around. | existing |

### Logical

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `bit.band` | `bit.band(...: number): number` | Bitwise AND. | existing |
| `bit.bor` | `bit.bor(...: number): number` | Bitwise OR. | existing |
| `bit.bxor` | `bit.bxor(...: number): number` | Bitwise XOR. | existing |
| `bit.bnot` | `bit.bnot(value: number): number` | Bitwise NOT. | existing |

### Shifts and rotation

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `bit.bswap` | `bit.bswap(value: number): number` | Reverses the byte order. | existing |
| `bit.ror` | `bit.ror(value: number, count: number): number` | Rotate right. | existing |
| `bit.rol` | `bit.rol(value: number, count: number): number` | Rotate left. | existing |
| `bit.lshift` | `bit.lshift(value: number, count: number): number` | Logical shift left. | existing |
| `bit.rshift` | `bit.rshift(value: number, count: number): number` | Logical shift right. | existing |
| `bit.arshift` | `bit.arshift(value: number, count: number): number` | Arithmetic shift right. | existing |

### Conversion

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `bit.tohex` | `bit.tohex(value: number): string` | Formats as eight hex digits. | existing |
| `bit.tobit` | `bit.tobit(value: number): number` | Normalizes to a signed 32-bit integer. | existing |

## Examples

### Combine and shift

```lua
print(bit.band(0xF0, 0x3C)) -- 48
print(bit.bor(0xF0, 0x0F)) -- 255
print(bit.bxor(0xFF, 0x0F)) -- 240
print(bit.lshift(1, 4)) -- 16
print(bit.rshift(0x100, 4)) -- 16
print(bit.bnot(0)) -- -1
```
