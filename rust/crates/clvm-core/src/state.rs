//! VM state, heap, string interner and incremental mark-and-sweep collector,
//! mirroring `clvm::VMState` from `state.hpp` and `memory.cpp`.

use std::collections::{HashMap, HashSet};
use std::mem::size_of;

use crate::error::RuntimeErrorSignal;
use crate::frame::{CoStatus, GCCoroutine};
use crate::gc::{GCColor, GcData, GcHeader, GcKind, GcRef};
use crate::native::{GCNative, NativeFunc};
use crate::objects::{GCBuffer, GCString, UserdataPayload, USERDATA};
use crate::proto::GCProto;
use crate::table::GCTable;
use crate::upval::{GCClosure, GCUpval};
use crate::value::Value;

/// Collector phase, mirroring `clvm::GCPhase`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum GCPhase {
    /// No cycle in progress.
    #[default]
    Idle = 0,
    /// Marking through the gray stack.
    Propagate,
    /// Weak table clearing and atomic re-mark.
    WeakTables,
    /// Sweeping white objects.
    Sweep,
}

/// Resource limits for sandboxed execution, mirroring `clvm::SandboxConfig`.
#[derive(Clone, Copy, Debug, Default)]
pub struct SandboxConfig {
    /// Maximum executed instructions (0 = unlimited).
    pub instruction_limit: u64,
    /// Instructions executed so far.
    pub instructions_executed: u64,
    /// Cooperative time-slice limit (0 = unlimited).
    pub slice_limit: u64,
    /// Slice work executed so far.
    pub slice_executed: u64,
    /// Maximum live heap bytes (0 = unlimited).
    pub memory_limit_bytes: usize,
}

/// One scheduled task, mirroring `clvm::TaskEntry`.
#[derive(Clone, Debug)]
pub struct TaskEntry {
    /// Coroutine to resume.
    pub thread: Option<GcRef>,
    /// Arguments for the resume.
    pub args: Vec<Value>,
    /// Due time on the scheduler clock.
    pub due: f64,
    /// Time the task started waiting.
    pub wait_start: f64,
    /// FIFO sequence number.
    pub sequence: u64,
    /// True while the task waits on a delay.
    pub waiting: bool,
}

/// Task scheduler state, mirroring `clvm::TaskSchedulerState`.
#[derive(Clone, Debug, Default)]
pub struct TaskSchedulerState {
    /// Scheduler clock.
    pub now: f64,
    /// Next FIFO sequence number.
    pub next_sequence: u64,
    /// Pending tasks.
    pub queue: Vec<TaskEntry>,
}

/// One arena slot.
#[derive(Debug)]
struct GcSlot {
    generation: u32,
    object: Option<GcBox>,
}

/// Header plus payload of one heap object.
#[derive(Debug)]
struct GcBox {
    header: GcHeader,
    data: GcData,
}

/// Output sink used by `print`.
pub type PrintSink = Box<dyn FnMut(&str)>;

/// The VM state: heap, roots, collector and shared runtime tables.
///
/// Mirrors `clvm::VMState`. The C++ intrusive pointer list becomes an arena
/// linked through [`GcHeader::next`]; handles carry a generation so a stale
/// reference can never alias a new object.
pub struct VMState {
    slots: Vec<GcSlot>,
    free_slots: Vec<u32>,

    /// Head of the all-objects list.
    pub all_objects: Option<GcRef>,
    /// Number of live objects.
    pub object_count: usize,
    /// Accounted live bytes.
    pub bytes_allocated: usize,
    /// Threshold for the next collection.
    pub next_gc_threshold: usize,
    /// Work units per incremental step.
    pub gc_step_work_budget: usize,

    /// Collector phase.
    pub gc_phase: GCPhase,
    /// Current white color.
    pub current_white: GCColor,
    /// Gray stack.
    pub gray_stack: Vec<GcRef>,
    /// Tables with weak keys or values.
    pub weak_tables: Vec<GcRef>,
    /// All coroutines.
    pub coroutines: Vec<GcRef>,
    /// Sweep cursor: next candidate object.
    sweep_next: Option<GcRef>,
    /// Sweep cursor: previously kept object.
    sweep_prev: Option<GcRef>,
    /// Whether the collector may run.
    pub gc_enabled: bool,
    /// Reentrancy guard.
    pub in_gc: bool,

    /// String intern pool.
    pub string_pool: HashMap<Vec<u8>, GcRef>,

    /// Global environment.
    pub globals: Option<GcRef>,
    /// Registry table.
    pub registry: Option<GcRef>,

    /// Shared string metatable.
    pub string_metatable: Option<GcRef>,
    /// Shared number metatable.
    pub number_metatable: Option<GcRef>,
    /// Shared boolean metatable.
    pub boolean_metatable: Option<GcRef>,
    /// Shared vector metatable.
    pub vector_metatable: Option<GcRef>,
    /// Shared buffer metatable.
    pub buffer_metatable: Option<GcRef>,
    /// Shared coroutine metatable.
    pub coroutine_metatable: Option<GcRef>,
    /// Shared function metatable.
    pub function_metatable: Option<GcRef>,

    /// Cached `__index`.
    pub tm_index: Option<GcRef>,
    /// Cached `__newindex`.
    pub tm_new_index: Option<GcRef>,
    /// Cached `__call`.
    pub tm_call: Option<GcRef>,
    /// Cached `__eq`.
    pub tm_eq: Option<GcRef>,
    /// Cached `__lt`.
    pub tm_lt: Option<GcRef>,
    /// Cached `__le`.
    pub tm_le: Option<GcRef>,
    /// Cached `__add`.
    pub tm_add: Option<GcRef>,
    /// Cached `__sub`.
    pub tm_sub: Option<GcRef>,
    /// Cached `__mul`.
    pub tm_mul: Option<GcRef>,
    /// Cached `__div`.
    pub tm_div: Option<GcRef>,
    /// Cached `__idiv`.
    pub tm_idiv: Option<GcRef>,
    /// Cached `__mod`.
    pub tm_mod: Option<GcRef>,
    /// Cached `__pow`.
    pub tm_pow: Option<GcRef>,
    /// Cached `__unm`.
    pub tm_unm: Option<GcRef>,
    /// Cached `__len`.
    pub tm_len: Option<GcRef>,
    /// Cached `__concat`.
    pub tm_concat: Option<GcRef>,
    /// Cached `__tostring`.
    pub tm_to_string: Option<GcRef>,
    /// Cached `__metatable`.
    pub tm_metatable: Option<GcRef>,
    /// Cached `__mode`.
    pub tm_mode: Option<GcRef>,
    /// Cached `__iter`.
    pub tm_iter: Option<GcRef>,
    /// Cached `__namecall`.
    pub tm_namecall: Option<GcRef>,

    /// Main coroutine.
    pub main_thread: Option<GcRef>,
    /// Currently running coroutine.
    pub current_thread: Option<GcRef>,

    /// Temporary GC roots.
    pub temp_roots: Vec<GcRef>,

    /// Scheduler state.
    pub tasks: TaskSchedulerState,

    /// Debug hook function.
    pub debug_hook_fn: Value,
    /// Debug hook mask.
    pub debug_hook_mask: String,
    /// Debug hook count.
    pub debug_hook_count: i32,
    /// Debug hook counter.
    pub debug_hook_counter: i32,
    /// True while a hook runs.
    pub in_debug_hook: bool,

    /// Sandbox configuration.
    pub sandbox: SandboxConfig,
    /// Output sink used by `print`.
    pub print_sink: Option<PrintSink>,
    /// Random generator state.
    pub rng_state: u64,
    /// Random generator increment.
    pub rng_inc: u64,

    /// First deferred runtime error raised outside a `Result` path.
    pub pending_error: Option<RuntimeErrorSignal>,
}

impl std::fmt::Debug for VMState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VMState")
            .field("object_count", &self.object_count)
            .field("bytes_allocated", &self.bytes_allocated)
            .field("gc_phase", &self.gc_phase)
            .finish_non_exhaustive()
    }
}

impl Default for VMState {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for VMState {
    fn drop(&mut self) {
        self.gc_enabled = false;
        self.slots.clear();
        self.string_pool.clear();
    }
}

impl VMState {
    /// Build the state and its core tables, exactly like the C++ constructor.
    pub fn new() -> Self {
        let mut vm = Self {
            slots: Vec::new(),
            free_slots: Vec::new(),
            all_objects: None,
            object_count: 0,
            bytes_allocated: 0,
            next_gc_threshold: 256 * 1024,
            gc_step_work_budget: 256,
            gc_phase: GCPhase::Idle,
            current_white: GCColor::White0,
            gray_stack: Vec::new(),
            weak_tables: Vec::new(),
            coroutines: Vec::new(),
            sweep_next: None,
            sweep_prev: None,
            gc_enabled: false,
            in_gc: false,
            string_pool: HashMap::new(),
            globals: None,
            registry: None,
            string_metatable: None,
            number_metatable: None,
            boolean_metatable: None,
            vector_metatable: None,
            buffer_metatable: None,
            coroutine_metatable: None,
            function_metatable: None,
            tm_index: None,
            tm_new_index: None,
            tm_call: None,
            tm_eq: None,
            tm_lt: None,
            tm_le: None,
            tm_add: None,
            tm_sub: None,
            tm_mul: None,
            tm_div: None,
            tm_idiv: None,
            tm_mod: None,
            tm_pow: None,
            tm_unm: None,
            tm_len: None,
            tm_concat: None,
            tm_to_string: None,
            tm_metatable: None,
            tm_mode: None,
            tm_iter: None,
            tm_namecall: None,
            main_thread: None,
            current_thread: None,
            temp_roots: Vec::new(),
            tasks: TaskSchedulerState::default(),
            debug_hook_fn: Value::Nil,
            debug_hook_mask: String::new(),
            debug_hook_count: 0,
            debug_hook_counter: 0,
            in_debug_hook: false,
            sandbox: SandboxConfig::default(),
            print_sink: None,
            rng_state: 0x853c_49e6_748f_ea9b,
            rng_inc: 0xda3e_39cb_94b9_5bdb,
            pending_error: None,
        };

        vm.globals = Some(vm.new_table(0, 64));
        vm.registry = Some(vm.new_table(0, 16));
        vm.string_metatable = Some(vm.new_table(0, 4));

        vm.tm_index = Some(vm.intern_name("__index"));
        vm.tm_new_index = Some(vm.intern_name("__newindex"));
        vm.tm_call = Some(vm.intern_name("__call"));
        vm.tm_eq = Some(vm.intern_name("__eq"));
        vm.tm_lt = Some(vm.intern_name("__lt"));
        vm.tm_le = Some(vm.intern_name("__le"));
        vm.tm_add = Some(vm.intern_name("__add"));
        vm.tm_sub = Some(vm.intern_name("__sub"));
        vm.tm_mul = Some(vm.intern_name("__mul"));
        vm.tm_div = Some(vm.intern_name("__div"));
        vm.tm_idiv = Some(vm.intern_name("__idiv"));
        vm.tm_mod = Some(vm.intern_name("__mod"));
        vm.tm_pow = Some(vm.intern_name("__pow"));
        vm.tm_unm = Some(vm.intern_name("__unm"));
        vm.tm_len = Some(vm.intern_name("__len"));
        vm.tm_concat = Some(vm.intern_name("__concat"));
        vm.tm_to_string = Some(vm.intern_name("__tostring"));
        vm.tm_metatable = Some(vm.intern_name("__metatable"));
        vm.tm_mode = Some(vm.intern_name("__mode"));
        vm.tm_iter = Some(vm.intern_name("__iter"));
        vm.tm_namecall = Some(vm.intern_name("__namecall"));

        // Pin the cached metamethod names; they are never collected.
        for tm in vm.cached_metamethod_names() {
            if let Some(header) = vm.header_mut(tm) {
                header.color = GCColor::Fixed;
            }
        }

        let main = vm.new_coroutine();
        if let Some(co) = vm.coroutine_mut(main) {
            co.status = CoStatus::Running;
        }
        vm.main_thread = Some(main);
        vm.current_thread = Some(main);

        vm.gc_enabled = true;
        vm
    }

    fn cached_metamethod_names(&self) -> Vec<GcRef> {
        [
            self.tm_index,
            self.tm_new_index,
            self.tm_call,
            self.tm_eq,
            self.tm_lt,
            self.tm_le,
            self.tm_add,
            self.tm_sub,
            self.tm_mul,
            self.tm_div,
            self.tm_idiv,
            self.tm_mod,
            self.tm_pow,
            self.tm_unm,
            self.tm_len,
            self.tm_concat,
            self.tm_to_string,
            self.tm_metatable,
            self.tm_mode,
            self.tm_iter,
            self.tm_namecall,
        ]
        .into_iter()
        .flatten()
        .collect()
    }

    /// Intern a UTF-8 name, used during construction.
    fn intern_name(&mut self, name: &str) -> GcRef {
        self.intern_string(name.as_bytes())
    }

    // ========================================================================
    // Heap access
    // ========================================================================

    fn slot(&self, r: GcRef) -> Option<&GcSlot> {
        let slot = self.slots.get(r.index() as usize)?;
        if slot.generation != r.generation() {
            return None;
        }
        slot.object.as_ref()?;
        Some(slot)
    }

    fn slot_mut(&mut self, r: GcRef) -> Option<&mut GcSlot> {
        let slot = self.slots.get_mut(r.index() as usize)?;
        if slot.generation != r.generation() || slot.object.is_none() {
            return None;
        }
        Some(slot)
    }

    /// Resolve a handle to its object.
    pub fn resolve(&self, r: GcRef) -> Option<&GcData> {
        self.slot(r)
            .and_then(|s| s.object.as_ref())
            .map(|b| &b.data)
    }

    /// Resolve a handle to its object, mutably.
    pub fn resolve_mut(&mut self, r: GcRef) -> Option<&mut GcData> {
        self.slot_mut(r)
            .and_then(|s| s.object.as_mut())
            .map(|b| &mut b.data)
    }

    /// True when the handle still refers to a live object.
    pub fn is_alive(&self, r: GcRef) -> bool {
        self.resolve(r).is_some()
    }

    /// Kind of the referenced object.
    pub fn kind_of(&self, r: GcRef) -> Option<GcKind> {
        self.resolve(r).map(GcData::kind)
    }

    /// Header of the referenced object.
    pub fn header(&self, r: GcRef) -> Option<GcHeader> {
        self.slot(r)
            .and_then(|s| s.object.as_ref())
            .map(|b| b.header)
    }

    /// Header of the referenced object, mutably.
    pub fn header_mut(&mut self, r: GcRef) -> Option<&mut GcHeader> {
        self.slot_mut(r)
            .and_then(|s| s.object.as_mut())
            .map(|b| &mut b.header)
    }

    /// Table behind a handle.
    pub fn table(&self, r: GcRef) -> Option<&GCTable> {
        match self.resolve(r) {
            Some(GcData::Table(t)) => Some(t),
            _ => None,
        }
    }

    /// Table behind a handle, mutably.
    pub fn table_mut(&mut self, r: GcRef) -> Option<&mut GCTable> {
        match self.resolve_mut(r) {
            Some(GcData::Table(t)) => Some(t),
            _ => None,
        }
    }

    /// String behind a handle.
    pub fn string(&self, r: GcRef) -> Option<&GCString> {
        match self.resolve(r) {
            Some(GcData::String(s)) => Some(s),
            _ => None,
        }
    }

    /// String bytes behind a handle.
    pub fn string_bytes(&self, r: GcRef) -> Option<&[u8]> {
        self.string(r).map(|s| s.data.as_slice())
    }

    /// Prototype behind a handle.
    pub fn proto(&self, r: GcRef) -> Option<&GCProto> {
        match self.resolve(r) {
            Some(GcData::Proto(p)) => Some(p),
            _ => None,
        }
    }

    /// Prototype behind a handle, mutably.
    pub fn proto_mut(&mut self, r: GcRef) -> Option<&mut GCProto> {
        match self.resolve_mut(r) {
            Some(GcData::Proto(p)) => Some(p),
            _ => None,
        }
    }

    /// Closure behind a handle.
    pub fn closure(&self, r: GcRef) -> Option<&GCClosure> {
        match self.resolve(r) {
            Some(GcData::Closure(c)) => Some(c),
            _ => None,
        }
    }

    /// Closure behind a handle, mutably.
    pub fn closure_mut(&mut self, r: GcRef) -> Option<&mut GCClosure> {
        match self.resolve_mut(r) {
            Some(GcData::Closure(c)) => Some(c),
            _ => None,
        }
    }

    /// Native behind a handle.
    pub fn native(&self, r: GcRef) -> Option<&GCNative> {
        match self.resolve(r) {
            Some(GcData::Native(n)) => Some(n),
            _ => None,
        }
    }

    /// Native behind a handle, mutably.
    pub fn native_mut(&mut self, r: GcRef) -> Option<&mut GCNative> {
        match self.resolve_mut(r) {
            Some(GcData::Native(n)) => Some(n),
            _ => None,
        }
    }

    /// Buffer behind a handle.
    pub fn buffer(&self, r: GcRef) -> Option<&GCBuffer> {
        match self.resolve(r) {
            Some(GcData::Buffer(b)) => Some(b),
            _ => None,
        }
    }

    /// Buffer behind a handle, mutably.
    pub fn buffer_mut(&mut self, r: GcRef) -> Option<&mut GCBuffer> {
        match self.resolve_mut(r) {
            Some(GcData::Buffer(b)) => Some(b),
            _ => None,
        }
    }

    /// Coroutine behind a handle.
    pub fn coroutine(&self, r: GcRef) -> Option<&GCCoroutine> {
        match self.resolve(r) {
            Some(GcData::Coroutine(c)) => Some(c),
            _ => None,
        }
    }

    /// Coroutine behind a handle, mutably.
    pub fn coroutine_mut(&mut self, r: GcRef) -> Option<&mut GCCoroutine> {
        match self.resolve_mut(r) {
            Some(GcData::Coroutine(c)) => Some(c),
            _ => None,
        }
    }

    /// Userdata behind a handle.
    pub fn userdata(&self, r: GcRef) -> Option<&USERDATA> {
        match self.resolve(r) {
            Some(GcData::Userdata(u)) => Some(u),
            _ => None,
        }
    }

    /// Userdata behind a handle, mutably.
    pub fn userdata_mut(&mut self, r: GcRef) -> Option<&mut USERDATA> {
        match self.resolve_mut(r) {
            Some(GcData::Userdata(u)) => Some(u),
            _ => None,
        }
    }

    /// Upvalue behind a handle.
    pub fn upval(&self, r: GcRef) -> Option<&GCUpval> {
        match self.resolve(r) {
            Some(GcData::Upval(u)) => Some(u),
            _ => None,
        }
    }

    /// Upvalue behind a handle, mutably.
    pub fn upval_mut(&mut self, r: GcRef) -> Option<&mut GCUpval> {
        match self.resolve_mut(r) {
            Some(GcData::Upval(u)) => Some(u),
            _ => None,
        }
    }

    /// Read an upvalue's current value, following the stack slot while open.
    pub fn upval_get(&self, r: GcRef) -> Value {
        let Some(uv) = self.upval(r) else {
            return Value::Nil;
        };
        if uv.is_open {
            if let Some(owner) = uv.owner_thread {
                if let Some(co) = self.coroutine(owner) {
                    if let Some(v) = co.stack.get(uv.stack_index) {
                        return *v;
                    }
                }
            }
            return Value::Nil;
        }
        uv.closed_value
    }

    /// Write an upvalue's current value, following the stack slot while open.
    pub fn upval_set(&mut self, r: GcRef, value: Value) {
        let (open, owner, idx) = match self.upval(r) {
            Some(uv) => (uv.is_open, uv.owner_thread, uv.stack_index),
            None => return,
        };
        if open {
            if let Some(owner) = owner {
                if let Some(v) = self.co_stack_mut(owner).and_then(|s| s.get_mut(idx)) {
                    *v = value;
                }
            }
            return;
        }
        if let Some(uv) = self.upval_mut(r) {
            uv.closed_value = value;
        }
    }

    // ========================================================================
    // Coroutine stacks & open upvalues
    // ========================================================================

    /// Grow a coroutine stack to hold at least `needed` slots, doubling like
    /// the C++ `ensureStack`. Open upvalues need no rebinding here because they
    /// address the stack by index instead of by pointer.
    pub fn co_ensure_stack(&mut self, co: GcRef, needed: usize) {
        let Some(c) = self.coroutine_mut(co) else {
            return;
        };
        if needed <= c.stack.len() {
            return;
        }
        let mut new_cap = if c.stack.is_empty() {
            256
        } else {
            c.stack.len()
        };
        while new_cap < needed {
            new_cap *= 2;
        }
        c.stack.resize(new_cap, Value::Nil);
    }

    /// Coroutine stack.
    pub fn co_stack(&self, co: GcRef) -> Option<&[Value]> {
        self.coroutine(co).map(|c| c.stack.as_slice())
    }

    /// Coroutine stack, mutably.
    pub fn co_stack_mut(&mut self, co: GcRef) -> Option<&mut Vec<Value>> {
        self.coroutine_mut(co).map(|c| &mut c.stack)
    }

    /// Stack slot read with bounds checking (out-of-range reads yield nil).
    pub fn co_get(&self, co: GcRef, idx: usize) -> Value {
        self.coroutine(co)
            .and_then(|c| c.stack.get(idx))
            .copied()
            .unwrap_or(Value::Nil)
    }

    /// Stack slot write, growing the stack first.
    pub fn co_set(&mut self, co: GcRef, idx: usize, v: Value) {
        self.co_ensure_stack(co, idx + 1);
        if let Some(slot) = self.co_stack_mut(co).and_then(|s| s.get_mut(idx)) {
            *slot = v;
        }
    }

    /// Push a value at the top, returning its index.
    pub fn co_push(&mut self, co: GcRef, v: Value) -> usize {
        let top = self.co_top(co);
        self.co_set(co, top, v);
        self.co_set_top(co, top + 1);
        top
    }

    /// Current top of a coroutine stack.
    pub fn co_top(&self, co: GcRef) -> usize {
        self.coroutine(co).map_or(0, |c| c.top)
    }

    /// Set the top of a coroutine stack.
    pub fn co_set_top(&mut self, co: GcRef, top: usize) {
        if let Some(c) = self.coroutine_mut(co) {
            c.top = top;
        }
    }

    /// Capture (or reuse) an open upvalue for a stack slot.
    pub fn capture_upval(&mut self, co: GcRef, stack_idx: usize) -> GcRef {
        self.co_ensure_stack(co, stack_idx + 1);
        let mut prev: Option<GcRef> = None;
        let mut cur = self.coroutine(co).and_then(|c| c.open_upvals);
        while let Some(c) = cur {
            let Some(uv) = self.upval(c) else { break };
            if uv.stack_index <= stack_idx {
                break;
            }
            prev = Some(c);
            cur = uv.next_open;
        }
        if let Some(c) = cur {
            if self.upval(c).is_some_and(|u| u.stack_index == stack_idx) {
                return c;
            }
        }
        let created = self.new_upval();
        if let Some(uv) = self.upval_mut(created) {
            uv.owner_thread = Some(co);
            uv.stack_index = stack_idx;
            uv.is_open = true;
            uv.next_open = cur;
        }
        if let Some(coobj) = self.coroutine_mut(co) {
            if let Some(p) = prev {
                if let Some(puv) = self.upval_mut(p) {
                    puv.next_open = Some(created);
                }
            } else {
                coobj.open_upvals = Some(created);
            }
        }
        created
    }

    /// Close every open upvalue at or above `from_stack_idx`.
    pub fn close_upvals(&mut self, co: GcRef, from_stack_idx: usize) {
        while let Some(head) = self.coroutine(co).and_then(|c| c.open_upvals) {
            let (idx, next) = match self.upval(head) {
                Some(uv) => (uv.stack_index, uv.next_open),
                None => break,
            };
            if idx < from_stack_idx {
                break;
            }
            let stack_value = self.co_get(co, idx);
            if let Some(uv) = self.upval_mut(head) {
                uv.closed_value = stack_value;
                uv.is_open = false;
                uv.owner_thread = None;
                uv.next_open = None;
            }
            if let Some(c) = self.coroutine_mut(co) {
                c.open_upvals = next;
            }
        }
    }

    // ========================================================================
    // Allocation
    // ========================================================================

    /// Record a deferred runtime error without overwriting an earlier one.
    pub fn raise_pending(&mut self, sig: RuntimeErrorSignal) {
        if self.pending_error.is_none() {
            self.pending_error = Some(sig);
        }
    }

    /// Take the deferred runtime error, if any.
    pub fn take_pending_error(&mut self) -> Option<RuntimeErrorSignal> {
        self.pending_error.take()
    }

    fn check_memory_limit(&mut self, additional_bytes: usize) {
        let limit = self.sandbox.memory_limit_bytes;
        if limit == 0 || self.bytes_allocated.saturating_add(additional_bytes) <= limit {
            return;
        }
        // Emergency full collection before refusing the allocation.
        if self.gc_enabled && !self.in_gc {
            self.collect_garbage();
        }
        if self.bytes_allocated.saturating_add(additional_bytes) > limit {
            self.raise_pending(RuntimeErrorSignal::new(
                "not enough memory (sandbox memory limit exceeded)",
                Value::Nil,
            ));
        }
    }

    fn alloc(&mut self, data: GcData) -> GcRef {
        let size = data.mem_size();
        self.check_memory_limit(size);

        let kind = data.kind();
        let index = if let Some(idx) = self.free_slots.pop() {
            idx
        } else {
            let idx = self.slots.len() as u32;
            self.slots.push(GcSlot {
                generation: 0,
                object: None,
            });
            idx
        };
        let generation = self.slots[index as usize].generation;
        let handle = GcRef::new(index, generation);

        let header = GcHeader {
            kind,
            color: self.current_white,
            marked: false,
            next: self.all_objects,
            size,
        };
        self.slots[index as usize].object = Some(GcBox { header, data });
        self.all_objects = Some(handle);
        self.object_count += 1;
        self.bytes_allocated = self.bytes_allocated.saturating_add(size);
        handle
    }

    /// Intern a byte string, mirroring the C++ `internString` including the
    /// sweep-phase resurrection rule.
    pub fn intern_string(&mut self, data: &[u8]) -> GcRef {
        if let Some(&existing) = self.string_pool.get(data) {
            if self.gc_phase == GCPhase::Sweep {
                let white = self.current_white;
                if let Some(header) = self.header_mut(existing) {
                    if header.color != GCColor::Fixed {
                        header.color = white;
                        header.marked = true;
                    }
                }
            }
            return existing;
        }
        let hash = fnv1a_hash(data);
        let obj = GCString::new(data.to_vec(), hash);
        let handle = self.alloc(GcData::String(obj));
        self.string_pool.insert(data.to_vec(), handle);
        handle
    }

    /// Intern a string from UTF-8 text.
    pub fn intern_str(&mut self, text: &str) -> GcRef {
        self.intern_string(text.as_bytes())
    }

    /// Allocate a table.
    pub fn new_table(&mut self, narr: usize, nhash: usize) -> GcRef {
        self.alloc(GcData::Table(GCTable::with_capacity(narr, nhash)))
    }

    /// Allocate a prototype.
    pub fn new_proto(&mut self) -> GcRef {
        self.alloc(GcData::Proto(GCProto::new()))
    }

    /// Allocate an upvalue.
    pub fn new_upval(&mut self) -> GcRef {
        self.alloc(GcData::Upval(GCUpval::new()))
    }

    /// Allocate a closure.
    pub fn new_closure(&mut self, proto: Option<GcRef>, env: Option<GcRef>) -> GcRef {
        let upval_count = proto
            .and_then(|p| self.proto(p))
            .map_or(0, |p| p.upvals.len());
        let env = env.or(self.globals);
        self.alloc(GcData::Closure(GCClosure::new(proto, env, upval_count)))
    }

    /// Allocate a native function.
    pub fn new_native(&mut self, name: impl Into<String>, func: NativeFunc) -> GcRef {
        let mut n = GCNative {
            name: name.into(),
            func,
            upvals: Vec::new(),
            captures: Vec::new(),
            hook_target: Value::Nil,
            native_address_override: 0,
        };
        n.upvals = Vec::new();
        self.alloc(GcData::Native(n))
    }

    /// Allocate a native function from a plain function pointer.
    pub fn new_native_fn(
        &mut self,
        name: impl Into<String>,
        func: crate::native::NativeFn,
    ) -> GcRef {
        self.new_native(name, NativeFunc::Plain(func))
    }

    /// Allocate a zeroed buffer, failing closed if the allocator refuses.
    pub fn new_buffer(&mut self, size_bytes: usize) -> Option<GcRef> {
        self.check_memory_limit(size_of::<GCBuffer>() + size_bytes);
        let mut bytes: Vec<u8> = Vec::new();
        bytes.try_reserve_exact(size_bytes).ok()?;
        bytes.resize(size_bytes, 0);
        Some(self.alloc(GcData::Buffer(GCBuffer { bytes })))
    }

    /// Allocate a coroutine, inheriting the host binding from the current one.
    pub fn new_coroutine(&mut self) -> GcRef {
        let mut co = GCCoroutine::new();
        if let Some(current) = self.current_thread.and_then(|c| self.coroutine(c)) {
            co.weak_owner = current.weak_owner;
            co.host_identity = current.host_identity;
        }
        let handle = self.alloc(GcData::Coroutine(co));
        self.coroutines.push(handle);
        handle
    }

    /// Allocate userdata with an owned payload.
    pub fn new_userdata(&mut self, payload: UserdataPayload, size: usize, tag: i32) -> GcRef {
        self.alloc(GcData::Userdata(USERDATA::new(payload, size, tag)))
    }

    // ========================================================================
    // Temporary roots
    // ========================================================================

    /// Root an object until the matching pop.
    pub fn push_temp_root(&mut self, obj: GcRef) {
        self.temp_roots.push(obj);
    }

    /// Remove `count` temporary roots.
    pub fn pop_temp_root(&mut self, count: usize) {
        for _ in 0..count {
            self.temp_roots.pop();
        }
    }

    // ========================================================================
    // Collector
    // ========================================================================

    /// Write barrier, mirroring `VMState::writeBarrier`.
    pub fn write_barrier(&mut self, parent: GcRef, child: GcRef) {
        let parent_black = self
            .header(parent)
            .is_some_and(|h| h.color == GCColor::Black);
        let child_white = self
            .header(child)
            .is_some_and(|h| h.color == GCColor::White0 || h.color == GCColor::White1);
        if parent_black && child_white {
            self.mark_object(child);
        }
    }

    /// Write barrier for a value.
    pub fn write_barrier_val(&mut self, parent: GcRef, child: Value) {
        if let Some(r) = child.as_gc() {
            self.write_barrier(parent, r);
        }
    }

    /// Run a collection when the threshold is reached or a cycle is pending.
    pub fn check_gc(&mut self) {
        if !self.gc_enabled || self.in_gc {
            return;
        }
        if self.bytes_allocated >= self.next_gc_threshold || self.gc_phase != GCPhase::Idle {
            self.collect_garbage();
        }
    }

    fn mark_value(&mut self, v: Value) {
        if let Some(r) = v.as_gc() {
            self.mark_object(r);
        }
    }

    fn mark_object(&mut self, obj: GcRef) {
        let Some(header) = self.header(obj) else {
            return;
        };
        if matches!(
            header.color,
            GCColor::Fixed | GCColor::Gray | GCColor::Black
        ) {
            return;
        }
        if let Some(slot) = self.slot_mut(obj) {
            if let Some(b) = slot.object.as_mut() {
                b.header.marked = true;
                if matches!(b.header.kind, GcKind::String | GcKind::Buffer) {
                    b.header.color = GCColor::Black;
                    return;
                }
                b.header.color = GCColor::Gray;
            }
        }
        self.gray_stack.push(obj);
    }

    fn mark_table_if_black(&mut self, t: Option<GcRef>) {
        let Some(t) = t else { return };
        let black = self.header(t).is_some_and(|h| h.color == GCColor::Black);
        if black {
            if let Some(slot) = self.slot_mut(t) {
                if let Some(b) = slot.object.as_mut() {
                    b.header.color = GCColor::Gray;
                }
            }
            self.gray_stack.push(t);
        }
    }

    fn mark_root_set(&mut self) {
        let roots = [
            self.globals,
            self.registry,
            self.string_metatable,
            self.number_metatable,
            self.boolean_metatable,
            self.vector_metatable,
            self.buffer_metatable,
            self.coroutine_metatable,
            self.function_metatable,
            self.main_thread,
            self.current_thread,
        ];
        for root in roots.into_iter().flatten() {
            self.mark_object(root);
        }

        let coroutines = self.coroutines.clone();
        for co in coroutines {
            let alive = self
                .coroutine(co)
                .is_some_and(|c| c.status != CoStatus::Dead);
            if alive {
                self.mark_object(co);
            }
        }

        let temp = std::mem::take(&mut self.temp_roots);
        for r in &temp {
            self.mark_object(*r);
        }
        self.temp_roots = temp;

        let hook = self.debug_hook_fn;
        self.mark_value(hook);

        let tasks: Vec<(Option<GcRef>, Vec<Value>)> = self
            .tasks
            .queue
            .iter()
            .map(|e| (e.thread, e.args.clone()))
            .collect();
        for (thread, args) in tasks {
            if let Some(t) = thread {
                self.mark_object(t);
            }
            for arg in args {
                self.mark_value(arg);
            }
        }
    }

    /// Everything a coroutine references, collected for marking.
    fn coroutine_contents(&self, co: GcRef) -> (Vec<Value>, Vec<GcRef>) {
        let mut values = Vec::new();
        let mut refs = Vec::new();
        let Some(c) = self.coroutine(co) else {
            return (values, refs);
        };
        for cf in &c.frames {
            if let Some(cl) = cf.closure {
                refs.push(cl);
            }
            if let Some(n) = cf.native {
                refs.push(n);
            }
            values.push(cf.xpcall_handler);
            values.push(cf.relay_acc);
            values.extend(cf.varargs.iter().copied());
        }
        let limit = std::cmp::min(c.top, c.stack.len());
        values.extend(c.stack[..limit].iter().copied());
        let mut uv = c.open_upvals;
        while let Some(u) = uv {
            refs.push(u);
            uv = self.upval(u).and_then(|x| x.next_open);
        }
        values.extend(c.yield_values.iter().copied());
        values.push(c.error_object);
        if let Some(caller) = c.caller {
            refs.push(caller);
        }
        if let Some(nm) = c.namecall_method {
            refs.push(nm);
        }
        values.extend(c.finally_callbacks.iter().copied());
        (values, refs)
    }

    fn mark_coroutine_contents(&mut self, co: GcRef) {
        let (values, refs) = self.coroutine_contents(co);
        for r in refs {
            self.mark_object(r);
        }
        for v in values {
            self.mark_value(v);
        }
    }

    fn propagate_one(&mut self) {
        let Some(obj) = self.gray_stack.pop() else {
            return;
        };
        if self.slot_mut(obj).is_none() {
            return;
        }
        if let Some(slot) = self.slot_mut(obj) {
            if let Some(b) = slot.object.as_mut() {
                b.header.color = GCColor::Black;
            }
        }

        let kind = match self.resolve(obj) {
            Some(d) => d.kind(),
            None => return,
        };
        let mut values: Vec<Value> = Vec::new();
        let mut refs: Vec<GcRef> = Vec::new();
        match kind {
            GcKind::String | GcKind::Buffer => {}
            GcKind::Userdata => {
                let (mt, l1, l2) = match self.userdata(obj) {
                    Some(u) => (u.metatable, u.gc_link1, u.gc_link2),
                    None => (None, None, None),
                };
                if let Some(mt) = mt {
                    if !self.is_alive(mt) {
                        if let Some(u) = self.userdata_mut(obj) {
                            u.metatable = None;
                        }
                    } else {
                        refs.push(mt);
                    }
                }
                refs.extend(l1);
                refs.extend(l2);
            }
            GcKind::Table => {
                let (mt, mode) = match self.table(obj) {
                    Some(t) => {
                        let mode = t.metatable.and_then(|mt| {
                            self.tm_mode
                                .and_then(|tm| self.table(mt).map(|m| m.raw_get(Value::String(tm))))
                        });
                        (t.metatable, mode)
                    }
                    None => (None, None),
                };
                let mut weak_keys = false;
                let mut weak_vals = false;
                if let Some(Value::String(s)) = mode {
                    if let Some(bytes) = self.string_bytes(s) {
                        weak_keys = bytes.contains(&b'k');
                        weak_vals = bytes.contains(&b'v');
                    }
                }
                if let Some(mt) = mt {
                    if !self.is_alive(mt) {
                        if let Some(t) = self.table_mut(obj) {
                            t.metatable = None;
                        }
                    } else {
                        refs.push(mt);
                    }
                }
                if weak_keys || weak_vals {
                    self.weak_tables.push(obj);
                }
                if let Some(t) = self.table(obj) {
                    if !weak_vals {
                        values.extend(t.array.iter().copied());
                    }
                    for he in &t.entries {
                        if !he.alive || he.val.is_nil() {
                            continue;
                        }
                        if !weak_keys {
                            values.push(he.key);
                        }
                        if !weak_vals {
                            values.push(he.val);
                        }
                    }
                }
            }
            GcKind::Proto => {
                if let Some(p) = self.proto(obj) {
                    values.extend(p.k.iter().copied());
                    refs.extend(p.protos.iter().copied());
                }
            }
            GcKind::Upval => {
                if let Some(uv) = self.upval(obj) {
                    values.push(uv.closed_value);
                    if uv.is_open {
                        if let Some(owner) = uv.owner_thread {
                            values.push(self.co_get(owner, uv.stack_index));
                            refs.push(owner);
                        }
                    }
                }
            }
            GcKind::Closure => {
                if let Some(c) = self.closure(obj) {
                    refs.extend(c.proto);
                    refs.extend(c.env);
                    values.push(c.hook_target);
                    refs.extend(c.upvals.iter().flatten().copied());
                }
            }
            GcKind::Native => {
                if let Some(n) = self.native(obj) {
                    values.push(n.hook_target);
                    values.extend(n.upvals.iter().copied());
                    values.extend(n.captures.iter().copied());
                }
            }
            GcKind::Coroutine => {
                let (v, r) = self.coroutine_contents(obj);
                values.extend(v);
                refs.extend(r);
            }
        }
        for r in refs {
            self.mark_object(r);
        }
        for v in values {
            self.mark_value(v);
        }
    }

    fn is_unmarked_gc(&self, v: Value) -> bool {
        let Some(r) = v.as_gc() else { return false };
        // Strings are value-like and never cleared from weak containers.
        if matches!(v, Value::String(_)) {
            return false;
        }
        match self.header(r) {
            Some(h) => h.color != GCColor::Black && h.color != GCColor::Fixed && !h.marked,
            // An unresolvable handle is dead.
            None => true,
        }
    }

    fn clear_weak_tables(&mut self) {
        let coroutines = self.coroutines.clone();
        for co in coroutines {
            let owner = self.coroutine(co).map(|c| c.weak_owner);
            if let Some(owner) = owner {
                if self.is_unmarked_gc(owner) {
                    if let Some(c) = self.coroutine_mut(co) {
                        c.weak_owner = Value::Nil;
                    }
                }
            }
        }

        let weak = std::mem::take(&mut self.weak_tables);
        for tabref in weak {
            let Some(mt) = self.table(tabref).and_then(|t| t.metatable) else {
                continue;
            };
            if !self.is_alive(tabref) || !self.is_alive(mt) {
                continue;
            }
            let mode = self
                .tm_mode
                .and_then(|tm| self.table(mt).map(|m| m.raw_get(Value::String(tm))));
            let Some(Value::String(mode_str)) = mode else {
                continue;
            };
            let Some(bytes) = self.string_bytes(mode_str) else {
                continue;
            };
            let weak_keys = bytes.contains(&b'k');
            let weak_vals = bytes.contains(&b'v');

            // Evaluate liveness with shared access first, then mutate.
            let mut array_dead: Vec<usize> = Vec::new();
            let mut entry_dead: Vec<usize> = Vec::new();
            if let Some(t) = self.table(tabref) {
                if weak_vals {
                    for (i, av) in t.array.iter().enumerate() {
                        if self.is_unmarked_gc(*av) {
                            array_dead.push(i);
                        }
                    }
                }
                for (i, he) in t.entries.iter().enumerate() {
                    if !he.alive {
                        continue;
                    }
                    let dead_key = weak_keys && self.is_unmarked_gc(he.key);
                    let dead_val = weak_vals && self.is_unmarked_gc(he.val);
                    if dead_key || dead_val {
                        entry_dead.push(i);
                    }
                }
            }
            let had_dead_entries = !entry_dead.is_empty();
            if let Some(t) = self.table_mut(tabref) {
                for i in array_dead {
                    t.array[i] = Value::Nil;
                }
                if weak_vals {
                    while t.array.last().is_some_and(|v| v.is_nil()) {
                        t.array.pop();
                    }
                }
                for i in entry_dead {
                    t.entries[i].val = Value::Nil;
                    t.entries[i].alive = false;
                }
                if had_dead_entries {
                    let dead: HashSet<usize> = t
                        .entries
                        .iter()
                        .enumerate()
                        .filter(|(_, he)| !he.alive)
                        .map(|(i, _)| i)
                        .collect();
                    t.index.retain(|_, idx| !dead.contains(idx));
                }
            }
        }
    }

    fn free_object(&mut self, obj: GcRef) {
        if let Some(GcData::String(s)) = self.resolve(obj) {
            let data = s.data.clone();
            if self.string_pool.get(&data) == Some(&obj) {
                self.string_pool.remove(&data);
            }
        } else if matches!(self.resolve(obj), Some(GcData::Coroutine(_))) {
            if let Some(pos) = self.coroutines.iter().position(|&c| c == obj) {
                self.coroutines.swap_remove(pos);
            }
        }
        let size = self.header(obj).map_or(0, |h| h.size);
        self.bytes_allocated = self.bytes_allocated.saturating_sub(size);
        self.object_count = self.object_count.saturating_sub(1);
        let index = obj.index() as usize;
        if let Some(slot) = self.slots.get_mut(index) {
            slot.object = None;
            slot.generation = slot.generation.wrapping_add(1);
            self.free_slots.push(obj.index());
        }
    }

    fn sweep_step(&mut self, max_sweep: usize) -> bool {
        let mut count = 0usize;
        while let Some(cur) = self.sweep_next {
            if count >= max_sweep {
                return false;
            }
            let Some(header) = self.header(cur) else {
                // Unreachable in a consistent heap; drop the cursor entry.
                let next = self
                    .sweep_prev
                    .and_then(|p| self.header(p))
                    .and_then(|h| h.next);
                self.sweep_next = next;
                count += 1;
                continue;
            };
            let keep = header.color == GCColor::Fixed
                || header.marked
                || header.color == GCColor::Black
                || header.color == self.current_white;
            if keep {
                let white = self.current_white;
                if let Some(header) = self.header_mut(cur) {
                    header.marked = false;
                    header.color = white;
                }
                self.sweep_prev = Some(cur);
                self.sweep_next = header.next;
            } else {
                let next = header.next;
                match self.sweep_prev {
                    Some(prev) => {
                        if let Some(slot) = self.slot_mut(prev) {
                            if let Some(b) = slot.object.as_mut() {
                                b.header.next = next;
                            }
                        }
                    }
                    None => self.all_objects = next,
                }
                self.free_object(cur);
                self.sweep_next = next;
            }
            count += 1;
        }
        self.sweep_next = None;
        self.sweep_prev = None;
        self.gc_phase = GCPhase::Idle;
        self.next_gc_threshold = std::cmp::max(16 * 1024 * 1024, self.bytes_allocated * 2);
        true
    }

    /// Advance the collector by a bounded amount of work.
    pub fn step_gc(&mut self, work_units: usize) {
        if !self.gc_enabled || self.in_gc {
            return;
        }
        self.in_gc = true;

        if self.gc_phase == GCPhase::Idle {
            self.gray_stack.clear();
            self.weak_tables.clear();
            self.mark_root_set();
            self.gc_phase = GCPhase::Propagate;
        }

        let mut remaining = work_units;
        while self.gc_phase == GCPhase::Propagate && remaining > 0 {
            if self.gray_stack.is_empty() {
                self.gc_phase = GCPhase::WeakTables;
                break;
            }
            self.propagate_one();
            remaining -= 1;
        }

        if self.gc_phase == GCPhase::WeakTables {
            // Atomic re-mark of mutator-modified roots, live coroutine
            // stacks/frames and open upvalues.
            self.mark_root_set();
            self.mark_table_if_black(self.globals);
            self.mark_table_if_black(self.registry);
            let main = self.main_thread;
            if let Some(main) = main {
                self.mark_coroutine_contents(main);
            }
            let current = self.current_thread;
            if let Some(current) = current {
                if Some(current) != main {
                    self.mark_coroutine_contents(current);
                }
            }
            let coroutines = self.coroutines.clone();
            for co in coroutines {
                let status = self.coroutine(co).map(|c| c.status);
                if status.is_none() || status == Some(CoStatus::Dead) {
                    continue;
                }
                if Some(co) != main && Some(co) != current {
                    self.mark_coroutine_contents(co);
                }
                let mut uv = self.coroutine(co).and_then(|c| c.open_upvals);
                while let Some(u) = uv {
                    let (open, value, next) = match self.upval(u) {
                        Some(x) => (x.is_open, self.upval_get(u), x.next_open),
                        None => (false, Value::Nil, None),
                    };
                    if open {
                        self.mark_value(value);
                    }
                    uv = next;
                }
            }
            while !self.gray_stack.is_empty() {
                self.propagate_one();
            }
            self.clear_weak_tables();
            self.current_white = if self.current_white == GCColor::White0 {
                GCColor::White1
            } else {
                GCColor::White0
            };
            self.sweep_next = self.all_objects;
            self.sweep_prev = None;
            self.gc_phase = GCPhase::Sweep;
        }

        if self.gc_phase == GCPhase::Sweep && remaining > 0 {
            self.sweep_step(remaining * 2);
        }

        self.in_gc = false;
    }

    /// Finish any cycle and run a complete collection.
    pub fn collect_garbage(&mut self) {
        if self.in_gc {
            return;
        }
        let prev_enabled = self.gc_enabled;
        self.gc_enabled = true;

        if self.gc_phase != GCPhase::Idle {
            while self.gc_phase != GCPhase::Idle {
                self.step_gc(4096);
            }
        }

        self.step_gc(1);
        while self.gc_phase != GCPhase::Idle {
            self.step_gc(8192);
        }

        self.gc_enabled = prev_enabled;
    }

    // ========================================================================
    // Metatable & type helpers
    // ========================================================================

    /// Metatable of a value, mirroring `VMState::getMetatable`.
    pub fn get_metatable(&self, v: Value) -> Option<GcRef> {
        match v {
            Value::Table(r) => self.table(r).and_then(|t| t.metatable),
            Value::Userdata(r) => self.userdata(r).and_then(|u| u.metatable),
            Value::String(_) => self.string_metatable,
            Value::Number(_) => self.number_metatable,
            Value::Boolean(_) => self.boolean_metatable,
            Value::Vector(_) => self.vector_metatable,
            Value::Buffer(_) => self.buffer_metatable,
            Value::Coroutine(_) => self.coroutine_metatable,
            Value::Closure(_) | Value::Native(_) => self.function_metatable,
            _ => None,
        }
    }

    /// Metamethod of a value for `event_name`.
    pub fn get_metamethod(&self, v: Value, event_name: GcRef) -> Value {
        let Some(mt) = self.get_metatable(v) else {
            return Value::Nil;
        };
        self.table(mt)
            .map_or(Value::Nil, |t| t.raw_get(Value::String(event_name)))
    }

    /// Lua type name, mirroring `VMState::typeName`.
    pub fn type_name(&self, v: Value) -> &'static str {
        match v {
            Value::Nil => "nil",
            Value::Boolean(_) => "boolean",
            Value::Number(_) => "number",
            Value::Vector(_) => "vector",
            Value::String(_) => "string",
            Value::Table(_) => "table",
            Value::Closure(_) | Value::Native(_) => "function",
            Value::Buffer(_) => "buffer",
            Value::Coroutine(_) => "thread",
            Value::Userdata(_) => "userdata",
        }
    }

    /// Global table handle.
    pub fn globals(&self) -> GcRef {
        self.globals.expect("globals table always exists")
    }

    /// Registry table handle.
    pub fn registry(&self) -> GcRef {
        self.registry.expect("registry table always exists")
    }

    /// Main thread handle.
    pub fn main_thread(&self) -> GcRef {
        self.main_thread.expect("main thread always exists")
    }

    /// Current thread handle.
    pub fn current_thread(&self) -> GcRef {
        self.current_thread.unwrap_or_else(|| self.main_thread())
    }

    /// Raw table read through a handle (nil for non-tables).
    pub fn table_get(&self, t: GcRef, k: Value) -> Value {
        self.table(t).map_or(Value::Nil, |tab| tab.raw_get(k))
    }

    /// Raw table write through a handle (no-op for non-tables).
    pub fn table_set(&mut self, t: GcRef, k: Value, v: Value) {
        if let Some(tab) = self.table_mut(t) {
            tab.raw_set(k, v);
        }
    }

    /// Interned key for `name`.
    pub fn key(&mut self, name: &str) -> Value {
        Value::String(self.intern_str(name))
    }

    /// Convert a value to text without invoking metamethods, matching the
    /// fallback of `VMState::toStringValue`.
    pub fn plain_to_string(&self, v: Value) -> String {
        match v {
            Value::Nil => "nil".into(),
            Value::Boolean(b) => b.to_string(),
            Value::Number(n) => crate::state::format_number(n),
            Value::Vector(vv) => format!("{}, {}, {}", vv.x, vv.y, vv.z),
            Value::String(r) => self
                .string_bytes(r)
                .map(|b| String::from_utf8_lossy(b).into_owned())
                .unwrap_or_default(),
            Value::Table(r) => format!("table: 0x{:016x}", r.raw()),
            Value::Closure(r) => format!("function: 0x{:016x}", r.raw()),
            Value::Native(r) => format!("function: 0x{:016x}", r.raw()),
            Value::Buffer(r) => format!("buffer: 0x{:016x}", r.raw()),
            Value::Coroutine(r) => format!("thread: 0x{:016x}", r.raw()),
            Value::Userdata(r) => format!("userdata: 0x{:016x}", r.raw()),
        }
    }
}

/// FNV-1a hash with the C++ zero-to-one remap.
pub fn fnv1a_hash(data: &[u8]) -> u32 {
    let mut h: u32 = 2_166_136_261;
    for &c in data {
        h ^= c as u32;
        h = h.wrapping_mul(16_777_619);
    }
    if h == 0 {
        1
    } else {
        h
    }
}

/// Format a number the way the C++ `VM::formatNumber` does: integers below
/// 1e14 with `%.0f`, everything else with `%.14g`.
pub fn format_number(n: f64) -> String {
    if n.is_nan() {
        return "nan".into();
    }
    if n.is_infinite() {
        return if n < 0.0 { "-inf".into() } else { "inf".into() };
    }
    if n == 0.0 {
        // Canonicalize -0.0 to "0", as Luau does.
        return "0".into();
    }
    let fl = n.floor();
    if fl == n && n.abs() < 1e14 {
        return format!("{n:.0}");
    }
    format_g(n, 14)
}

/// C `printf("%.<precision>g")` for a finite non-zero number.
fn format_g(n: f64, precision: usize) -> String {
    // Take the exponent from the scientific rendering so boundary values round
    // exactly like printf instead of through log10.
    let sci = format!("{:.*e}", precision - 1, n);
    let (mantissa, exp_text) = sci.split_once('e').unwrap_or((sci.as_str(), "0"));
    let exp: i32 = exp_text.parse().unwrap_or(0);
    if exp >= -4 && exp < precision as i32 {
        let decimals = (precision as i32 - 1 - exp).max(0) as usize;
        let fixed = format!("{n:.decimals$}");
        return strip_zeros(&fixed);
    }
    let mantissa = strip_zeros(mantissa);
    let sign = if exp < 0 { '-' } else { '+' };
    format!("{mantissa}e{sign}{:02}", exp.abs())
}

/// Remove trailing fractional zeros (and a bare trailing dot).
fn strip_zeros(s: &str) -> String {
    if !s.contains('.') {
        return s.to_string();
    }
    let trimmed = s.trim_end_matches('0');
    trimmed.trim_end_matches('.').to_string()
}

/// RAII temporary-root guard, mirroring `clvm::TempRootGuard`.
pub struct TempRootGuard<'a> {
    vm: &'a mut VMState,
    count: usize,
}

impl<'a> TempRootGuard<'a> {
    /// Guard over a VM state.
    pub fn new(vm: &'a mut VMState) -> Self {
        Self { vm, count: 0 }
    }

    /// Guard that immediately roots one object.
    pub fn with_object(vm: &'a mut VMState, obj: GcRef) -> Self {
        let mut guard = Self::new(vm);
        guard.add(obj);
        guard
    }

    /// Root one more object.
    pub fn add(&mut self, obj: GcRef) {
        self.vm.push_temp_root(obj);
        self.count += 1;
    }
}

impl Drop for TempRootGuard<'_> {
    fn drop(&mut self) {
        self.vm.pop_temp_root(self.count);
    }
}
