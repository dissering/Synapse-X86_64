//! The CLVM standard library: base, coroutine, task, table, math, string,
//! buffer, utf8, os, debug and bit32 libraries.
//!
//! Mirrors `CLVM/VM/src/stdlib_base.cpp` and `CLVM/VM/src/stdlib_str_ext.cpp`.
//! The C++ code registers `std::function` natives with pointer arguments; this
//! port uses function pointers plus captured callbacks over the arena-based
//! [`clvm_core::VMState`].

#![forbid(unsafe_code)]
#![deny(missing_docs)]

pub mod base;
pub mod helpers;
pub mod str_ext;

use clvm_core::VMState;

/// Open every standard library, mirroring `openStandardLibraries`.
pub fn open_standard_libraries(vm: &mut VMState) {
    base::open_base_and_core_libs(vm);
    str_ext::open_string_and_ext_libs(vm);
}
