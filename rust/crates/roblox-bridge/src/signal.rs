//! Signals, connections and their wait queues.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::{Rc, Weak};

use clvm_core::{GcRef, Value, VmSignal};

use crate::bridge::Bridge;
use crate::instance::{Instance, InstanceInner};
use crate::runtime;
use crate::variant::ReflectionVariant;

/// A Roblox-style event signal bound to one instance name.
#[derive(Clone)]
pub struct Signal(pub(crate) Rc<SignalInner>);

/// A connection returned by `Signal:Connect` / `Signal:Once`.
#[derive(Clone)]
pub struct Connection(pub(crate) Rc<ConnectionInner>);

/// A coroutine suspended in `Signal:Wait`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Waiter {
    /// Waiter id kept for parity with the C++ record.
    #[allow(dead_code)]
    pub(crate) id: u64,
    pub(crate) co: GcRef,
    pub(crate) coroutine_root_key: u64,
}

pub(crate) struct SignalInner {
    pub(crate) owner_id: u64,
    pub(crate) instance: Weak<InstanceInner>,
    pub(crate) id: u64,
    pub(crate) name: String,
    pub(crate) userdata_root_key: Cell<u64>,
    pub(crate) userdata: Cell<Option<GcRef>>,
    pub(crate) connections: RefCell<HashMap<u64, Connection>>,
    pub(crate) connection_order: RefCell<Vec<u64>>,
    pub(crate) next_connection_id: Cell<u64>,
    pub(crate) waiters: RefCell<Vec<Waiter>>,
    pub(crate) next_waiter_id: Cell<u64>,
}

pub(crate) struct ConnectionInner {
    pub(crate) id: u64,
    pub(crate) signal: Weak<SignalInner>,
    pub(crate) callback_root_key: Cell<u64>,
    pub(crate) userdata_root_key: Cell<u64>,
    pub(crate) userdata: Cell<Option<GcRef>>,
    pub(crate) once: bool,
    pub(crate) connected: Cell<bool>,
}

impl Signal {
    pub(crate) fn new(owner_id: u64, instance: &Instance, id: u64, name: String) -> Self {
        Self(Rc::new(SignalInner {
            owner_id,
            instance: Rc::downgrade(&instance.0),
            id,
            name,
            userdata_root_key: Cell::new(0),
            userdata: Cell::new(None),
            connections: RefCell::new(HashMap::new()),
            connection_order: RefCell::new(Vec::new()),
            next_connection_id: Cell::new(1),
            waiters: RefCell::new(Vec::new()),
            next_waiter_id: Cell::new(1),
        }))
    }

    /// Unique id inside the owning bridge.
    pub fn id(&self) -> u64 {
        self.0.id
    }

    /// Signal name (`Changed`, `ChildAdded`, ...).
    pub fn name(&self) -> &str {
        &self.0.name
    }

    /// Id of the owning bridge.
    pub fn owner_id(&self) -> u64 {
        self.0.owner_id
    }

    /// Instance that owns the signal, while it is alive.
    pub fn instance(&self) -> Option<Instance> {
        self.0.instance.upgrade().map(Instance)
    }

    /// Number of live connections.
    pub fn connection_count(&self) -> usize {
        let connections = self.0.connections.borrow();
        self.0
            .connection_order
            .borrow()
            .iter()
            .filter(|id| connections.get(id).is_some_and(|c| c.0.connected.get()))
            .count()
    }

    /// Number of suspended waiters.
    pub fn waiter_count(&self) -> usize {
        self.0.waiters.borrow().len()
    }

    /// Connection by id.
    pub fn find_connection(&self, id: u64) -> Option<Connection> {
        self.0.connections.borrow().get(&id).cloned()
    }

    /// Connect a callback, returning its connection.
    pub fn connect(&self, bridge: &mut Bridge, callback: Value, once: bool) -> Connection {
        runtime::connect(
            &bridge.shared,
            bridge.host.state_mut(),
            self,
            callback,
            once,
        )
    }

    /// Drop a connection by id.
    pub fn disconnect(&self, bridge: &mut Bridge, connection_id: u64) -> bool {
        runtime::disconnect(&bridge.shared, bridge.host.state_mut(), self, connection_id)
    }

    /// Fire connected callbacks in connection order.
    pub fn fire(&self, bridge: &mut Bridge, args: &[Value], co: Option<GcRef>) -> bool {
        runtime::signal_fire(&bridge.shared, bridge.host.state_mut(), self, args, co)
    }

    /// Fire with reflected arguments.
    pub fn fire_variants(&self, bridge: &mut Bridge, args: &[ReflectionVariant]) -> bool {
        let values: Vec<Value> = args
            .iter()
            .map(|arg| runtime::to_lua(&bridge.shared, bridge.host.state_mut(), arg))
            .collect();
        self.fire(bridge, &values, None)
    }

    /// Suspend the calling coroutine until the next fire.
    ///
    /// Like the C++ `wait`, this never returns normally while suspended; the
    /// Rust port reports the pending yield as `Err(VmSignal::Yield)`.
    pub fn wait(&self, bridge: &mut Bridge, co: GcRef) -> std::result::Result<(), VmSignal> {
        runtime::signal_wait(&bridge.shared, bridge.host.state_mut(), self, co)
    }

    /// Release every waiter root without resuming.
    pub fn discard_waiters(&self, bridge: &mut Bridge) {
        runtime::discard_waiters(&bridge.shared, bridge.host.state_mut(), self);
    }
}

impl Connection {
    /// Unique id inside the owning signal.
    pub fn id(&self) -> u64 {
        self.0.id
    }

    /// Signal that produced the connection.
    pub fn signal(&self) -> Option<Signal> {
        self.0.signal.upgrade().map(Signal)
    }

    /// False after `Disconnect` or after a `Once` connection fired.
    pub fn connected(&self) -> bool {
        self.0.connected.get()
    }
}
