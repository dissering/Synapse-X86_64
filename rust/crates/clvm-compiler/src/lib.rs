//! Scope resolution, constant folding and bytecode generation for CLVM.
//!
//! Mirrors `CLVM/Bytecode/src/resolver.cpp` and
//! `CLVM/Compiler/src/clvm_compiler.cpp` on top of the `clvm-parser` AST and
//! the `clvm-core` object model.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

pub mod compiler;
pub mod fold;
pub mod resolver;

pub use compiler::BytecodeCompiler;
pub use resolver::ScopeResolver;
