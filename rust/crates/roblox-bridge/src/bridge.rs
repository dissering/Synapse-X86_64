//! The [`Bridge`] facade: environment, instance tree, scripts and diagnostics.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};

use clvm_core::{GcRef, VMState, Value};
use clvm_vm::HostVM;

use crate::drawing;
use crate::error::{Error, Result};
use crate::instance::Instance;
use crate::memory::ProcessMemory;
use crate::runtime::{
    self, create_instance_internal, log, to_lua, BridgeState, Shared, MAX_SOURCE_LENGTH,
};
use crate::signal::{Connection, Signal};
use crate::variant::ReflectionVariant;

static NEXT_BRIDGE_ID: AtomicU64 = AtomicU64::new(1);

/// How the bridge talks to the real Roblox side.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BridgeMode {
    /// Pure virtual environment.
    #[default]
    Standalone = 0,
    /// Attached to a real Roblox process.
    Attached = 1,
}

/// Outcome of one script run.
#[derive(Clone, Debug, Default)]
pub struct ScriptResult {
    /// Script thread id.
    pub script_id: u64,
    /// Chunk name.
    pub chunk_name: String,
    /// False when compilation or execution failed.
    pub ok: bool,
    /// True when the script finished (or failed) instead of yielding.
    pub completed: bool,
    /// Wall time spent running.
    pub elapsed_seconds: f64,
    /// Failure message.
    pub error_message: String,
    /// Failure traceback.
    pub traceback: String,
    /// Values returned by the chunk.
    pub values: Vec<ReflectionVariant>,
}

/// CLVM-hosted Roblox environment.
pub struct Bridge {
    pub(crate) host: HostVM,
    pub(crate) shared: Shared,
}

impl Bridge {
    /// Build a bridge and install the Lua environment.
    pub fn new(mode: BridgeMode) -> Self {
        let bridge_id = NEXT_BRIDGE_ID.fetch_add(1, Ordering::Relaxed);
        let mut host = HostVM::new();
        clvm_stdlib::open_standard_libraries(host.state_mut());

        let (roots, methods) = {
            let vm = host.state_mut();
            let roots = vm.new_table(0, 64);
            let methods = vm.new_table(0, 128);
            let registry = vm.registry();
            for (name, table) in [
                ("__RobloxBridgeRoots", roots),
                ("__RobloxBridgeMethods", methods),
            ] {
                let key = vm.intern_str(name);
                vm.table_set(registry, Value::String(key), Value::Table(table));
                vm.write_barrier_val(registry, Value::Table(table));
            }
            (roots, methods)
        };
        let shared = Rc::new(RefCell::new(BridgeState::new(
            bridge_id, mode, roots, methods,
        )));
        {
            let shared_for_print = shared.clone();
            host.set_print_handler(Box::new(move |line| {
                log(&shared_for_print, line.to_string());
            }));
        }

        crate::lua_api::install_metatables(host.state_mut(), &shared);

        let game = create_instance_internal(&shared, None, "DataModel", "Game");
        let workspace = create_instance_internal(&shared, None, "Workspace", "Workspace");
        workspace.set_parent(Some(&game));
        game.add_child(&workspace);
        {
            let mut state = shared.borrow_mut();
            state.game = Some(game);
            state.workspace = Some(workspace);
        }

        crate::lua_api::install_environment(host.state_mut(), &shared);
        Self { host, shared }
    }

    /// Runtime state of the embedded VM.
    pub fn state(&self) -> &VMState {
        self.host.state()
    }

    /// Embedded host VM.
    pub fn host(&self) -> &HostVM {
        &self.host
    }

    /// Embedded host VM, mutably.
    pub fn host_mut(&mut self) -> &mut HostVM {
        &mut self.host
    }

    /// Configured mode.
    pub fn mode(&self) -> BridgeMode {
        self.shared.borrow().mode
    }

    /// True in standalone mode.
    pub fn is_standalone(&self) -> bool {
        self.mode() == BridgeMode::Standalone
    }

    /// True when attached to a live process.
    pub fn is_attached(&self) -> bool {
        self.mode() == BridgeMode::Attached && self.process().is_attached()
    }

    /// The `Game` DataModel instance.
    pub fn game(&self) -> Option<Instance> {
        self.shared.borrow().game.clone()
    }

    /// The `Workspace` instance.
    pub fn workspace(&self) -> Option<Instance> {
        self.shared.borrow().workspace.clone()
    }

    // ---- instance tree -----------------------------------------------------

    /// Create an instance, optionally parented.
    pub fn create_instance(
        &mut self,
        class_name: &str,
        parent: Option<&Instance>,
        name: &str,
    ) -> Result<Instance> {
        runtime::create_instance(
            &self.shared,
            self.host.state_mut(),
            parent,
            class_name,
            name,
        )
    }

    /// Destroy an instance and its subtree.
    pub fn destroy_instance(&mut self, instance: &Instance) -> Result<()> {
        runtime::destroy_instance(&self.shared, self.host.state_mut(), instance, None)
    }

    /// Reparent an instance (or unparent with `None`).
    pub fn set_parent(&mut self, child: &Instance, new_parent: Option<&Instance>) -> Result<()> {
        runtime::set_parent(&self.shared, self.host.state_mut(), child, new_parent, None)
    }

    /// Read a reflected property.
    pub fn get_property(&self, instance: &Instance, name: &str) -> Option<ReflectionVariant> {
        runtime::get_property(&self.shared, instance, name)
    }

    /// Write a reflected property.
    pub fn set_property(
        &mut self,
        instance: &Instance,
        name: &str,
        value: &ReflectionVariant,
    ) -> Result<()> {
        runtime::set_property(
            &self.shared,
            self.host.state_mut(),
            instance,
            name,
            value,
            None,
        )
    }

    /// Read an attribute.
    pub fn get_attribute(&self, instance: &Instance, name: &str) -> Option<ReflectionVariant> {
        runtime::get_attribute(instance, name)
    }

    /// Write (or remove, with a Nil variant) an attribute.
    pub fn set_attribute(
        &mut self,
        instance: &Instance,
        name: &str,
        value: &ReflectionVariant,
    ) -> bool {
        runtime::set_attribute(
            &self.shared,
            self.host.state_mut(),
            instance,
            name,
            value,
            None,
        )
    }

    /// Lua userdata handle for an instance (Nil for null/destroyed).
    pub fn instance_value(&mut self, instance: &Instance) -> Value {
        runtime::instance_value(&self.shared, self.host.state_mut(), instance)
    }

    /// Resolve instance userdata.
    pub fn instance_from_value(&self, value: Value) -> Option<Instance> {
        runtime::instance_from_value(&self.shared, self.host.state(), value)
    }

    /// Lua userdata handle for a signal.
    pub fn signal_value(&mut self, signal: &Signal) -> Value {
        runtime::signal_value(&self.shared, self.host.state_mut(), signal)
    }

    /// Resolve signal userdata.
    pub fn signal_from_value(&self, value: Value) -> Option<Signal> {
        runtime::signal_from_value(&self.shared, self.host.state(), value)
    }

    /// Lua userdata handle for a connection.
    pub fn connection_value(&mut self, connection: &Connection) -> Value {
        runtime::connection_value(&self.shared, self.host.state_mut(), connection)
    }

    // ---- signals -----------------------------------------------------------

    /// Get or create the named signal on an instance.
    pub fn get_signal(&self, instance: &Instance, name: &str) -> Signal {
        runtime::get_signal(&self.shared, instance, name)
    }

    /// Fire a signal from the host side.
    pub fn fire_signal(
        &mut self,
        instance: &Instance,
        signal_name: &str,
        args: &[ReflectionVariant],
    ) -> bool {
        runtime::fire_signal_variants(
            &self.shared,
            self.host.state_mut(),
            instance,
            signal_name,
            args,
        )
    }

    // ---- WaitForChild waiters ---------------------------------------------

    /// Number of suspended WaitForChild calls.
    pub fn child_waiter_count(&self) -> usize {
        runtime::child_waiter_count(&self.shared)
    }

    /// Set the infinite-yield warning threshold (0 disables it).
    pub fn set_wait_for_child_warn_time(&mut self, seconds: f64) {
        self.shared.borrow_mut().wait_for_child_warn_time = if seconds.is_finite() && seconds > 0.0
        {
            seconds
        } else {
            0.0
        };
    }

    /// Current warning threshold.
    pub fn wait_for_child_warn_time(&self) -> f64 {
        self.shared.borrow().wait_for_child_warn_time
    }

    /// Process waiters against the scheduler clock.
    pub fn poll_waiters(&mut self) {
        let now = self.shared.borrow().scheduler.now();
        runtime::process_child_waiters(&self.shared, self.host.state_mut(), now);
    }

    // ---- input state -------------------------------------------------------

    /// Mark a key pressed or released.
    pub fn set_key_down(&mut self, key_name: &str, down: bool) {
        runtime::set_key_down(&self.shared, key_name, down);
    }

    /// True while a key is pressed.
    pub fn is_key_down(&self, key_name: &str) -> bool {
        runtime::is_key_down(&self.shared, key_name)
    }

    /// Release every key.
    pub fn clear_keys_pressed(&mut self) {
        runtime::clear_keys_pressed(&self.shared);
    }

    /// Mark a mouse button (1 or 2) pressed or released.
    pub fn set_mouse_button_pressed(&mut self, button: i32, down: bool) {
        runtime::set_mouse_button_pressed(&self.shared, button, down);
    }

    /// True while a mouse button is pressed.
    pub fn is_mouse_button_pressed(&self, button: i32) -> bool {
        runtime::is_mouse_button_pressed(&self.shared, button)
    }

    /// Set window focus.
    pub fn set_focused(&mut self, focused: bool) {
        self.shared.borrow_mut().focused = focused;
    }

    /// Window focus state.
    pub fn is_focused(&self) -> bool {
        self.shared.borrow().focused
    }

    /// Pressed keys, sorted.
    pub fn keys_pressed(&self) -> Vec<String> {
        self.shared.borrow().pressed_keys.clone()
    }

    // ---- reflection variants ----------------------------------------------

    /// Variant to CLVM value.
    pub fn to_lua(&mut self, variant: &ReflectionVariant) -> Value {
        to_lua(&self.shared, self.host.state_mut(), variant)
    }

    /// CLVM value to variant.
    pub fn from_lua(&mut self, value: Value) -> ReflectionVariant {
        runtime::from_lua(&self.shared, self.host.state_mut(), value)
    }

    // ---- virtual / real mapping -------------------------------------------

    /// Map a virtual instance onto a real address.
    pub fn bind_real_address(&mut self, instance: &Instance, real_address: usize) -> Result<()> {
        if instance.owner_id() != self.shared.borrow().bridge_id || instance.is_destroyed() {
            return Err(Error::new("instance is not alive"));
        }
        if real_address == 0 {
            return Err(Error::new("real address must be non-zero"));
        }
        let mut state = self.shared.borrow_mut();
        if let Some(existing) = state.real_to_virtual.get(&real_address) {
            if *existing != instance.id() {
                return Err(Error::new(
                    "real address is already mapped to another virtual instance",
                ));
            }
        }
        let previous = state.virtual_to_real.get(&instance.id()).copied();
        if let Some(previous) = previous {
            if previous != real_address {
                state.real_to_virtual.remove(&previous);
            }
        }
        instance.0.real_address.set(real_address);
        state.real_to_virtual.insert(real_address, instance.id());
        state.virtual_to_real.insert(instance.id(), real_address);
        Ok(())
    }

    /// Virtual instance bound to a real address.
    pub fn resolve_real(&self, real_address: usize) -> Option<Instance> {
        let state = self.shared.borrow();
        let id = state.real_to_virtual.get(&real_address)?;
        let instance = state.instances.get(id)?;
        if instance.owner_id() != state.bridge_id || instance.is_destroyed() {
            None
        } else {
            Some(instance.clone())
        }
    }

    /// Real address bound to a virtual instance.
    pub fn resolve_virtual(&self, instance: &Instance) -> usize {
        let state = self.shared.borrow();
        if instance.owner_id() != state.bridge_id || instance.is_destroyed() {
            return 0;
        }
        state
            .virtual_to_real
            .get(&instance.id())
            .copied()
            .unwrap_or(0)
    }

    // ---- process attachment -----------------------------------------------

    /// Attach to a process and locate a module.
    pub fn attach(&mut self, pid: u32, module_name: &str) -> Result<()> {
        self.process_mut().attach(pid)?;
        let found = self.process().find_module_base(module_name);
        match found {
            Ok(base) => {
                let mut state = self.shared.borrow_mut();
                state.module_base = base;
                state.mode = BridgeMode::Attached;
                Ok(())
            }
            Err(error) => {
                self.process_mut().detach();
                Err(error)
            }
        }
    }

    /// Detach and return to standalone mode.
    pub fn detach(&mut self) {
        self.process_mut().detach();
        let mut state = self.shared.borrow_mut();
        state.module_base = 0;
        state.mode = BridgeMode::Standalone;
    }

    /// Base address of the attached module.
    pub fn module_base(&self) -> usize {
        self.shared.borrow().module_base
    }

    /// Process memory backend.
    pub fn process(&self) -> std::cell::Ref<'_, ProcessMemory> {
        std::cell::Ref::map(self.shared.borrow(), |state| &state.process)
    }

    /// Process memory backend, mutably.
    pub fn process_mut(&mut self) -> std::cell::RefMut<'_, ProcessMemory> {
        std::cell::RefMut::map(self.shared.borrow_mut(), |state| &mut state.process)
    }

    /// Mirror an addressed in-game instance as a virtual record.
    pub fn mirror_real_instance(
        &mut self,
        real_address: usize,
        class_name: &str,
    ) -> Result<Instance> {
        if !self.is_attached() {
            return Err(Error::new("bridge is not attached to a Roblox process"));
        }
        if real_address == 0 {
            return Err(Error::new("real address must be non-zero"));
        }
        if !runtime::is_valid_class_name(class_name) {
            return Err(Error::new(format!("invalid class name '{class_name}'")));
        }
        if let Some(existing) = self.resolve_real(real_address) {
            return Ok(existing);
        }
        let raw: crate::pinned::structs::Instance = self
            .process()
            .read_struct(real_address)
            .ok_or_else(|| Error::new("real instance memory is unreadable at address"))?;
        let root = create_instance_internal(&self.shared, None, class_name, class_name);
        if let Err(error) = self.bind_real_address(&root, real_address) {
            let _ = self.destroy_instance(&root);
            return Err(error);
        }
        let mut child = root.clone();
        let mut parent_address = raw.Parent;
        for _ in 0..runtime::MAX_REAL_MIRROR_DEPTH {
            if parent_address == 0 {
                break;
            }
            if let Some(parent) = self.resolve_real(parent_address) {
                if parent == child || parent.is_descendant_of(&child) {
                    break;
                }
                child.set_parent(Some(&parent));
                runtime::attach_child(&parent, &child);
                break;
            }
            let Some(parent_raw) = self
                .process()
                .read_struct::<crate::pinned::structs::Instance>(parent_address)
            else {
                break;
            };
            let parent = create_instance_internal(&self.shared, None, "Instance", "Instance");
            if self.bind_real_address(&parent, parent_address).is_err() {
                let _ = self.destroy_instance(&parent);
                break;
            }
            child.set_parent(Some(&parent));
            runtime::attach_child(&parent, &child);
            child = parent;
            parent_address = parent_raw.Parent;
        }
        Ok(root)
    }

    // ---- scripts and scheduler --------------------------------------------

    /// Run a chunk to completion.
    pub fn run_script(
        &mut self,
        source: &str,
        chunk_name: &str,
        run_to_completion: bool,
    ) -> ScriptResult {
        self.run_script_with_args(source, chunk_name, &[], run_to_completion)
    }

    /// Run a chunk with varargs.
    pub fn run_script_with_args(
        &mut self,
        source: &str,
        chunk_name: &str,
        args: &[ReflectionVariant],
        run_to_completion: bool,
    ) -> ScriptResult {
        let mut out = ScriptResult {
            chunk_name: if chunk_name.is_empty() {
                "=Script".to_string()
            } else {
                chunk_name.to_string()
            },
            ..ScriptResult::default()
        };
        if source.len() > MAX_SOURCE_LENGTH {
            out.ok = false;
            out.completed = true;
            out.error_message = "script source exceeds 16 MiB limit".into();
            out.traceback = out.error_message.clone();
            return out;
        }
        let proto = match self.host.compile(source, &out.chunk_name) {
            Ok(proto) => proto,
            Err(error) => {
                out.ok = false;
                out.completed = true;
                out.error_message = error.to_string();
                out.traceback = out.error_message.clone();
                return out;
            }
        };
        let (thread_id, _co) = {
            let shared = &self.shared;
            let vm = self.host.state_mut();
            vm.push_temp_root(proto);
            let globals = vm.globals();
            let closure = vm.new_closure(Some(proto), Some(globals));
            let record = runtime::create_thread_record(
                shared,
                vm,
                &out.chunk_name,
                Value::Closure(closure),
                0.0,
            );
            vm.pop_temp_root(1);
            record
        };
        let mut lua_args = Vec::with_capacity(args.len());
        {
            let shared = &self.shared;
            let vm = self.host.state_mut();
            for arg in args {
                lua_args.push(to_lua(shared, vm, arg));
            }
        }
        {
            let shared = &self.shared;
            let vm = self.host.state_mut();
            let sequence = shared.borrow_mut().scheduler.reserve_sequence();
            let (args_root, args_count) = runtime::root_packed_args(shared, vm, &lua_args);
            let item = runtime::SchedulerItem {
                sequence,
                thread_id,
                co: Some(_co),
                args_root_key: args_root,
                args_count,
                co_root_key: 0,
                task_wait: false,
                wait_started: 0.0,
            };
            shared.borrow_mut().scheduler.push_ready(item);
        }
        self.shared.borrow_mut().last_script_id = thread_id;

        let mut idle = true;
        if run_to_completion {
            idle = self.run_until_idle();
        }

        let current = self.shared.borrow().threads.get(&thread_id).cloned();
        out.script_id = thread_id;
        let Some(current) = current else {
            out.ok = false;
            out.completed = true;
            out.error_message = "script thread record disappeared".into();
            out.traceback = out.error_message.clone();
            return out;
        };
        out.completed = current.completed;
        out.ok = current.ok;
        let now = self.shared.borrow().scheduler.now();
        out.elapsed_seconds = if current.completed {
            current.elapsed_seconds
        } else if current.started_at > 0.0 {
            (now - current.started_at).max(0.0)
        } else {
            0.0
        };
        out.error_message = current.error_message.clone();
        out.traceback = current.traceback.clone();
        out.values = current.values.clone();
        if run_to_completion && idle && !current.completed {
            out.ok = false;
            out.error_message = "scheduler became idle before script completed".into();
            out.traceback = out.error_message.clone();
        } else if run_to_completion && !idle && !current.completed {
            out.ok = false;
            if out.error_message.is_empty() {
                out.error_message =
                    "scheduler wall-clock or resume budget expired before script completed".into();
            }
            if out.traceback.is_empty() {
                out.traceback = out.error_message.clone();
            }
        }
        out
    }

    /// Drain the scheduler.
    pub fn run_until_idle(&mut self) -> bool {
        runtime::run_until_idle(&self.shared, self.host.state_mut(), 30.0, 1_000_000)
    }

    /// Drain the scheduler with explicit budgets.
    pub fn run_until_idle_with(&mut self, max_wall_seconds: f64, max_resumes: u64) -> bool {
        runtime::run_until_idle(
            &self.shared,
            self.host.state_mut(),
            max_wall_seconds,
            max_resumes,
        )
    }

    /// Run one scheduler pump.
    pub fn pump(&mut self) -> bool {
        runtime::pump(&self.shared, self.host.state_mut())
    }

    /// True while the scheduler has queued work.
    pub fn has_pending_work(&self) -> bool {
        runtime::has_pending_work(&self.shared, self.host.state())
    }

    /// Scheduler view.
    pub fn scheduler(&mut self) -> Scheduler<'_> {
        Scheduler { bridge: self }
    }

    // ---- GC roots ----------------------------------------------------------

    /// Root a value and return its key.
    pub fn root_value(&mut self, value: Value) -> u64 {
        runtime::root_value(&self.shared, self.host.state_mut(), value)
    }

    /// Replace a rooted value.
    pub fn update_root(&mut self, key: u64, value: Value) {
        runtime::update_root(&self.shared, self.host.state_mut(), key, value);
    }

    /// Read a rooted value.
    pub fn get_root(&mut self, key: u64) -> Value {
        runtime::get_root(&self.shared, self.host.state_mut(), key)
    }

    /// Drop a root.
    pub fn release_root(&mut self, key: u64) {
        runtime::release_root(&self.shared, self.host.state_mut(), key);
    }

    /// True while a key is rooted.
    pub fn has_root(&self, key: u64) -> bool {
        runtime::has_root(&self.shared, key)
    }

    /// Number of live roots.
    pub fn root_count(&self) -> usize {
        runtime::root_count(&self.shared)
    }

    /// Run a full collection.
    pub fn collect_garbage(&mut self) {
        self.host.collect_garbage();
    }

    // ---- drawing -----------------------------------------------------------

    /// Drawing manager view.
    pub fn drawing(&mut self) -> DrawingManager<'_> {
        DrawingManager { bridge: self }
    }

    // ---- diagnostics -------------------------------------------------------

    /// Install a log sink.
    pub fn set_log_handler(&mut self, handler: Box<dyn FnMut(&str)>) {
        self.shared.borrow_mut().log_handler = Some(handler);
    }

    /// Append a log line.
    pub fn log(&mut self, line: &str) {
        log(&self.shared, line.to_string());
    }

    /// Captured log lines.
    pub fn logs(&self) -> Vec<String> {
        self.shared.borrow().logs.clone()
    }

    /// Id of the last script thread created.
    pub fn last_script_id(&self) -> u64 {
        self.shared.borrow().last_script_id
    }
}

/// Scheduler view over a [`Bridge`].
pub struct Scheduler<'a> {
    bridge: &'a mut Bridge,
}

impl Scheduler<'_> {
    /// Seconds since the scheduler started.
    pub fn now(&self) -> f64 {
        self.bridge.shared.borrow().scheduler.now()
    }

    /// Queue a callable immediately.
    pub fn spawn(&mut self, callable: Value, args: &[Value]) -> Option<u64> {
        runtime::schedule_callable(
            &self.bridge.shared,
            self.bridge.host.state_mut(),
            0.0,
            callable,
            args,
        )
    }

    /// Queue a callable immediately (defer alias).
    pub fn defer(&mut self, callable: Value, args: &[Value]) -> Option<u64> {
        self.spawn(callable, args)
    }

    /// Queue a callable after a delay.
    pub fn delay(&mut self, seconds: f64, callable: Value, args: &[Value]) -> Option<u64> {
        runtime::schedule_callable(
            &self.bridge.shared,
            self.bridge.host.state_mut(),
            seconds,
            callable,
            args,
        )
    }

    /// Resume a coroutine after a delay.
    pub fn schedule_resume(&mut self, co: GcRef, args: &[Value], delay_seconds: f64) -> bool {
        runtime::schedule_resume(
            &self.bridge.shared,
            self.bridge.host.state_mut(),
            co,
            args,
            delay_seconds,
        )
    }

    /// Schedule a `task.wait` resume and return its id.
    pub fn schedule_wait(&mut self, co: GcRef, seconds: f64) -> u64 {
        runtime::schedule_wait(
            &self.bridge.shared,
            self.bridge.host.state_mut(),
            co,
            seconds,
        )
    }

    /// Run one pump.
    pub fn pump(&mut self) -> bool {
        runtime::pump(&self.bridge.shared, self.bridge.host.state_mut())
    }

    /// Drain the scheduler.
    pub fn run_until_idle(&mut self, max_wall_seconds: f64, max_resumes: u64) -> bool {
        runtime::run_until_idle(
            &self.bridge.shared,
            self.bridge.host.state_mut(),
            max_wall_seconds,
            max_resumes,
        )
    }

    /// True while the scheduler has queued work.
    pub fn has_pending_work(&self) -> bool {
        runtime::has_pending_work(&self.bridge.shared, self.bridge.host.state())
    }

    /// Ready queue length.
    pub fn ready_count(&self) -> usize {
        self.bridge.shared.borrow().scheduler.ready.len()
    }

    /// Timer queue length.
    pub fn timer_count(&self) -> usize {
        self.bridge.shared.borrow().scheduler.timers.len()
    }

    /// Earliest due time.
    pub fn next_due_time(&self) -> f64 {
        runtime::next_due_time(&self.bridge.shared, self.bridge.host.state())
    }
}

/// Drawing manager view over a [`Bridge`].
pub struct DrawingManager<'a> {
    bridge: &'a mut Bridge,
}

impl DrawingManager<'_> {
    /// Create a Drawing and return its userdata.
    pub fn create(&mut self, shape: &str) -> Value {
        drawing::create(&self.bridge.shared, self.bridge.host.state_mut(), shape)
    }

    /// Remove a Drawing.
    pub fn remove(&mut self, id: u64, co: Option<GcRef>) -> bool {
        drawing::remove(&self.bridge.shared, self.bridge.host.state_mut(), id, co)
    }

    /// Remove every Drawing.
    pub fn clear(&mut self, co: Option<GcRef>) {
        drawing::clear(&self.bridge.shared, self.bridge.host.state_mut(), co);
    }

    /// Active Drawing userdata.
    pub fn get_drawings(&self) -> Vec<Value> {
        drawing::get_drawings(&self.bridge.shared)
    }

    /// Active Drawing ids.
    pub fn active_ids(&self) -> Vec<u64> {
        drawing::active_ids(&self.bridge.shared)
    }

    /// Number of live Drawing objects.
    pub fn active_count(&self) -> usize {
        drawing::active_count(&self.bridge.shared)
    }

    /// Number of active hooks.
    pub fn hook_count(&self) -> usize {
        drawing::hook_count(&self.bridge.shared)
    }

    /// Register a hook.
    pub fn add_hook(&mut self, event: &str, callback: Value) -> u64 {
        drawing::add_hook(
            &self.bridge.shared,
            self.bridge.host.state_mut(),
            event,
            callback,
        )
    }

    /// Drop a hook.
    pub fn remove_hook(&mut self, hook_id: u64) -> bool {
        drawing::remove_hook(&self.bridge.shared, self.bridge.host.state_mut(), hook_id)
    }

    /// Fire the render hook.
    pub fn render(&mut self, co: Option<GcRef>) -> bool {
        drawing::render(&self.bridge.shared, self.bridge.host.state_mut(), co)
    }
}
