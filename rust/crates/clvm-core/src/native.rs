//! Native functions, mirroring `clvm::GCNative` and `NativeFn`.

use std::mem::size_of;
use std::rc::Rc;

use crate::error::RuntimeErrorSignal;
use crate::gc::GcRef;
use crate::state::VMState;
use crate::value::Value;

/// Signature of a native function.
///
/// `base` is the absolute stack index of the first argument; results are
/// pushed at the coroutine top and the returned count reports how many. The
/// C++ signature is `int(VMState*, GCCoroutine*, int nargs, Value* base)`; the
/// coroutine is passed as a handle and the raw base pointer becomes an index.
pub type NativeFn = fn(&mut VMState, GcRef, i32, usize) -> Result<i32, RuntimeErrorSignal>;

/// Capturing host callback with the same calling convention as [`NativeFn`].
pub type NativeDyn = Rc<dyn Fn(&mut VMState, GcRef, i32, usize) -> Result<i32, RuntimeErrorSignal>>;

/// Stored implementation of a native function.
#[derive(Clone)]
pub enum NativeFunc {
    /// Plain function pointer.
    Plain(NativeFn),
    /// Capturing host callback.
    Dynamic(NativeDyn),
}

impl std::fmt::Debug for NativeFunc {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            NativeFunc::Plain(_) => f.write_str("NativeFunc::Plain"),
            NativeFunc::Dynamic(_) => f.write_str("NativeFunc::Dynamic"),
        }
    }
}

/// Native function object, mirroring `clvm::GCNative`.
#[derive(Debug)]
pub struct GCNative {
    /// Diagnostic name.
    pub name: String,
    /// Implementation.
    pub func: NativeFunc,
    /// Lua-visible upvalues.
    pub upvals: Vec<Value>,
    /// Hidden captures kept alive for the implementation.
    pub captures: Vec<Value>,
    /// Target used by hook wrappers.
    pub hook_target: Value,
    /// Address override used by reflection-style APIs.
    pub native_address_override: usize,
}

impl GCNative {
    /// Build a native object around a plain function.
    pub fn new(name: impl Into<String>, func: NativeFn) -> Self {
        Self {
            name: name.into(),
            func: NativeFunc::Plain(func),
            upvals: Vec::new(),
            captures: Vec::new(),
            hook_target: Value::Nil,
            native_address_override: 0,
        }
    }

    /// Build a native object around a capturing callback.
    pub fn dynamic(name: impl Into<String>, func: NativeDyn) -> Self {
        Self {
            name: name.into(),
            func: NativeFunc::Dynamic(func),
            upvals: Vec::new(),
            captures: Vec::new(),
            hook_target: Value::Nil,
            native_address_override: 0,
        }
    }

    /// Accounted heap size.
    pub fn mem_size(&self) -> usize {
        size_of::<GCNative>()
            + self.name.capacity()
            + (self.upvals.capacity() + self.captures.capacity()) * size_of::<Value>()
    }
}
