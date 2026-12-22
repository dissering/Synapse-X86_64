//! The CLVM virtual machine: interpreter, metamethods, coroutines and host API.
//!
//! This crate mirrors `CLVM/VM/src/vm.cpp`, `CLVM/VM/src/clvm_api.cpp` and
//! `CLVM/VM/src/host_api.cpp` on top of the `clvm-core` object model.

#![forbid(unsafe_code)]
#![deny(missing_docs)]
// Call frames and relay records mirror the C++ imperative field fill; forcing
// struct literals for every site would obscure the one-to-one port.
#![allow(clippy::field_reassign_with_default)]

pub mod api;
pub mod host_api;
pub mod vm;

pub use api::{
    compile_to_bytecode, deserialize_bytecode, execute_bytecode, load_bytecode_chunk,
    serialize_bytecode, CompileOptions, HostVM,
};
pub use host_api::{HostCallback, HostContext};
pub use vm::{CallResultExt, VmResult, VmSignalExt, VM};
