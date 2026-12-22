//! Upvalues and closures, mirroring `clvm::GCUpval` and `clvm::GCClosure`.

use std::mem::size_of;

use crate::gc::GcRef;
use crate::value::Value;

/// Upvalue cell, mirroring `clvm::GCUpval`.
///
/// The C++ object stores a `Value*` that aliases a coroutine stack slot while
/// open. Rust cannot alias across owners, so an open upvalue records its owner
/// thread and slot index, and [`crate::state::VMState`] mediates reads/writes.
#[derive(Clone, Copy, Debug, Default)]
pub struct GCUpval {
    /// Coroutine whose stack slot is captured while open.
    pub owner_thread: Option<GcRef>,
    /// Captured stack index while open.
    pub stack_index: usize,
    /// Value stored once closed.
    pub closed_value: Value,
    /// True while the upvalue aliases a live stack slot.
    pub is_open: bool,
    /// Next open upvalue in the owning coroutine (descending stack index).
    pub next_open: Option<GcRef>,
}

impl GCUpval {
    /// A closed upvalue holding `nil`, like the C++ constructor.
    pub fn new() -> Self {
        Self::default()
    }

    /// True while the upvalue aliases a stack slot.
    pub fn is_open(&self) -> bool {
        self.is_open
    }

    /// Accounted heap size.
    pub fn mem_size(&self) -> usize {
        size_of::<GCUpval>()
    }
}

/// Closure, mirroring `clvm::GCClosure`.
#[derive(Debug, Default)]
pub struct GCClosure {
    /// Prototype.
    pub proto: Option<GcRef>,
    /// Environment table.
    pub env: Option<GcRef>,
    /// Captured upvalues (`nullptr` entries while unbound).
    pub upvals: Vec<Option<GcRef>>,
    /// Target used by hook wrappers.
    pub hook_target: Value,
}

impl GCClosure {
    /// Build a closure for `proto` in `env`, sizing the upvalue vector from the
    /// prototype descriptor list.
    pub fn new(proto: Option<GcRef>, env: Option<GcRef>, upval_count: usize) -> Self {
        Self {
            proto,
            env,
            upvals: vec![None; upval_count],
            hook_target: Value::Nil,
        }
    }

    /// Accounted heap size.
    pub fn mem_size(&self) -> usize {
        size_of::<GCClosure>() + self.upvals.capacity() * size_of::<Option<GcRef>>()
    }
}
