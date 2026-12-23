//! Core value and garbage-collected object model for CLVM.
//!
//! This crate mirrors `CLVM/Common/include/clvm.hpp`,
//! `CLVM/VM/include/state.hpp` and `CLVM/VM/src/memory.cpp`: the same value
//! tags, GC object kinds, table engine, upvalue/closure/native/coroutine
//! shapes, incremental tri-color mark-and-sweep collector, string interner and
//! metatable helpers.
//!
//! The C++ runtime uses raw pointers into a `new`/`delete` heap. This port uses
//! a generational arena instead: [`GcRef`] is an index plus generation, so a
//! stale reference can never alias a freshly allocated object. Everything else
//! (colors, phases, weak tables, sweep order, accounting) follows the C++
//! implementation.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

pub mod error;
pub mod frame;
pub mod gc;
pub mod native;
pub mod numeric;
pub mod objects;
pub mod opcode;
pub mod proto;
pub mod state;
pub mod table;
pub mod upval;
pub mod value;

pub use error::{CallResult, CompileError, RuntimeErrorSignal, RuntimeYieldSignal, VmSignal};
pub use frame::{CallFrame, CoStatus, GCCoroutine, RelayKind};
pub use gc::{GCColor, GcData, GcHeader, GcKind, GcRef};
pub use native::{GCNative, NativeDyn, NativeFn, NativeFunc};
pub use objects::{GCBuffer, GCString, UserdataPayload, USERDATA};
pub use opcode::{opcode_name, Instruction, Op};
pub use proto::{GCProto, LocalDebugInfo, UpvalDesc};
pub use state::{
    format_number, GCPhase, SandboxConfig, TaskEntry, TaskSchedulerState, TempRootGuard, VMState,
};
pub use table::{GCTable, HashEntry};
pub use upval::{GCClosure, GCUpval};
pub use value::{value_hash, ValType, Value, ValueKey, Vec3};
