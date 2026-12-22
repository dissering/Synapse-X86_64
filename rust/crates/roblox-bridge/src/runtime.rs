//! Shared bridge runtime: state, GC roots, signals, scheduler and threads.
//!
//! Everything that Lua callbacks can reach lives in [`BridgeState`], owned by
//! an `Rc<RefCell<..>>` so host callbacks can borrow it while the VM itself
//! stays in [`crate::Bridge`].  The one rule that keeps this sound: never hold
//! a `BridgeState` borrow across a call into the VM, because that call can run
//! Lua code which borrows the state again.  Every operation below therefore
//! copies what it needs out of the state, drops the borrow, and only then
//! resumes or fires.

use std::cell::{Cell, RefCell};
use std::collections::{BinaryHeap, HashMap, HashSet, VecDeque};
use std::rc::Rc;
use std::time::Instant;

use clvm_core::{CoStatus, GcRef, UserdataPayload, VMState, Value};
use clvm_vm::vm::VM;

use crate::drawing::DrawingManagerImpl;
use crate::error::{Error, Result};
use crate::instance::Instance;
use crate::memory::ProcessMemory;
use crate::signal::{Connection, Signal};
use crate::variant::{clvm_to_variant, variant_to_clvm, ReflectionVariant, VariantObjectCodec};

/// Maximum identifier length accepted for signal and attribute names.
pub(crate) const MAX_IDENTIFIER_LENGTH: usize = 128;
/// Maximum class name length.
pub(crate) const MAX_CLASS_LENGTH: usize = 64;
/// Maximum instance name length.
pub(crate) const MAX_NAME_LENGTH: usize = 1024;
/// Maximum string property length.
pub(crate) const MAX_STRING_VALUE_LENGTH: usize = 1024 * 1024;
/// Maximum arguments passed through the task scheduler.
pub(crate) const MAX_TASK_ARGS: usize = 200;
/// Maximum parent-chain walk.
pub(crate) const MAX_TREE_DEPTH: usize = 4096;
/// Maximum depth when mirroring a real parent chain.
pub(crate) const MAX_REAL_MIRROR_DEPTH: usize = 64;
/// Maximum task.wait duration.
pub(crate) const MAX_TASK_WAIT_SECONDS: f64 = 3600.0;
/// Maximum ready items handled by one pump.
pub(crate) const MAX_READY_PER_PUMP: usize = 100_000;
/// Maximum live Drawing objects.
pub(crate) const MAX_DRAWINGS: usize = 4096;
/// Maximum active Drawing hooks.
pub(crate) const MAX_HOOKS: usize = 256;
/// Maximum script source size.
pub(crate) const MAX_SOURCE_LENGTH: usize = 16 * 1024 * 1024;
/// Maximum depth for `Instance:Clone`.
pub(crate) const MAX_CLONE_DEPTH: usize = 256;
/// Default infinite-yield warning threshold.
pub(crate) const DEFAULT_WAIT_FOR_CHILD_WARN_TIME: f64 = 5.0;

/// Instance userdata tag.
pub(crate) const TAG_INSTANCE: i32 = 0x5242_4901;
/// Signal userdata tag.
pub(crate) const TAG_SIGNAL: i32 = 0x5242_4902;
/// Connection userdata tag.
pub(crate) const TAG_CONNECTION: i32 = 0x5242_4903;
/// Drawing userdata tag.
pub(crate) const TAG_DRAWING: i32 = 0x5242_4904;

/// Shared handle to the bridge state.
pub(crate) type Shared = Rc<RefCell<BridgeState>>;

/// Diagnostics sink installed by the embedder.
pub(crate) type LogHandler = Box<dyn FnMut(&str)>;

/// Script thread record, mirroring `Bridge::ScriptThread`.
#[derive(Clone, Debug, Default)]
pub(crate) struct ScriptThread {
    /// Thread id kept for parity with the C++ record.
    #[allow(dead_code)]
    pub(crate) id: u64,
    pub(crate) name: String,
    pub(crate) co: Option<GcRef>,
    pub(crate) completed: bool,
    pub(crate) ok: bool,
    pub(crate) started_at: f64,
    pub(crate) elapsed_seconds: f64,
    pub(crate) error_message: String,
    pub(crate) traceback: String,
    pub(crate) values: Vec<ReflectionVariant>,
}

/// A coroutine suspended in `Instance:WaitForChild`.
#[derive(Clone, Debug)]
pub(crate) struct ChildWaiter {
    pub(crate) id: u64,
    pub(crate) parent: Instance,
    pub(crate) name: String,
    pub(crate) recursive: bool,
    pub(crate) co: GcRef,
    pub(crate) coroutine_root_key: u64,
    pub(crate) deadline: f64,
    pub(crate) warn_at: f64,
    pub(crate) warned: bool,
}

/// One queued scheduler resume.
#[derive(Clone, Copy, Debug)]
pub(crate) struct SchedulerItem {
    pub(crate) sequence: u64,
    pub(crate) thread_id: u64,
    pub(crate) co: Option<GcRef>,
    pub(crate) args_root_key: u64,
    pub(crate) args_count: usize,
    pub(crate) co_root_key: u64,
    pub(crate) task_wait: bool,
    pub(crate) wait_started: f64,
}

pub(crate) struct Timer {
    pub(crate) due: f64,
    pub(crate) item: SchedulerItem,
}

impl PartialEq for Timer {
    fn eq(&self, other: &Self) -> bool {
        self.due == other.due && self.item.sequence == other.item.sequence
    }
}

impl Eq for Timer {}

impl PartialOrd for Timer {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Timer {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        // Reversed: BinaryHeap is a max-heap but the earliest deadline wins.
        other
            .due
            .partial_cmp(&self.due)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| other.item.sequence.cmp(&self.item.sequence))
    }
}

/// Scheduler queues and clock.
pub(crate) struct SchedulerImpl {
    pub(crate) epoch: Instant,
    pub(crate) ready: VecDeque<SchedulerItem>,
    pub(crate) timers: BinaryHeap<Timer>,
    pub(crate) next_sequence: u64,
    pub(crate) processed_count: u64,
}

impl SchedulerImpl {
    pub(crate) fn new() -> Self {
        Self {
            epoch: Instant::now(),
            ready: VecDeque::new(),
            timers: BinaryHeap::new(),
            next_sequence: 1,
            processed_count: 0,
        }
    }

    pub(crate) fn now(&self) -> f64 {
        self.epoch.elapsed().as_secs_f64()
    }

    pub(crate) fn reserve_sequence(&mut self) -> u64 {
        let sequence = self.next_sequence;
        self.next_sequence += 1;
        sequence
    }

    pub(crate) fn push_ready(&mut self, item: SchedulerItem) {
        self.ready.push_back(item);
    }

    pub(crate) fn push_timer(&mut self, due: f64, item: SchedulerItem) {
        self.timers.push(Timer { due, item });
    }

    pub(crate) fn move_due_timers(&mut self, now: f64) {
        while self.timers.peek().is_some_and(|t| t.due <= now) {
            if let Some(timer) = self.timers.pop() {
                self.ready.push_back(timer.item);
            }
        }
    }
}

/// Everything the bridge owns besides the CLVM host.
pub(crate) struct BridgeState {
    pub(crate) bridge_id: u64,
    pub(crate) mode: crate::BridgeMode,
    pub(crate) instances: HashMap<u64, Instance>,
    pub(crate) game: Option<Instance>,
    pub(crate) workspace: Option<Instance>,
    pub(crate) class_parents: Rc<HashMap<String, String>>,
    pub(crate) real_to_virtual: HashMap<usize, u64>,
    pub(crate) virtual_to_real: HashMap<u64, usize>,
    pub(crate) roots: GcRef,
    pub(crate) methods: GcRef,
    pub(crate) active_root_keys: HashSet<u64>,
    pub(crate) next_root_key: u64,
    pub(crate) root_count: usize,
    pub(crate) instance_metatable: Option<GcRef>,
    pub(crate) signal_metatable: Option<GcRef>,
    pub(crate) connection_metatable: Option<GcRef>,
    pub(crate) drawing_metatable: Option<GcRef>,
    pub(crate) instance_metatable_root: u64,
    pub(crate) signal_metatable_root: u64,
    pub(crate) connection_metatable_root: u64,
    pub(crate) drawing_metatable_root: u64,
    pub(crate) next_instance_id: u64,
    pub(crate) next_signal_id: u64,
    pub(crate) next_thread_id: u64,
    pub(crate) threads: HashMap<u64, ScriptThread>,
    pub(crate) co_threads: HashMap<GcRef, u64>,
    pub(crate) last_script_id: u64,
    pub(crate) scheduler: SchedulerImpl,
    pub(crate) drawing: DrawingManagerImpl,
    pub(crate) signals: HashMap<u64, Signal>,
    pub(crate) child_waiters: Vec<ChildWaiter>,
    pub(crate) next_child_waiter_id: u64,
    pub(crate) wait_for_child_warn_time: f64,
    pub(crate) pressed_keys: Vec<String>,
    pub(crate) mouse_buttons: [bool; 2],
    pub(crate) focused: bool,
    pub(crate) logs: Vec<String>,
    pub(crate) log_handler: Option<LogHandler>,
    pub(crate) log_limit: usize,
    pub(crate) process: ProcessMemory,
    pub(crate) module_base: usize,
}

impl BridgeState {
    pub(crate) fn new(
        bridge_id: u64,
        mode: crate::BridgeMode,
        roots: GcRef,
        methods: GcRef,
    ) -> Self {
        Self {
            bridge_id,
            mode,
            instances: HashMap::new(),
            game: None,
            workspace: None,
            class_parents: Rc::new(build_class_hierarchy()),
            real_to_virtual: HashMap::new(),
            virtual_to_real: HashMap::new(),
            roots,
            methods,
            active_root_keys: HashSet::new(),
            next_root_key: 1,
            root_count: 0,
            instance_metatable: None,
            signal_metatable: None,
            connection_metatable: None,
            drawing_metatable: None,
            instance_metatable_root: 0,
            signal_metatable_root: 0,
            connection_metatable_root: 0,
            drawing_metatable_root: 0,
            next_instance_id: 1,
            next_signal_id: 1,
            next_thread_id: 1,
            threads: HashMap::new(),
            co_threads: HashMap::new(),
            last_script_id: 0,
            scheduler: SchedulerImpl::new(),
            drawing: DrawingManagerImpl::new(),
            signals: HashMap::new(),
            child_waiters: Vec::new(),
            next_child_waiter_id: 1,
            wait_for_child_warn_time: DEFAULT_WAIT_FOR_CHILD_WARN_TIME,
            pressed_keys: Vec::new(),
            mouse_buttons: [false, false],
            focused: false,
            logs: Vec::new(),
            log_handler: None,
            log_limit: 20_000,
            process: ProcessMemory::new(),
            module_base: 0,
        }
    }

    pub(crate) fn meta_instance(&self) -> GcRef {
        self.instance_metatable
            .expect("instance metatable installed")
    }

    pub(crate) fn meta_signal(&self) -> GcRef {
        self.signal_metatable.expect("signal metatable installed")
    }

    pub(crate) fn meta_connection(&self) -> GcRef {
        self.connection_metatable
            .expect("connection metatable installed")
    }

    pub(crate) fn meta_drawing(&self) -> GcRef {
        self.drawing_metatable.expect("drawing metatable installed")
    }
}

fn build_class_hierarchy() -> HashMap<String, String> {
    let mut parents = HashMap::new();
    let pairs: [(&str, &str); 79] = [
        ("DataModel", "Instance"),
        ("ServiceProvider", "Instance"),
        ("Workspace", "WorldRoot"),
        ("WorldRoot", "Model"),
        ("Model", "PVInstance"),
        ("PVInstance", "Instance"),
        ("BasePart", "PVInstance"),
        ("Part", "BasePart"),
        ("WedgePart", "BasePart"),
        ("CornerWedgePart", "BasePart"),
        ("TrussPart", "BasePart"),
        ("SpawnLocation", "Part"),
        ("Seat", "Part"),
        ("VehicleSeat", "BasePart"),
        ("MeshPart", "BasePart"),
        ("UnionOperation", "BasePart"),
        ("Terrain", "Instance"),
        ("Folder", "Instance"),
        ("Configuration", "Instance"),
        ("Player", "Instance"),
        ("Players", "Instance"),
        ("UserInputService", "Instance"),
        ("RunService", "Instance"),
        ("InsertService", "Instance"),
        ("Humanoid", "Instance"),
        ("Animator", "Instance"),
        ("Camera", "Instance"),
        ("Lighting", "Instance"),
        ("Atmosphere", "Instance"),
        ("Sky", "Instance"),
        ("BloomEffect", "Instance"),
        ("BlurEffect", "Instance"),
        ("SunRaysEffect", "Instance"),
        ("Team", "Instance"),
        ("Teams", "Instance"),
        ("Sound", "Instance"),
        ("SoundService", "Instance"),
        ("SpecialMesh", "Instance"),
        ("Weld", "Instance"),
        ("WeldConstraint", "Instance"),
        ("ClickDetector", "Instance"),
        ("ProximityPrompt", "Instance"),
        ("Tool", "Instance"),
        ("RemoteEvent", "Instance"),
        ("UnreliableRemoteEvent", "Instance"),
        ("RemoteFunction", "Instance"),
        ("BindableEvent", "Instance"),
        ("BindableFunction", "Instance"),
        ("LuaSourceContainer", "Instance"),
        ("BaseScript", "LuaSourceContainer"),
        ("Script", "BaseScript"),
        ("LocalScript", "BaseScript"),
        ("ModuleScript", "LuaSourceContainer"),
        ("ReplicatedStorage", "Instance"),
        ("ReplicatedFirst", "Instance"),
        ("ServerStorage", "Instance"),
        ("ServerScriptService", "Instance"),
        ("StarterPlayer", "Instance"),
        ("StarterPlayerScripts", "Instance"),
        ("StarterCharacterScripts", "Instance"),
        ("StarterGui", "Instance"),
        ("StarterPack", "Instance"),
        ("GuiBase2D", "Instance"),
        ("LayerCollector", "Instance"),
        ("ScreenGui", "LayerCollector"),
        ("GuiObject", "Instance"),
        ("Frame", "GuiObject"),
        ("TextLabel", "GuiObject"),
        ("TextButton", "GuiObject"),
        ("ImageLabel", "GuiObject"),
        ("ImageButton", "GuiObject"),
        ("ValueBase", "Instance"),
        ("StringValue", "ValueBase"),
        ("BoolValue", "ValueBase"),
        ("NumberValue", "ValueBase"),
        ("IntValue", "ValueBase"),
        ("ObjectValue", "ValueBase"),
        ("Vector3Value", "ValueBase"),
        ("Color3Value", "ValueBase"),
    ];
    for (class, parent) in pairs {
        parents.insert(class.to_string(), parent.to_string());
    }
    parents
}

// ---------------------------------------------------------------------------
// Small text and validation helpers
// ---------------------------------------------------------------------------

pub(crate) fn lower_ascii(text: &str) -> String {
    text.to_ascii_lowercase()
}

pub(crate) fn is_valid_class_name(text: &str) -> bool {
    if text.is_empty() || text.len() > MAX_CLASS_LENGTH {
        return false;
    }
    let mut chars = text.chars();
    match chars.next() {
        Some(c) if c.is_ascii_alphabetic() || c == '_' => {}
        _ => return false,
    }
    chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

pub(crate) fn is_valid_property_name(text: &str) -> bool {
    if text.is_empty() || text.len() > MAX_IDENTIFIER_LENGTH {
        return false;
    }
    text.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

pub(crate) fn sanitize_wait_seconds(seconds: f64) -> f64 {
    if !seconds.is_finite() || seconds < 0.0 {
        return 0.0;
    }
    if seconds > MAX_TASK_WAIT_SECONDS {
        return MAX_TASK_WAIT_SECONDS;
    }
    seconds
}

pub(crate) fn instance_path(instance: &Instance) -> String {
    let mut parts = Vec::new();
    let mut cursor = Some(instance.clone());
    for _ in 0..MAX_TREE_DEPTH {
        let Some(node) = cursor else { break };
        parts.push(node.name());
        cursor = node.parent();
    }
    parts.reverse();
    parts.join(".")
}

pub(crate) fn escape_quoted_name(name: &str) -> String {
    let mut out = String::with_capacity(name.len() + 8);
    for c in name.chars() {
        match c {
            '\\' | '"' => {
                out.push('\\');
                out.push(c);
            }
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            _ => out.push(c),
        }
    }
    out
}

pub(crate) fn find_named_in_subtree(root: &Instance, wanted: &str) -> Option<Instance> {
    if root.name() == wanted {
        return Some(root.clone());
    }
    let mut queue: Vec<Instance> = root.children();
    let mut index = 0;
    while index < queue.len() {
        let node = queue[index].clone();
        index += 1;
        if node.name() == wanted {
            return Some(node);
        }
        queue.extend(node.children());
    }
    None
}

// ---------------------------------------------------------------------------
// Logging
// ---------------------------------------------------------------------------

pub(crate) fn log(shared: &Shared, line: impl Into<String>) {
    let line = line.into();
    let mut state = shared.borrow_mut();
    if state.logs.len() >= state.log_limit {
        let drop_count = state.log_limit / 4;
        state.logs.drain(0..drop_count);
    }
    state.logs.push(line.clone());
    if let Some(handler) = state.log_handler.as_mut() {
        handler(&line);
    }
}

// ---------------------------------------------------------------------------
// GC roots
// ---------------------------------------------------------------------------

pub(crate) fn root_value(shared: &Shared, vm: &mut VMState, value: Value) -> u64 {
    let mut state = shared.borrow_mut();
    let key = state.next_root_key;
    state.next_root_key += 1;
    state.active_root_keys.insert(key);
    let roots = state.roots;
    if let Some(table) = vm.table_mut(roots) {
        table.raw_set(Value::Number(key as f64), value);
    }
    vm.write_barrier_val(roots, value);
    state.root_count += 1;
    key
}

pub(crate) fn update_root(shared: &Shared, vm: &mut VMState, key: u64, value: Value) {
    if key == 0 {
        return;
    }
    let state = shared.borrow_mut();
    if !state.active_root_keys.contains(&key) {
        return;
    }
    let roots = state.roots;
    if let Some(table) = vm.table_mut(roots) {
        table.raw_set(Value::Number(key as f64), value);
    }
    vm.write_barrier_val(roots, value);
}

pub(crate) fn get_root(shared: &Shared, vm: &mut VMState, key: u64) -> Value {
    if key == 0 {
        return Value::Nil;
    }
    let state = shared.borrow();
    if !state.active_root_keys.contains(&key) {
        return Value::Nil;
    }
    let roots = state.roots;
    vm.table_get(roots, Value::Number(key as f64))
}

pub(crate) fn release_root(shared: &Shared, vm: &mut VMState, key: u64) {
    if key == 0 {
        return;
    }
    let mut state = shared.borrow_mut();
    if state.active_root_keys.remove(&key) {
        let roots = state.roots;
        if let Some(table) = vm.table_mut(roots) {
            table.raw_set(Value::Number(key as f64), Value::Nil);
        }
        state.root_count = state.root_count.saturating_sub(1);
    }
}

pub(crate) fn has_root(shared: &Shared, key: u64) -> bool {
    shared.borrow().active_root_keys.contains(&key)
}

pub(crate) fn root_count(shared: &Shared) -> usize {
    shared.borrow().root_count
}

// ---------------------------------------------------------------------------
// Userdata payloads
// ---------------------------------------------------------------------------

fn encode_payload(values: &[u64]) -> UserdataPayload {
    let mut bytes = Vec::with_capacity(values.len() * 8);
    for value in values {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    UserdataPayload::Bytes(bytes)
}

pub(crate) fn decode_payload(vm: &VMState, userdata: GcRef, tag: i32) -> Option<Vec<u64>> {
    let object = vm.userdata(userdata)?;
    if object.tag != tag {
        return None;
    }
    let UserdataPayload::Bytes(bytes) = &object.payload else {
        return None;
    };
    if bytes.len() % 8 != 0 || bytes.is_empty() {
        return None;
    }
    let mut out = Vec::with_capacity(bytes.len() / 8);
    for chunk in bytes.chunks_exact(8) {
        let mut raw = [0u8; 8];
        raw.copy_from_slice(chunk);
        out.push(u64::from_le_bytes(raw));
    }
    Some(out)
}

fn userdata_of(value: Value) -> Option<GcRef> {
    match value {
        Value::Userdata(r) => Some(r),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// Instance / signal / connection / drawing handles
// ---------------------------------------------------------------------------

pub(crate) fn create_instance_internal(
    shared: &Shared,
    parent: Option<&Instance>,
    class_name: &str,
    name: &str,
) -> Instance {
    let mut state = shared.borrow_mut();
    let id = state.next_instance_id;
    state.next_instance_id += 1;
    let display_name = if name.is_empty() {
        class_name.to_string()
    } else {
        name.to_string()
    };
    let instance = Instance::new(
        state.bridge_id,
        id,
        class_name.to_string(),
        display_name,
        state.class_parents.clone(),
    );
    state.instances.insert(id, instance.clone());
    drop(state);
    if let Some(parent) = parent {
        instance.set_parent(Some(parent));
        parent.add_child(&instance);
    }
    instance
}

pub(crate) fn create_instance(
    shared: &Shared,
    vm: &mut VMState,
    parent: Option<&Instance>,
    class_name: &str,
    name: &str,
) -> Result<Instance> {
    if !is_valid_class_name(class_name) {
        return Err(Error::new(format!("invalid class name '{class_name}'")));
    }
    if name.len() > MAX_NAME_LENGTH {
        return Err(Error::new(format!(
            "instance name exceeds {MAX_NAME_LENGTH} bytes"
        )));
    }
    if let Some(parent) = parent {
        if parent.owner_id() != shared.borrow().bridge_id || parent.is_destroyed() {
            return Err(Error::new("parent instance is not alive in this bridge"));
        }
    }
    let instance = create_instance_internal(shared, None, class_name, name);
    if let Some(parent) = parent {
        if let Err(error) = set_parent(shared, vm, &instance, Some(parent), None) {
            let _ = destroy_instance(shared, vm, &instance, None);
            return Err(error);
        }
    }
    Ok(instance)
}

pub(crate) fn attach_child(parent: &Instance, child: &Instance) {
    parent.add_child(child);
}

pub(crate) fn detach_child(parent: &Instance, child: &Instance) {
    parent.remove_child(child);
}

pub(crate) fn get_signal(shared: &Shared, instance: &Instance, name: &str) -> Signal {
    if let Some(existing) = instance.find_signal(name) {
        return existing;
    }
    let mut state = shared.borrow_mut();
    let id = state.next_signal_id;
    state.next_signal_id += 1;
    let signal = Signal::new(state.bridge_id, instance, id, name.to_string());
    state.signals.insert(id, signal.clone());
    instance
        .0
        .signals
        .borrow_mut()
        .entry(name.to_string())
        .or_insert_with(|| signal.clone());
    signal
}

pub(crate) fn instance_value(shared: &Shared, vm: &mut VMState, instance: &Instance) -> Value {
    if instance.owner_id() != shared.borrow().bridge_id || instance.is_destroyed() {
        return Value::Nil;
    }
    if let Some(userdata) = instance.0.userdata.get() {
        return Value::Userdata(userdata);
    }
    let mut state = shared.borrow_mut();
    let owner = state.bridge_id;
    let id = instance.id();
    let metatable = state.meta_instance();
    let encoded = encode_payload(&[owner, id]);
    let userdata = vm.new_userdata(encoded, 0, TAG_INSTANCE);
    if let Some(object) = vm.userdata_mut(userdata) {
        object.metatable = Some(metatable);
    }
    vm.write_barrier(userdata, metatable);
    instance.0.userdata.set(Some(userdata));
    let root = {
        let key = state.next_root_key;
        state.next_root_key += 1;
        state.active_root_keys.insert(key);
        let roots = state.roots;
        if let Some(table) = vm.table_mut(roots) {
            table.raw_set(Value::Number(key as f64), Value::Userdata(userdata));
        }
        vm.write_barrier_val(roots, Value::Userdata(userdata));
        state.root_count += 1;
        key
    };
    instance.0.userdata_root_key.set(root);
    Value::Userdata(userdata)
}

pub(crate) fn instance_from_value(shared: &Shared, vm: &VMState, value: Value) -> Option<Instance> {
    let userdata = userdata_of(value)?;
    let payload = decode_payload(vm, userdata, TAG_INSTANCE)?;
    let [owner, id] = payload.as_slice() else {
        return None;
    };
    let state = shared.borrow();
    if *owner != state.bridge_id {
        return None;
    }
    let instance = state.instances.get(id)?.clone();
    if instance.is_destroyed() {
        return None;
    }
    Some(instance)
}

pub(crate) fn instance_from_handle(
    shared: &Shared,
    vm: &VMState,
    value: Value,
) -> Option<Instance> {
    let userdata = userdata_of(value)?;
    let payload = decode_payload(vm, userdata, TAG_INSTANCE)?;
    let [owner, id] = payload.as_slice() else {
        return None;
    };
    let state = shared.borrow();
    if *owner != state.bridge_id {
        return None;
    }
    state.instances.get(id).cloned()
}

pub(crate) fn signal_value(shared: &Shared, vm: &mut VMState, signal: &Signal) -> Value {
    if signal.owner_id() != shared.borrow().bridge_id {
        return Value::Nil;
    }
    if let Some(userdata) = signal.0.userdata.get() {
        return Value::Userdata(userdata);
    }
    let mut state = shared.borrow_mut();
    let owner = state.bridge_id;
    let id = signal.id();
    let metatable = state.meta_signal();
    let encoded = encode_payload(&[owner, id]);
    let userdata = vm.new_userdata(encoded, 0, TAG_SIGNAL);
    if let Some(object) = vm.userdata_mut(userdata) {
        object.metatable = Some(metatable);
    }
    vm.write_barrier(userdata, metatable);
    signal.0.userdata.set(Some(userdata));
    let root = {
        let key = state.next_root_key;
        state.next_root_key += 1;
        state.active_root_keys.insert(key);
        let roots = state.roots;
        if let Some(table) = vm.table_mut(roots) {
            table.raw_set(Value::Number(key as f64), Value::Userdata(userdata));
        }
        vm.write_barrier_val(roots, Value::Userdata(userdata));
        state.root_count += 1;
        key
    };
    signal.0.userdata_root_key.set(root);
    Value::Userdata(userdata)
}

pub(crate) fn signal_from_value(shared: &Shared, vm: &VMState, value: Value) -> Option<Signal> {
    let userdata = userdata_of(value)?;
    let payload = decode_payload(vm, userdata, TAG_SIGNAL)?;
    let [owner, id] = payload.as_slice() else {
        return None;
    };
    let state = shared.borrow();
    if *owner != state.bridge_id {
        return None;
    }
    state.signals.get(id).cloned()
}

pub(crate) fn connection_value(
    shared: &Shared,
    vm: &mut VMState,
    connection: &Connection,
) -> Value {
    if let Some(userdata) = connection.0.userdata.get() {
        return Value::Userdata(userdata);
    }
    let signal = connection.signal();
    let Some(signal) = signal else {
        return Value::Nil;
    };
    if signal.owner_id() != shared.borrow().bridge_id {
        return Value::Nil;
    }
    let mut state = shared.borrow_mut();
    let owner = state.bridge_id;
    let metatable = state.meta_connection();
    let encoded = encode_payload(&[owner, signal.id(), connection.id()]);
    let userdata = vm.new_userdata(encoded, 0, TAG_CONNECTION);
    if let Some(object) = vm.userdata_mut(userdata) {
        object.metatable = Some(metatable);
    }
    vm.write_barrier(userdata, metatable);
    connection.0.userdata.set(Some(userdata));
    let root = {
        let key = state.next_root_key;
        state.next_root_key += 1;
        state.active_root_keys.insert(key);
        let roots = state.roots;
        if let Some(table) = vm.table_mut(roots) {
            table.raw_set(Value::Number(key as f64), Value::Userdata(userdata));
        }
        vm.write_barrier_val(roots, Value::Userdata(userdata));
        state.root_count += 1;
        key
    };
    connection.0.userdata_root_key.set(root);
    Value::Userdata(userdata)
}

pub(crate) fn connection_from_value(
    shared: &Shared,
    vm: &VMState,
    value: Value,
) -> Option<Connection> {
    let userdata = userdata_of(value)?;
    let payload = decode_payload(vm, userdata, TAG_CONNECTION)?;
    let [owner, signal_id, connection_id] = payload.as_slice() else {
        return None;
    };
    let state = shared.borrow();
    if *owner != state.bridge_id {
        return None;
    }
    state
        .signals
        .get(signal_id)?
        .find_connection(*connection_id)
}

pub(crate) fn drawing_value(shared: &Shared, vm: &mut VMState, drawing_id: u64) -> Value {
    let state = shared.borrow();
    let metatable = state.meta_drawing();
    let owner = state.bridge_id;
    drop(state);
    let encoded = encode_payload(&[owner, drawing_id]);
    let userdata = vm.new_userdata(encoded, 0, TAG_DRAWING);
    if let Some(object) = vm.userdata_mut(userdata) {
        object.metatable = Some(metatable);
    }
    vm.write_barrier(userdata, metatable);
    Value::Userdata(userdata)
}

pub(crate) fn drawing_from_value(shared: &Shared, vm: &VMState, value: Value) -> Option<u64> {
    let userdata = userdata_of(value)?;
    let payload = decode_payload(vm, userdata, TAG_DRAWING)?;
    let [owner, drawing_id] = payload.as_slice() else {
        return None;
    };
    let state = shared.borrow();
    if *owner != state.bridge_id {
        return None;
    }
    state.drawing.objects.get(drawing_id).map(|d| d.id)
}

// ---------------------------------------------------------------------------
// Variant conversion through the live instance codec
// ---------------------------------------------------------------------------

pub(crate) fn to_lua(shared: &Shared, vm: &mut VMState, variant: &ReflectionVariant) -> Value {
    let encode = |vm: &mut VMState, instance: &Instance| instance_value(shared, vm, instance);
    let decode = |vm: &VMState, value: Value| instance_from_value(shared, vm, value);
    variant_to_clvm(
        vm,
        variant,
        VariantObjectCodec {
            encode: Some(&encode),
            decode: Some(&decode),
        },
    )
}

pub(crate) fn from_lua(shared: &Shared, vm: &mut VMState, value: Value) -> ReflectionVariant {
    let encode = |vm: &mut VMState, instance: &Instance| instance_value(shared, vm, instance);
    let decode = |vm: &VMState, value: Value| instance_from_value(shared, vm, value);
    clvm_to_variant(
        vm,
        value,
        VariantObjectCodec {
            encode: Some(&encode),
            decode: Some(&decode),
        },
    )
}

// ---------------------------------------------------------------------------
// Properties and attributes
// ---------------------------------------------------------------------------

pub(crate) fn is_public_signal_name(name: &str) -> bool {
    matches!(
        name,
        "Changed"
            | "ChildAdded"
            | "ChildRemoved"
            | "DescendantAdded"
            | "DescendantRemoved"
            | "AncestryChanged"
            | "Destroying"
    )
}

pub(crate) fn is_reserved_member_name(shared: &Shared, vm: &mut VMState, name: &str) -> bool {
    if name == "ClassName" {
        return true;
    }
    if is_public_signal_name(name) {
        return true;
    }
    let methods = shared.borrow().methods;
    let key = vm.intern_str(&format!("instance:{name}"));
    !vm.table_get(methods, Value::String(key)).is_nil()
}

pub(crate) fn default_value_for_class(
    shared: &Shared,
    class_name: &str,
    property: &str,
) -> Option<ReflectionVariant> {
    let (workspace, parents) = {
        let state = shared.borrow();
        (state.workspace.clone(), state.class_parents.clone())
    };
    if class_name == "DataModel" && property == "Workspace" {
        if let Some(workspace) = workspace {
            return Some(ReflectionVariant::make_object(workspace));
        }
    }

    let mut current = class_name.to_string();
    for _ in 0..64 {
        let class = current.as_str();
        if class == "Instance" {
            if property == "Archivable" {
                return Some(ReflectionVariant::make_bool(true));
            }
            break;
        }
        let found = match class {
            "DataModel" => match property {
                "PlaceId" | "GameId" | "CreatorId" => Some(ReflectionVariant::make_integer(0)),
                "PlaceVersion" => Some(ReflectionVariant::make_integer(1)),
                "JobId" => Some(ReflectionVariant::make_string("RobloxBridge")),
                _ => None,
            },
            "Workspace" | "WorldRoot" => match property {
                "Gravity" => Some(ReflectionVariant::make_number(196.2)),
                "FallenPartsDestroyHeight" => Some(ReflectionVariant::make_number(-500.0)),
                "DistributedGameTime" => Some(ReflectionVariant::make_number(0.0)),
                _ => None,
            },
            "BasePart" => match property {
                "Anchored" => Some(ReflectionVariant::make_bool(false)),
                "CanCollide" => Some(ReflectionVariant::make_bool(true)),
                "Transparency" | "Reflectance" => Some(ReflectionVariant::make_number(0.0)),
                "Size" => Some(ReflectionVariant::make_vector3(4.0, 1.0, 2.0)),
                "Position" => Some(ReflectionVariant::make_vector3(0.0, 0.0, 0.0)),
                "CFrame" => Some(ReflectionVariant::make_identity_coordinate_frame(
                    0.0, 0.0, 0.0,
                )),
                "Color" | "Color3" => Some(ReflectionVariant::make_color3(0.639, 0.635, 0.647)),
                "Material" => Some(ReflectionVariant::make_enum_item(
                    "Material", "Plastic", 256,
                )),
                "Shape" => Some(ReflectionVariant::make_enum_item("PartType", "Block", 0)),
                "Massless" | "Locked" => Some(ReflectionVariant::make_bool(false)),
                "CastShadow" => Some(ReflectionVariant::make_bool(true)),
                _ => None,
            },
            "MeshPart" => match property {
                "MeshId" | "TextureId" => Some(ReflectionVariant::make_string("")),
                _ => None,
            },
            "Model" => match property {
                "PrimaryPart" => Some(ReflectionVariant::make_nil()),
                _ => None,
            },
            "Lighting" => match property {
                "ClockTime" => Some(ReflectionVariant::make_number(14.0)),
                "Brightness" => Some(ReflectionVariant::make_number(2.0)),
                "Ambient" => Some(ReflectionVariant::make_color3(0.137, 0.137, 0.137)),
                "GlobalShadows" => Some(ReflectionVariant::make_bool(true)),
                "FogEnd" => Some(ReflectionVariant::make_number(100000.0)),
                _ => None,
            },
            "Terrain" => match property {
                "WaterTransparency" => Some(ReflectionVariant::make_number(0.3)),
                "WaterColor" => Some(ReflectionVariant::make_color3(0.125, 0.188, 0.25)),
                _ => None,
            },
            "Player" => match property {
                "UserId" => Some(ReflectionVariant::make_integer(1)),
                "DisplayName" => Some(ReflectionVariant::make_string("Player")),
                "AccountAge" => Some(ReflectionVariant::make_integer(0)),
                "Character" | "Team" => Some(ReflectionVariant::make_nil()),
                _ => None,
            },
            "Players" => match property {
                "LocalPlayer" => Some(ReflectionVariant::make_nil()),
                "MaxPlayers" => Some(ReflectionVariant::make_integer(8)),
                "RespawnTime" => Some(ReflectionVariant::make_number(5.0)),
                _ => None,
            },
            "Camera" => match property {
                "FieldOfView" => Some(ReflectionVariant::make_number(70.0)),
                "CameraType" => Some(ReflectionVariant::make_enum_item("CameraType", "Custom", 0)),
                "CFrame" | "Focus" => Some(ReflectionVariant::make_identity_coordinate_frame(
                    0.0, 0.0, 0.0,
                )),
                "CameraSubject" => Some(ReflectionVariant::make_nil()),
                _ => None,
            },
            "Humanoid" => match property {
                "Health" | "MaxHealth" => Some(ReflectionVariant::make_number(100.0)),
                "WalkSpeed" => Some(ReflectionVariant::make_number(16.0)),
                "JumpPower" => Some(ReflectionVariant::make_number(50.0)),
                "JumpHeight" => Some(ReflectionVariant::make_number(7.2)),
                "HipHeight" => Some(ReflectionVariant::make_number(2.0)),
                "DisplayName" => Some(ReflectionVariant::make_string("")),
                _ => None,
            },
            "Sound" => match property {
                "Volume" => Some(ReflectionVariant::make_number(0.5)),
                "Playing" | "Looped" => Some(ReflectionVariant::make_bool(false)),
                "SoundId" => Some(ReflectionVariant::make_string("")),
                "TimePosition" => Some(ReflectionVariant::make_number(0.0)),
                _ => None,
            },
            "Tool" => match property {
                "Enabled" | "CanBeDropped" | "RequiresHandle" => {
                    Some(ReflectionVariant::make_bool(true))
                }
                "ToolTip" => Some(ReflectionVariant::make_string("")),
                _ => None,
            },
            "ClickDetector" => match property {
                "MaxActivationDistance" => Some(ReflectionVariant::make_number(32.0)),
                _ => None,
            },
            "SpecialMesh" => match property {
                "Scale" => Some(ReflectionVariant::make_vector3(1.0, 1.0, 1.0)),
                "Offset" => Some(ReflectionVariant::make_vector3(0.0, 0.0, 0.0)),
                "MeshType" => Some(ReflectionVariant::make_enum_item("MeshType", "Head", 0)),
                _ => None,
            },
            "Team" => match property {
                "Score" => Some(ReflectionVariant::make_integer(0)),
                "TeamColor" => Some(ReflectionVariant::make_brick_color(
                    194,
                    "Medium stone grey",
                )),
                _ => None,
            },
            "WeldConstraint" => match property {
                "Enabled" => Some(ReflectionVariant::make_bool(true)),
                _ => None,
            },
            "Weld" => match property {
                "Part0" | "Part1" => Some(ReflectionVariant::make_nil()),
                _ => None,
            },
            "ScreenGui" => match property {
                "Enabled" | "ResetOnSpawn" => Some(ReflectionVariant::make_bool(true)),
                _ => None,
            },
            "GuiObject" | "Frame" | "TextLabel" | "TextButton" | "ImageLabel" | "ImageButton" => {
                match property {
                    "Visible" => Some(ReflectionVariant::make_bool(true)),
                    "BackgroundTransparency" => Some(ReflectionVariant::make_number(0.0)),
                    "Position" | "AnchorPoint" => {
                        Some(ReflectionVariant::make_udim2(0.0, 0, 0.0, 0))
                    }
                    "Size" => Some(ReflectionVariant::make_udim2(0.0, 100, 0.0, 100)),
                    "Text" => Some(ReflectionVariant::make_string("")),
                    "TextColor3" => Some(ReflectionVariant::make_color3(0.0, 0.0, 0.0)),
                    "TextSize" => Some(ReflectionVariant::make_integer(14)),
                    _ => None,
                }
            }
            "StringValue" => match property {
                "Value" => Some(ReflectionVariant::make_string("")),
                _ => None,
            },
            "BoolValue" => match property {
                "Value" => Some(ReflectionVariant::make_bool(false)),
                _ => None,
            },
            "NumberValue" | "IntValue" => match property {
                "Value" => Some(ReflectionVariant::make_number(0.0)),
                _ => None,
            },
            "ObjectValue" => match property {
                "Value" => Some(ReflectionVariant::make_nil()),
                _ => None,
            },
            "Vector3Value" => match property {
                "Value" => Some(ReflectionVariant::make_vector3(0.0, 0.0, 0.0)),
                _ => None,
            },
            "Color3Value" => match property {
                "Value" => Some(ReflectionVariant::make_color3(0.0, 0.0, 0.0)),
                _ => None,
            },
            _ => None,
        };
        if found.is_some() {
            return found;
        }
        match parents.get(class) {
            Some(parent) => current = parent.clone(),
            None => break,
        }
    }
    None
}

pub(crate) fn get_property(
    shared: &Shared,
    instance: &Instance,
    name: &str,
) -> Option<ReflectionVariant> {
    match name {
        "Name" => return Some(ReflectionVariant::make_string(instance.name())),
        "Parent" => {
            return Some(match instance.parent() {
                Some(parent) => ReflectionVariant::make_object(parent),
                None => ReflectionVariant::make_nil(),
            })
        }
        "ClassName" => return Some(ReflectionVariant::make_string(instance.class_name())),
        _ => {}
    }
    if let Some(value) = instance.0.properties.borrow().get(name) {
        return Some(value.clone());
    }
    default_value_for_class(shared, &instance.class_name(), name)
}

pub(crate) fn fire_property_changed(
    shared: &Shared,
    vm: &mut VMState,
    instance: &Instance,
    property_name: &str,
    caller: Option<GcRef>,
) {
    if instance.is_destroyed() {
        return;
    }
    let name_value = Value::String(vm.intern_str(property_name));
    fire_signal_on(shared, vm, instance, "Changed", &[name_value], caller);
    fire_signal_on(
        shared,
        vm,
        instance,
        &format!("PropertyChanged:{property_name}"),
        &[name_value],
        caller,
    );
}

pub(crate) fn set_property(
    shared: &Shared,
    vm: &mut VMState,
    instance: &Instance,
    name: &str,
    value: &ReflectionVariant,
    caller: Option<GcRef>,
) -> Result<()> {
    if instance.is_destroyed() {
        return Err(Error::new("instance is not alive"));
    }
    if !is_valid_property_name(name) {
        return Err(Error::new(format!("invalid property name '{name}'")));
    }
    if name == "ClassName" {
        return Err(Error::new("ClassName is read-only"));
    }
    if name == "Name" {
        if value.kind != crate::variant::VariantKind::String {
            return Err(Error::new("Name must be a string"));
        }
        if value.string_value.len() > MAX_NAME_LENGTH {
            return Err(Error::new(format!("Name exceeds {MAX_NAME_LENGTH} bytes")));
        }
        if instance.name() != value.string_value {
            *instance.0.name.borrow_mut() = value.string_value.clone();
            notify_child_waiters(shared, vm, instance);
            fire_property_changed(shared, vm, instance, "Name", caller);
        }
        return Ok(());
    }
    if name == "Parent" {
        return match value.kind {
            crate::variant::VariantKind::Nil => set_parent(shared, vm, instance, None, caller),
            crate::variant::VariantKind::Object => match &value.object {
                Some(parent) => set_parent(shared, vm, instance, Some(parent), caller),
                None => set_parent(shared, vm, instance, None, caller),
            },
            _ => Err(Error::new("Parent must be an Instance or nil")),
        };
    }
    if is_reserved_member_name(shared, vm, name) {
        return Err(Error::new(format!("property '{name}' is read-only")));
    }
    if value.kind == crate::variant::VariantKind::Nil {
        return Err(Error::new(format!(
            "cannot assign nil to property '{name}'"
        )));
    }
    if value.kind == crate::variant::VariantKind::String
        && value.string_value.len() > MAX_STRING_VALUE_LENGTH
    {
        return Err(Error::new(format!(
            "string property '{name}' exceeds {MAX_STRING_VALUE_LENGTH} bytes"
        )));
    }
    instance
        .0
        .properties
        .borrow_mut()
        .insert(name.to_string(), value.clone());
    fire_property_changed(shared, vm, instance, name, caller);
    Ok(())
}

pub(crate) fn get_attribute(instance: &Instance, name: &str) -> Option<ReflectionVariant> {
    instance.0.attributes.borrow().get(name).cloned()
}

pub(crate) fn set_attribute(
    shared: &Shared,
    vm: &mut VMState,
    instance: &Instance,
    name: &str,
    value: &ReflectionVariant,
    caller: Option<GcRef>,
) -> bool {
    if instance.is_destroyed() || !is_valid_property_name(name) {
        return false;
    }
    if value.kind == crate::variant::VariantKind::Nil {
        if instance.0.attributes.borrow_mut().remove(name).is_none() {
            return true;
        }
    } else {
        if value.kind == crate::variant::VariantKind::String
            && value.string_value.len() > MAX_STRING_VALUE_LENGTH
        {
            return false;
        }
        instance
            .0
            .attributes
            .borrow_mut()
            .insert(name.to_string(), value.clone());
    }
    let name_value = Value::String(vm.intern_str(name));
    fire_signal_on(
        shared,
        vm,
        instance,
        &format!("AttributeChanged:{name}"),
        &[name_value],
        caller,
    );
    true
}

// ---------------------------------------------------------------------------
// Parent / destroy
// ---------------------------------------------------------------------------

fn owns_instance(shared: &Shared, instance: &Instance) -> bool {
    instance.owner_id() == shared.borrow().bridge_id
}

pub(crate) fn set_parent(
    shared: &Shared,
    vm: &mut VMState,
    child: &Instance,
    new_parent: Option<&Instance>,
    caller: Option<GcRef>,
) -> Result<()> {
    if !owns_instance(shared, child) || child.is_destroyed() {
        return Err(Error::new("instance is not alive"));
    }
    if let Some(parent) = new_parent {
        if !owns_instance(shared, parent) || parent.is_destroyed() {
            return Err(Error::new("new parent is not alive"));
        }
        if parent == child || parent.is_descendant_of(child) {
            return Err(Error::new(format!(
                "attempt to parent '{}' to itself or its descendant",
                child.name()
            )));
        }
    }
    let old_parent = child.parent();
    let same = match (&old_parent, new_parent) {
        (None, None) => true,
        (Some(a), Some(b)) => a == b,
        _ => false,
    };
    if same {
        return Ok(());
    }

    if let Some(old) = &old_parent {
        detach_child(old, child);
    }
    child.set_parent(new_parent);
    if let Some(parent) = new_parent {
        attach_child(parent, child);
        notify_child_waiters(shared, vm, child);
    }

    let child_value = instance_value(shared, vm, child);
    let new_parent_value = match new_parent {
        Some(parent) => instance_value(shared, vm, parent),
        None => Value::Nil,
    };

    if let Some(old) = &old_parent {
        fire_signal_on(shared, vm, old, "ChildRemoved", &[child_value], caller);
        let mut cursor = Some(old.clone());
        for _ in 0..MAX_TREE_DEPTH {
            let Some(node) = cursor else { break };
            fire_signal_on(
                shared,
                vm,
                &node,
                "DescendantRemoved",
                &[child_value],
                caller,
            );
            cursor = node.parent();
        }
    }
    if let Some(parent) = new_parent {
        let mut cursor = Some(parent.clone());
        for _ in 0..MAX_TREE_DEPTH {
            let Some(node) = cursor else { break };
            fire_signal_on(shared, vm, &node, "DescendantAdded", &[child_value], caller);
            cursor = node.parent();
        }
        fire_signal_on(shared, vm, parent, "ChildAdded", &[child_value], caller);
    }

    fire_signal_on(
        shared,
        vm,
        child,
        "AncestryChanged",
        &[child_value, new_parent_value],
        caller,
    );
    let mut pending = child.children();
    while let Some(node) = pending.pop() {
        let node_value = instance_value(shared, vm, &node);
        let parent_value = match node.parent() {
            Some(parent) => instance_value(shared, vm, &parent),
            None => Value::Nil,
        };
        fire_signal_on(
            shared,
            vm,
            &node,
            "AncestryChanged",
            &[node_value, parent_value],
            caller,
        );
        pending.extend(node.children());
    }

    fire_property_changed(shared, vm, child, "Parent", caller);
    Ok(())
}

pub(crate) fn destroy_instance(
    shared: &Shared,
    vm: &mut VMState,
    instance: &Instance,
    caller: Option<GcRef>,
) -> Result<()> {
    if !owns_instance(shared, instance) {
        return Err(Error::new("instance does not belong to this bridge"));
    }
    if instance.is_destroyed() {
        return Ok(());
    }

    let mut subtree = vec![instance.clone()];
    let mut index = 0;
    while index < subtree.len() {
        let children = subtree[index].children();
        subtree.extend(children);
        index += 1;
    }

    for node in &subtree {
        if node.is_destroyed() {
            continue;
        }
        let value = instance_value(shared, vm, node);
        fire_signal_on(shared, vm, node, "Destroying", &[value], caller);
    }

    remove_waiters_for_instance(shared, vm, instance);

    if instance.parent().is_some() {
        let _ = set_parent(shared, vm, instance, None, caller);
    }

    for node in &subtree {
        node.0.destroyed.set(true);
        *node.0.parent.borrow_mut() = None;
        node.take_children();
        let real = node.0.real_address.get();
        if real != 0 {
            let mut state = shared.borrow_mut();
            state.real_to_virtual.remove(&real);
            state.virtual_to_real.remove(&node.id());
            drop(state);
            node.0.real_address.set(0);
        }
        let root = node.0.userdata_root_key.get();
        if root != 0 {
            release_root(shared, vm, root);
            node.0.userdata_root_key.set(0);
        }
        node.0.userdata.set(None);
        let signals: Vec<Signal> = node.0.signals.borrow().values().cloned().collect();
        for signal in signals {
            let ids = signal.0.connection_order.borrow().clone();
            for id in ids {
                disconnect(shared, vm, &signal, id);
            }
            discard_waiters(shared, vm, &signal);
            let root = signal.0.userdata_root_key.get();
            if root != 0 {
                release_root(shared, vm, root);
                signal.0.userdata_root_key.set(0);
                signal.0.userdata.set(None);
            }
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Signal connect / fire / wait
// ---------------------------------------------------------------------------

pub(crate) fn connect(
    shared: &Shared,
    vm: &mut VMState,
    signal: &Signal,
    callback: Value,
    once: bool,
) -> Connection {
    let callback_root = root_value(shared, vm, callback);
    let id = signal.0.next_connection_id.get();
    signal.0.next_connection_id.set(id + 1);
    let connection = Connection(Rc::new(crate::signal::ConnectionInner {
        id,
        signal: Rc::downgrade(&signal.0),
        callback_root_key: Cell::new(callback_root),
        userdata_root_key: Cell::new(0),
        userdata: Cell::new(None),
        once,
        connected: Cell::new(true),
    }));
    signal
        .0
        .connections
        .borrow_mut()
        .insert(id, connection.clone());
    signal.0.connection_order.borrow_mut().push(id);
    connection
}

pub(crate) fn disconnect(
    shared: &Shared,
    vm: &mut VMState,
    signal: &Signal,
    connection_id: u64,
) -> bool {
    let Some(connection) = signal.find_connection(connection_id) else {
        return false;
    };
    if !connection.connected() {
        return false;
    }
    connection.0.connected.set(false);
    let callback_root = connection.0.callback_root_key.get();
    if callback_root != 0 {
        release_root(shared, vm, callback_root);
        connection.0.callback_root_key.set(0);
    }
    let userdata_root = connection.0.userdata_root_key.get();
    if userdata_root != 0 {
        release_root(shared, vm, userdata_root);
        connection.0.userdata_root_key.set(0);
    }
    connection.0.userdata.set(None);
    signal
        .0
        .connection_order
        .borrow_mut()
        .retain(|id| *id != connection_id);
    true
}

pub(crate) fn signal_fire(
    shared: &Shared,
    vm: &mut VMState,
    signal: &Signal,
    args: &[Value],
    caller: Option<GcRef>,
) -> bool {
    let mut rooted = 0usize;
    for arg in args {
        if let Some(gc) = arg.as_gc() {
            vm.push_temp_root(gc);
            rooted += 1;
        }
    }
    let main = vm.main_thread();
    let caller = caller.unwrap_or(main);
    let order = signal.0.connection_order.borrow().clone();
    let label = format!("signal '{}' callback error: ", signal.name());
    for connection_id in order {
        let Some(connection) = signal.find_connection(connection_id) else {
            continue;
        };
        if !connection.connected() {
            continue;
        }
        let callback_root = connection.0.callback_root_key.get();
        if callback_root == 0 {
            continue;
        }
        let callback = get_root(shared, vm, callback_root);
        if connection.0.once {
            connection.0.connected.set(false);
            release_root(shared, vm, callback_root);
            connection.0.callback_root_key.set(0);
            let userdata_root = connection.0.userdata_root_key.get();
            if userdata_root != 0 {
                release_root(shared, vm, userdata_root);
                connection.0.userdata_root_key.set(0);
            }
            connection.0.userdata.set(None);
        }
        if !callback.is_callable() {
            log(
                shared,
                format!(
                    "signal '{}' dropped a non-callable connection",
                    signal.name()
                ),
            );
            continue;
        }
        invoke_callback_detached(shared, vm, Some(caller), callback, args, &label);
    }
    signal.0.connection_order.borrow_mut().retain(|id| {
        signal
            .find_connection(*id)
            .is_some_and(|connection| connection.connected())
    });

    let waiters = std::mem::take(&mut *signal.0.waiters.borrow_mut());
    for waiter in waiters {
        let coroutine_value = get_root(shared, vm, waiter.coroutine_root_key);
        let waiting = match coroutine_value {
            Value::Coroutine(r) => Some(r),
            _ => None,
        };
        if let Some(target) = waiting {
            let suspended = vm
                .coroutine(target)
                .is_some_and(|c| c.status == CoStatus::Suspended);
            if target == waiter.co && target != main && suspended {
                schedule_resume(shared, vm, target, args, 0.0);
            }
        }
        release_root(shared, vm, waiter.coroutine_root_key);
    }
    vm.pop_temp_root(rooted);
    true
}

pub(crate) fn signal_wait(
    shared: &Shared,
    vm: &mut VMState,
    signal: &Signal,
    co: GcRef,
) -> std::result::Result<(), clvm_core::VmSignal> {
    let main = vm.main_thread();
    let invalid = co == main || vm.coroutine(co).map(|c| c.caller.is_none()).unwrap_or(true);
    if invalid {
        return Err(VM::new(vm).runtime_error(
            Some(co),
            "attempt to yield from outside a coroutine",
            1,
        ));
    }
    let root_key = root_value(shared, vm, Value::Coroutine(co));
    let id = signal.0.next_waiter_id.get();
    signal.0.next_waiter_id.set(id + 1);
    signal.0.waiters.borrow_mut().push(crate::signal::Waiter {
        id,
        co,
        coroutine_root_key: root_key,
    });
    VM::new(vm).yield_current_coroutine(Some(co), &[])
}

pub(crate) fn discard_waiters(shared: &Shared, vm: &mut VMState, signal: &Signal) {
    let waiters = std::mem::take(&mut *signal.0.waiters.borrow_mut());
    for waiter in waiters {
        if waiter.coroutine_root_key != 0 {
            release_root(shared, vm, waiter.coroutine_root_key);
        }
    }
}

pub(crate) fn fire_signal_on(
    shared: &Shared,
    vm: &mut VMState,
    instance: &Instance,
    signal_name: &str,
    args: &[Value],
    caller: Option<GcRef>,
) -> bool {
    let signal = get_signal(shared, instance, signal_name);
    signal_fire(shared, vm, &signal, args, caller)
}

pub(crate) fn fire_signal_variants(
    shared: &Shared,
    vm: &mut VMState,
    instance: &Instance,
    signal_name: &str,
    args: &[ReflectionVariant],
) -> bool {
    if signal_name.is_empty() || signal_name.len() > MAX_IDENTIFIER_LENGTH {
        return false;
    }
    let values: Vec<Value> = args.iter().map(|a| to_lua(shared, vm, a)).collect();
    fire_signal_on(shared, vm, instance, signal_name, &values, None)
}

// ---------------------------------------------------------------------------
// Scripts, threads and scheduler
// ---------------------------------------------------------------------------

pub(crate) fn root_packed_args(shared: &Shared, vm: &mut VMState, args: &[Value]) -> (u64, usize) {
    if args.is_empty() {
        return (0, 0);
    }
    let count = args.len().min(MAX_TASK_ARGS);
    let packed = vm.new_table(count, 0);
    for (index, arg) in args.iter().take(count).enumerate() {
        let key = Value::Number((index + 1) as f64);
        if let Some(table) = vm.table_mut(packed) {
            table.raw_set(key, *arg);
        }
        vm.write_barrier_val(packed, *arg);
    }
    (root_value(shared, vm, Value::Table(packed)), count)
}

pub(crate) fn unpack_rooted_args(
    shared: &Shared,
    vm: &mut VMState,
    root_key: u64,
    count: usize,
) -> Vec<Value> {
    if root_key == 0 || count == 0 {
        return Vec::new();
    }
    let packed = get_root(shared, vm, root_key);
    let Value::Table(table) = packed else {
        return Vec::new();
    };
    let mut out = Vec::with_capacity(count);
    for index in 0..count {
        out.push(vm.table_get(table, Value::Number((index + 1) as f64)));
    }
    out
}

pub(crate) fn create_thread_record(
    shared: &Shared,
    vm: &mut VMState,
    name: &str,
    callable: Value,
    started_at: f64,
) -> (u64, GcRef) {
    let id = {
        let mut state = shared.borrow_mut();
        let id = state.next_thread_id;
        state.next_thread_id += 1;
        id
    };
    let co = vm.new_coroutine();
    if let Some(thread) = vm.coroutine_mut(co) {
        thread.status = CoStatus::Suspended;
    }
    vm.co_set(co, 0, callable);
    vm.co_set_top(co, 1);
    vm.write_barrier_val(co, callable);
    {
        let mut state = shared.borrow_mut();
        state.threads.insert(
            id,
            ScriptThread {
                id,
                name: name.to_string(),
                co: Some(co),
                ok: true,
                started_at,
                ..ScriptThread::default()
            },
        );
        state.co_threads.insert(co, id);
    }
    (id, co)
}

pub(crate) fn release_item_roots(shared: &Shared, vm: &mut VMState, item: &SchedulerItem) {
    if item.args_root_key != 0 {
        release_root(shared, vm, item.args_root_key);
    }
    if item.co_root_key != 0 {
        release_root(shared, vm, item.co_root_key);
    }
}

pub(crate) fn schedule_callable(
    shared: &Shared,
    vm: &mut VMState,
    delay_seconds: f64,
    callable: Value,
    args: &[Value],
) -> Option<u64> {
    if args.len() > MAX_TASK_ARGS {
        return None;
    }
    let mut rooted = 0usize;
    for arg in args {
        if let Some(gc) = arg.as_gc() {
            vm.push_temp_root(gc);
            rooted += 1;
        }
    }
    let delay = sanitize_wait_seconds(delay_seconds);
    let current = shared.borrow().scheduler.now();
    let sequence = shared.borrow_mut().scheduler.reserve_sequence();
    let mut item = SchedulerItem {
        sequence,
        thread_id: 0,
        co: None,
        args_root_key: 0,
        args_count: 0,
        co_root_key: 0,
        task_wait: false,
        wait_started: 0.0,
    };
    match callable {
        Value::Coroutine(co) => {
            let suspended = vm
                .coroutine(co)
                .map(|c| c.status == CoStatus::Suspended)
                .unwrap_or(false);
            if !suspended {
                vm.pop_temp_root(rooted);
                return None;
            }
            let thread_id = shared.borrow().co_threads.get(&co).copied().unwrap_or(0);
            item.thread_id = thread_id;
            item.co = Some(co);
            if thread_id == 0 {
                item.co_root_key = root_value(shared, vm, callable);
            }
        }
        _ if callable.is_callable() => {
            let (thread_id, co) = create_thread_record(shared, vm, "=task", callable, 0.0);
            item.thread_id = thread_id;
            item.co = Some(co);
        }
        _ => {
            vm.pop_temp_root(rooted);
            return None;
        }
    }
    let (args_root, args_count) = root_packed_args(shared, vm, args);
    item.args_root_key = args_root;
    item.args_count = args_count;
    let thread_id = item.thread_id;
    {
        let mut state = shared.borrow_mut();
        if delay <= 0.0 {
            state.scheduler.push_ready(item);
        } else {
            state.scheduler.push_timer(current + delay, item);
        }
    }
    vm.pop_temp_root(rooted);
    Some(thread_id)
}

pub(crate) fn schedule_resume(
    shared: &Shared,
    vm: &mut VMState,
    co: GcRef,
    args: &[Value],
    delay_seconds: f64,
) -> bool {
    if args.len() > MAX_TASK_ARGS {
        return false;
    }
    if vm.coroutine(co).map(|c| c.status) != Some(CoStatus::Suspended) {
        return false;
    }
    let mut rooted = 0usize;
    for arg in args {
        if let Some(gc) = arg.as_gc() {
            vm.push_temp_root(gc);
            rooted += 1;
        }
    }
    let thread_id = shared.borrow().co_threads.get(&co).copied().unwrap_or(0);
    let sequence = shared.borrow_mut().scheduler.reserve_sequence();
    let mut item = SchedulerItem {
        sequence,
        thread_id,
        co: Some(co),
        args_root_key: 0,
        args_count: 0,
        co_root_key: 0,
        task_wait: false,
        wait_started: 0.0,
    };
    if thread_id == 0 {
        item.co_root_key = root_value(shared, vm, Value::Coroutine(co));
    }
    let (args_root, args_count) = root_packed_args(shared, vm, args);
    item.args_root_key = args_root;
    item.args_count = args_count;
    let delay = sanitize_wait_seconds(delay_seconds);
    let current = shared.borrow().scheduler.now();
    {
        let mut state = shared.borrow_mut();
        if delay <= 0.0 {
            state.scheduler.push_ready(item);
        } else {
            state.scheduler.push_timer(current + delay, item);
        }
    }
    vm.pop_temp_root(rooted);
    true
}

pub(crate) fn schedule_wait(shared: &Shared, vm: &mut VMState, co: GcRef, seconds: f64) -> u64 {
    if vm.coroutine(co).is_none() {
        return 0;
    }
    let wait_seconds = sanitize_wait_seconds(seconds);
    let current = shared.borrow().scheduler.now();
    let thread_id = shared.borrow().co_threads.get(&co).copied().unwrap_or(0);
    let sequence = shared.borrow_mut().scheduler.reserve_sequence();
    let mut item = SchedulerItem {
        sequence,
        thread_id,
        co: Some(co),
        args_root_key: 0,
        args_count: 0,
        co_root_key: 0,
        task_wait: true,
        wait_started: current,
    };
    if thread_id == 0 {
        item.co_root_key = root_value(shared, vm, Value::Coroutine(co));
    }
    let wait_id = item.sequence;
    shared
        .borrow_mut()
        .scheduler
        .push_timer(current + wait_seconds, item);
    wait_id
}

pub(crate) fn invoke_callback_detached(
    shared: &Shared,
    vm: &mut VMState,
    caller: Option<GcRef>,
    callback: Value,
    args: &[Value],
    error_label: &str,
) -> bool {
    if !callback.is_callable() {
        return false;
    }
    let mut rooted = 0usize;
    if let Some(gc) = callback.as_gc() {
        vm.push_temp_root(gc);
        rooted += 1;
    }
    for arg in args {
        if let Some(gc) = arg.as_gc() {
            vm.push_temp_root(gc);
            rooted += 1;
        }
    }
    let co = vm.new_coroutine();
    if let Some(thread) = vm.coroutine_mut(co) {
        thread.status = CoStatus::Suspended;
    }
    vm.co_set(co, 0, callback);
    vm.co_set_top(co, 1);
    vm.write_barrier_val(co, callback);
    let caller = caller.unwrap_or_else(|| vm.main_thread());
    let result = VM::new(vm).resume_coroutine(Some(caller), Some(co), args);
    if !result.ok {
        log(shared, format!("{error_label}{}", result.error_message));
        if !result.traceback.is_empty() && result.traceback != result.error_message {
            log(shared, result.traceback.clone());
        }
    }
    vm.pop_temp_root(rooted);
    result.ok
}

pub(crate) fn resume_coroutine_untracked(
    shared: &Shared,
    vm: &mut VMState,
    co: GcRef,
    args: &[Value],
    caller: Option<GcRef>,
) -> bool {
    if vm.coroutine(co).map(|c| c.status) != Some(CoStatus::Suspended) {
        return false;
    }
    let caller = caller.unwrap_or_else(|| vm.main_thread());
    let result = VM::new(vm).resume_coroutine(Some(caller), Some(co), args);
    if !result.ok {
        log(
            shared,
            format!("coroutine failed: {}", result.error_message),
        );
        if !result.traceback.is_empty() && result.traceback != result.error_message {
            log(shared, result.traceback.clone());
        }
        return false;
    }
    true
}

pub(crate) fn resume_now_lua(
    shared: &Shared,
    vm: &mut VMState,
    caller: Option<GcRef>,
    callable: Value,
    args: &[Value],
) -> bool {
    if args.len() > MAX_TASK_ARGS {
        return false;
    }
    let caller = caller.unwrap_or_else(|| vm.main_thread());
    if let Value::Coroutine(co) = callable {
        if vm.coroutine(co).map(|c| c.status) != Some(CoStatus::Suspended) {
            return false;
        }
        let thread_id = shared.borrow().co_threads.get(&co).copied().unwrap_or(0);
        if thread_id != 0 {
            resume_thread_record(shared, vm, thread_id, args, Some(caller));
            return true;
        }
        resume_coroutine_untracked(shared, vm, co, args, Some(caller));
        return true;
    }
    if !callable.is_callable() {
        return false;
    }
    let now = shared.borrow().scheduler.now();
    let (thread_id, co) = create_thread_record(shared, vm, "=task.spawn", callable, now);
    let result = VM::new(vm).resume_coroutine(Some(caller), Some(co), args);
    if result.ok && result.yielded {
        return true;
    }
    finish_thread_resume(shared, vm, thread_id, result);
    true
}

pub(crate) fn finish_thread_resume(
    shared: &Shared,
    vm: &mut VMState,
    thread_id: u64,
    result: clvm_core::CallResult,
) {
    let mut header: Option<(String, String, String)> = None;
    let (finished_co, values) = {
        let mut state = shared.borrow_mut();
        let now = state.scheduler.now();
        let Some(thread) = state.threads.get_mut(&thread_id) else {
            return;
        };
        let finished_co = thread.co.take();
        thread.completed = true;
        thread.ok = result.ok;
        thread.elapsed_seconds = if thread.started_at > 0.0 {
            (now - thread.started_at).max(0.0)
        } else {
            0.0
        };
        let values = if !result.ok {
            thread.error_message = result.error_message.clone();
            thread.traceback = result.traceback.clone();
            header = Some((
                thread.name.clone(),
                result.error_message.clone(),
                result.traceback.clone(),
            ));
            Vec::new()
        } else {
            result.values.clone()
        };
        (finished_co, values)
    };
    if let Some(co) = finished_co {
        shared.borrow_mut().co_threads.remove(&co);
    }
    if let Some((name, message, traceback)) = header {
        log(shared, format!("script '{name}' failed: {message}"));
        if !traceback.is_empty() && traceback != message {
            log(shared, traceback);
        }
        return;
    }
    let converted: Vec<ReflectionVariant> = values
        .iter()
        .map(|value| from_lua(shared, vm, *value))
        .collect();
    if let Some(thread) = shared.borrow_mut().threads.get_mut(&thread_id) {
        thread.values = converted;
    }
}

pub(crate) fn resume_thread_record(
    shared: &Shared,
    vm: &mut VMState,
    thread_id: u64,
    args: &[Value],
    caller: Option<GcRef>,
) -> bool {
    let record = {
        let state = shared.borrow();
        state
            .threads
            .get(&thread_id)
            .map(|thread| (thread.co, thread.started_at, thread.completed))
    };
    let Some((co, started_at, completed)) = record else {
        return false;
    };
    let Some(co) = co else {
        return false;
    };
    if completed {
        return false;
    }
    if vm.coroutine(co).map(|c| c.status) != Some(CoStatus::Suspended) {
        let message = "cannot resume non-suspended script thread";
        let error_value = Value::String(vm.intern_str(message));
        let failure = clvm_core::CallResult::failure(message, error_value, message);
        finish_thread_resume(shared, vm, thread_id, failure);
        return false;
    }
    if started_at <= 0.0 {
        let now = shared.borrow().scheduler.now();
        if let Some(thread) = shared.borrow_mut().threads.get_mut(&thread_id) {
            thread.started_at = now;
        }
    }
    let caller = caller.unwrap_or_else(|| vm.main_thread());
    let result = VM::new(vm).resume_coroutine(Some(caller), Some(co), args);
    if result.ok && result.yielded {
        return true;
    }
    let ok = result.ok;
    finish_thread_resume(shared, vm, thread_id, result);
    ok
}

pub(crate) fn pump(shared: &Shared, vm: &mut VMState) -> bool {
    let mut did_work = false;
    let mut processed = 0usize;
    {
        let now = shared.borrow().scheduler.now();
        process_child_waiters(shared, vm, now);
    }
    while processed < MAX_READY_PER_PUMP {
        let now = shared.borrow().scheduler.now();
        process_child_waiters(shared, vm, now);
        let item = {
            let mut state = shared.borrow_mut();
            state.scheduler.move_due_timers(now);
            state.scheduler.ready.pop_front()
        };
        let Some(item) = item else {
            break;
        };
        processed += 1;
        shared.borrow_mut().scheduler.processed_count += 1;
        did_work = true;

        let Some(co) = item.co else {
            release_item_roots(shared, vm, &item);
            continue;
        };

        let args = if item.task_wait {
            let elapsed = (shared.borrow().scheduler.now() - item.wait_started).max(0.0);
            vec![Value::Number(elapsed)]
        } else if item.args_root_key != 0 {
            unpack_rooted_args(shared, vm, item.args_root_key, item.args_count)
        } else {
            Vec::new()
        };

        if item.thread_id != 0 {
            let valid = {
                let state = shared.borrow();
                state
                    .threads
                    .get(&item.thread_id)
                    .is_some_and(|thread| !thread.completed && thread.co == Some(co))
            };
            if valid && vm.coroutine(co).map(|c| c.status) == Some(CoStatus::Suspended) {
                let main = vm.main_thread();
                resume_thread_record(shared, vm, item.thread_id, &args, Some(main));
            }
            release_item_roots(shared, vm, &item);
        } else {
            let held = if item.co_root_key != 0 {
                get_root(shared, vm, item.co_root_key)
            } else {
                Value::Coroutine(co)
            };
            let target = match held {
                Value::Coroutine(target) => Some(target),
                _ => None,
            };
            if target == Some(co) && vm.coroutine(co).map(|c| c.status) == Some(CoStatus::Suspended)
            {
                let main = vm.main_thread();
                resume_coroutine_untracked(shared, vm, co, &args, Some(main));
            }
            release_item_roots(shared, vm, &item);
        }
    }
    did_work
}

pub(crate) fn has_pending_work(shared: &Shared, vm: &VMState) -> bool {
    let state = shared.borrow();
    !state.scheduler.ready.is_empty()
        || !state.scheduler.timers.is_empty()
        || state.child_waiters.iter().any(|waiter| {
            waiter.deadline > 0.0
                && vm
                    .coroutine(waiter.co)
                    .map(|c| c.status != CoStatus::Dead)
                    .unwrap_or(false)
        })
}

pub(crate) fn run_until_idle(
    shared: &Shared,
    vm: &mut VMState,
    max_wall_seconds: f64,
    max_resumes: u64,
) -> bool {
    let max_wall = if !max_wall_seconds.is_finite() || max_wall_seconds < 0.0 {
        0.0
    } else {
        max_wall_seconds
    };
    let wall_start = Instant::now();
    let start_processed = shared.borrow().scheduler.processed_count;
    while has_pending_work(shared, vm) {
        if shared.borrow().scheduler.processed_count - start_processed >= max_resumes {
            return false;
        }
        let before = shared.borrow().scheduler.processed_count;
        pump(shared, vm);
        if shared.borrow().scheduler.processed_count != before {
            continue;
        }
        if !has_pending_work(shared, vm) {
            return true;
        }
        let elapsed = wall_start.elapsed().as_secs_f64();
        if elapsed >= max_wall {
            return false;
        }
        let mut wait = next_due_time(shared, vm) - shared.borrow().scheduler.now();
        if !wait.is_finite() || wait < 0.0 {
            wait = 0.0;
        }
        let remaining = max_wall - elapsed;
        if remaining <= 0.0 {
            return false;
        }
        wait = wait.min(remaining).min(0.25);
        if wait > 0.0 {
            std::thread::sleep(std::time::Duration::from_secs_f64(wait));
        } else {
            std::thread::yield_now();
        }
    }
    true
}

pub(crate) fn next_due_time(shared: &Shared, vm: &VMState) -> f64 {
    let state = shared.borrow();
    let due = state
        .scheduler
        .timers
        .peek()
        .map(|timer| timer.due)
        .unwrap_or(f64::INFINITY);
    let waiter_due = state
        .child_waiters
        .iter()
        .filter(|waiter| {
            waiter.deadline > 0.0
                && vm
                    .coroutine(waiter.co)
                    .map(|c| c.status != CoStatus::Dead)
                    .unwrap_or(false)
        })
        .map(|waiter| waiter.deadline)
        .fold(f64::INFINITY, f64::min);
    due.min(waiter_due)
}

// ---------------------------------------------------------------------------
// WaitForChild waiters
// ---------------------------------------------------------------------------

pub(crate) fn notify_child_waiters(shared: &Shared, vm: &mut VMState, added: &Instance) {
    let waiters = shared.borrow().child_waiters.clone();
    if waiters.is_empty() {
        return;
    }
    let new_parent = added.parent();
    let mut matches: Vec<(u64, Instance)> = Vec::new();
    for waiter in &waiters {
        if waiter.parent.is_destroyed() {
            continue;
        }
        let alive = vm
            .coroutine(waiter.co)
            .is_some_and(|c| c.status != CoStatus::Dead);
        if !alive {
            continue;
        }
        let found = if waiter.recursive {
            if added.is_descendant_of(&waiter.parent) {
                find_named_in_subtree(added, &waiter.name)
            } else {
                None
            }
        } else if new_parent.as_ref() == Some(&waiter.parent) && added.name() == waiter.name {
            Some(added.clone())
        } else {
            None
        };
        if let Some(found) = found {
            matches.push((waiter.id, found));
        }
    }
    if matches.is_empty() {
        return;
    }
    let ids: HashSet<u64> = matches.iter().map(|(id, _)| *id).collect();
    let mut resumes: Vec<(GcRef, u64, Value)> = Vec::new();
    for (id, found) in &matches {
        let child = instance_value(shared, vm, found);
        if let Some(waiter) = waiters.iter().find(|w| w.id == *id) {
            resumes.push((waiter.co, waiter.coroutine_root_key, child));
        }
    }
    shared
        .borrow_mut()
        .child_waiters
        .retain(|waiter| !ids.contains(&waiter.id));
    for (co, root_key, child) in resumes {
        let suspended = vm
            .coroutine(co)
            .is_some_and(|c| c.status == CoStatus::Suspended);
        if suspended {
            schedule_resume(shared, vm, co, &[child], 0.0);
        }
        if root_key != 0 {
            release_root(shared, vm, root_key);
        }
    }
}

pub(crate) fn process_child_waiters(shared: &Shared, vm: &mut VMState, now: f64) {
    let mut dead_ids: HashSet<u64> = HashSet::new();
    let mut expire_ids: HashSet<u64> = HashSet::new();
    let mut warnings: Vec<String> = Vec::new();
    {
        let mut state = shared.borrow_mut();
        if state.child_waiters.is_empty() {
            return;
        }
        for waiter in &mut state.child_waiters {
            if vm
                .coroutine(waiter.co)
                .map(|c| c.status == CoStatus::Dead)
                .unwrap_or(true)
            {
                dead_ids.insert(waiter.id);
                continue;
            }
            if waiter.deadline > 0.0 && now >= waiter.deadline {
                expire_ids.insert(waiter.id);
                continue;
            }
            if !waiter.warned && waiter.warn_at > 0.0 && now >= waiter.warn_at {
                waiter.warned = true;
                let path = instance_path(&waiter.parent);
                warnings.push(format!(
                    "Infinite yield possible on '{path}:WaitForChild(\"{}\")'",
                    escape_quoted_name(&waiter.name)
                ));
            }
        }
    }
    for warning in warnings {
        log(shared, warning);
    }
    if dead_ids.is_empty() && expire_ids.is_empty() {
        return;
    }

    struct Resume {
        co: GcRef,
        root_key: u64,
    }
    let mut resumes: Vec<Resume> = Vec::new();
    let mut silent_roots: Vec<u64> = Vec::new();
    let waiters = shared.borrow().child_waiters.clone();
    for waiter in &waiters {
        if expire_ids.contains(&waiter.id) {
            let suspended = vm
                .coroutine(waiter.co)
                .is_some_and(|c| c.status == CoStatus::Suspended);
            if suspended {
                resumes.push(Resume {
                    co: waiter.co,
                    root_key: waiter.coroutine_root_key,
                });
            } else if waiter.coroutine_root_key != 0 {
                silent_roots.push(waiter.coroutine_root_key);
            }
        } else if dead_ids.contains(&waiter.id) && waiter.coroutine_root_key != 0 {
            silent_roots.push(waiter.coroutine_root_key);
        }
    }
    shared
        .borrow_mut()
        .child_waiters
        .retain(|waiter| !dead_ids.contains(&waiter.id) && !expire_ids.contains(&waiter.id));
    for root in silent_roots {
        release_root(shared, vm, root);
    }
    for resume in resumes {
        schedule_resume(shared, vm, resume.co, &[], 0.0);
        if resume.root_key != 0 {
            release_root(shared, vm, resume.root_key);
        }
    }
}

pub(crate) fn remove_waiters_for_instance(shared: &Shared, vm: &mut VMState, root: &Instance) {
    let waiters = shared.borrow().child_waiters.clone();
    if waiters.is_empty() {
        return;
    }
    let mut remove_ids: HashSet<u64> = HashSet::new();
    struct Resume {
        co: GcRef,
        root_key: u64,
    }
    let mut resumes: Vec<Resume> = Vec::new();
    let mut roots: Vec<u64> = Vec::new();
    for waiter in &waiters {
        if waiter.parent == *root || waiter.parent.is_descendant_of(root) {
            remove_ids.insert(waiter.id);
            let suspended = vm
                .coroutine(waiter.co)
                .is_some_and(|c| c.status == CoStatus::Suspended);
            if suspended {
                resumes.push(Resume {
                    co: waiter.co,
                    root_key: waiter.coroutine_root_key,
                });
            } else if waiter.coroutine_root_key != 0 {
                roots.push(waiter.coroutine_root_key);
            }
        }
    }
    if remove_ids.is_empty() {
        return;
    }
    shared
        .borrow_mut()
        .child_waiters
        .retain(|waiter| !remove_ids.contains(&waiter.id));
    for root_key in roots {
        release_root(shared, vm, root_key);
    }
    for resume in resumes {
        schedule_resume(shared, vm, resume.co, &[], 0.0);
        if resume.root_key != 0 {
            release_root(shared, vm, resume.root_key);
        }
    }
}

pub(crate) fn child_waiter_count(shared: &Shared) -> usize {
    shared.borrow().child_waiters.len()
}

// ---------------------------------------------------------------------------
// Input state
// ---------------------------------------------------------------------------

pub(crate) fn set_key_down(shared: &Shared, key_name: &str, down: bool) {
    if key_name.is_empty() {
        return;
    }
    let mut state = shared.borrow_mut();
    let keys = &mut state.pressed_keys;
    match keys.binary_search_by(|probe| probe.as_str().cmp(key_name)) {
        Ok(index) => {
            if !down {
                keys.remove(index);
            }
        }
        Err(index) => {
            if down {
                keys.insert(index, key_name.to_string());
            }
        }
    }
}

pub(crate) fn is_key_down(shared: &Shared, key_name: &str) -> bool {
    shared
        .borrow()
        .pressed_keys
        .binary_search_by(|probe| probe.as_str().cmp(key_name))
        .is_ok()
}

pub(crate) fn clear_keys_pressed(shared: &Shared) {
    shared.borrow_mut().pressed_keys.clear();
}

pub(crate) fn set_mouse_button_pressed(shared: &Shared, button: i32, down: bool) {
    if button == 1 || button == 2 {
        shared.borrow_mut().mouse_buttons[button as usize - 1] = down;
    }
}

pub(crate) fn is_mouse_button_pressed(shared: &Shared, button: i32) -> bool {
    if button != 1 && button != 2 {
        return false;
    }
    shared.borrow().mouse_buttons[button as usize - 1]
}
