//! Bytecode wire format and disassembler for CLVM.
//!
//! This crate mirrors the serializer/deserializer from
//! `CLVM/VM/src/clvm_api.cpp` and the disassembler from
//! `CLVM/Compiler/src/clvm_compiler.cpp`. The wire format is byte-for-byte the
//! C++ format: a version byte, the `CLVM` magic, then a recursive prototype
//! record with little-endian integers.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

pub mod disasm;
pub mod wire;

pub use disasm::disassemble;
pub use wire::{
    deserialize, error_blob, is_bytecode, serialize, serialize_error, CLVM_BYTECODE_ERROR,
    CLVM_BYTECODE_MAGIC, CLVM_BYTECODE_VERSION,
};
