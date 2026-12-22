//! Call frames and coroutine objects, mirroring `clvm::CallFrame` and
//! `clvm::GCCoroutine`.

use std::mem::size_of;

use crate::gc::GcRef;
use crate::value::Value;

/// Operation completed when a relayed metamethod or hook call returns.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum RelayKind {
    /// No relay.
    #[default]
    None = 0,
    /// Store the returned value in the destination register.
    StoreValue,
    /// Store the truthiness of the returned value.
    StoreBool,
    /// Store the negated truthiness of the returned value.
    StoreBoolInvert,
    /// Store `not (a < b)`.
    StoreBoolNotLess,
    /// Store nothing.
    StoreNone,
    /// Concatenate the returned values.
    Concat,
    /// Resolve an iterator result.
    IterResolve,
    /// Debug hook finished.
    HookDone,
}

/// One interpreter call frame, mirroring `clvm::CallFrame`.
#[derive(Clone, Debug)]
pub struct CallFrame {
    /// Lua closure being run, if any.
    pub closure: Option<GcRef>,
    /// Native function being run, if any.
    pub native: Option<GcRef>,
    /// Index of R[0] in the thread stack.
    pub base: usize,
    /// Index of the callee in the thread stack.
    pub func_idx: usize,
    /// Destination register in the caller.
    pub ret_base: usize,
    /// Wanted result count (-1 multret).
    pub num_wanted: i32,
    /// Instruction pointer inside the closure code.
    pub pc: i32,
    /// Extra varargs for this frame.
    pub varargs: Vec<Value>,
    /// Last line reported to the debug hook.
    pub last_hook_line: i32,
    /// True for a pcall boundary frame.
    pub is_pcall_boundary: bool,
    /// True for a relay boundary frame.
    pub is_relay_boundary: bool,
    /// Handler installed by xpcall.
    pub xpcall_handler: Value,
    /// Pending relay operation.
    pub relay_kind: RelayKind,
    /// Destination register for a relayed result.
    pub relay_dest: usize,
    /// Saved stack top for a relayed operation.
    pub relay_saved_top: usize,
    /// First register of a relayed range.
    pub relay_first: usize,
    /// Last register of a relayed range.
    pub relay_last: usize,
    /// Index used by iterator relays.
    pub relay_index: usize,
    /// Accumulator used by concatenation relays.
    pub relay_acc: Value,
}

impl Default for CallFrame {
    fn default() -> Self {
        Self {
            closure: None,
            native: None,
            base: 0,
            func_idx: 0,
            ret_base: 0,
            num_wanted: -1,
            pc: 0,
            varargs: Vec::new(),
            last_hook_line: -1,
            is_pcall_boundary: false,
            is_relay_boundary: false,
            xpcall_handler: Value::Nil,
            relay_kind: RelayKind::None,
            relay_dest: 0,
            relay_saved_top: 0,
            relay_first: 0,
            relay_last: 0,
            relay_index: 0,
            relay_acc: Value::Nil,
        }
    }
}

/// Coroutine status, mirroring `clvm::CoStatus`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum CoStatus {
    /// Created but not started, or yielded.
    #[default]
    Suspended = 0,
    /// Currently executing.
    Running,
    /// Resumed another coroutine.
    Normal,
    /// Finished or failed.
    Dead,
}

/// Coroutine, mirroring `clvm::GCCoroutine`.
#[derive(Debug)]
pub struct GCCoroutine {
    /// Status.
    pub status: CoStatus,
    /// Value stack.
    pub stack: Vec<Value>,
    /// Top of the used stack.
    pub top: usize,
    /// Call frames, innermost last.
    pub frames: Vec<CallFrame>,
    /// Owner bound by the host; deliberately a weak GC reference.
    pub weak_owner: Value,
    /// Host-assigned identity.
    pub host_identity: Option<i32>,
    /// Head of the open-upvalue list.
    pub open_upvals: Option<GcRef>,
    /// Coroutine that resumed this one.
    pub caller: Option<GcRef>,
    /// Address override used by reflection-style APIs.
    pub native_address_override: usize,
    /// `coroutine.finally` handlers, LIFO.
    pub finally_callbacks: Vec<Value>,
    /// True when a yield is pending.
    pub yielded: bool,
    /// True when the coroutine was preempted.
    pub preempted: bool,
    /// Values transferred by the pending yield.
    pub yield_values: Vec<Value>,
    /// Expected destination register of the yield results.
    pub yield_expected_ret_base: i32,
    /// Expected result count of the yield.
    pub yield_expected_wanted: i32,
    /// True when the coroutine died with an error.
    pub has_error: bool,
    /// Error object of a failed coroutine.
    pub error_object: Value,
    /// Traceback of the last error.
    pub last_traceback: String,
    /// Method name bound for `__namecall`.
    pub namecall_method: Option<GcRef>,
}

impl GCCoroutine {
    /// New coroutine with the C++ initial 256-slot stack.
    pub fn new() -> Self {
        Self {
            status: CoStatus::Suspended,
            stack: vec![Value::Nil; 256],
            top: 0,
            frames: Vec::new(),
            weak_owner: Value::Nil,
            host_identity: None,
            open_upvals: None,
            caller: None,
            native_address_override: 0,
            finally_callbacks: Vec::new(),
            yielded: false,
            preempted: false,
            yield_values: Vec::new(),
            yield_expected_ret_base: 0,
            yield_expected_wanted: 0,
            has_error: false,
            error_object: Value::Nil,
            last_traceback: String::new(),
            namecall_method: None,
        }
    }

    /// Accounted heap size.
    pub fn mem_size(&self) -> usize {
        size_of::<GCCoroutine>()
            + self.stack.capacity() * size_of::<Value>()
            + self.frames.capacity() * size_of::<CallFrame>()
    }
}

impl Default for GCCoroutine {
    fn default() -> Self {
        Self::new()
    }
}
