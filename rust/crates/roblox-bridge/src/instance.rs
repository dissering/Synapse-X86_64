//! Virtual instance tree nodes.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::rc::{Rc, Weak};

use clvm_core::GcRef;

use crate::signal::Signal;
use crate::variant::ReflectionVariant;

/// A virtual Roblox instance.
///
/// The C++ type is an owning object addressed by raw pointer; the Rust port
/// uses a reference-counted handle with interior mutability so parent/child
/// links and Lua callbacks can share it without unsafe pointers.
#[derive(Clone)]
pub struct Instance(pub(crate) Rc<InstanceInner>);

/// Shared state behind an [`Instance`] handle.
pub(crate) struct InstanceInner {
    pub(crate) owner_id: u64,
    pub(crate) id: u64,
    pub(crate) class_name: String,
    pub(crate) name: RefCell<String>,
    pub(crate) parent: RefCell<Option<Weak<InstanceInner>>>,
    pub(crate) children: RefCell<Vec<Instance>>,
    pub(crate) destroyed: Cell<bool>,
    pub(crate) real_address: Cell<usize>,
    pub(crate) userdata_root_key: Cell<u64>,
    pub(crate) userdata: Cell<Option<GcRef>>,
    pub(crate) properties: RefCell<HashMap<String, ReflectionVariant>>,
    pub(crate) signals: RefCell<HashMap<String, Signal>>,
    pub(crate) attributes: RefCell<HashMap<String, ReflectionVariant>>,
    pub(crate) class_parents: Rc<HashMap<String, String>>,
}

impl Instance {
    pub(crate) fn new(
        owner_id: u64,
        id: u64,
        class_name: String,
        name: String,
        class_parents: Rc<HashMap<String, String>>,
    ) -> Self {
        Self(Rc::new(InstanceInner {
            owner_id,
            id,
            class_name,
            name: RefCell::new(name),
            parent: RefCell::new(None),
            children: RefCell::new(Vec::new()),
            destroyed: Cell::new(false),
            real_address: Cell::new(0),
            userdata_root_key: Cell::new(0),
            userdata: Cell::new(None),
            properties: RefCell::new(HashMap::new()),
            signals: RefCell::new(HashMap::new()),
            attributes: RefCell::new(HashMap::new()),
            class_parents,
        }))
    }

    /// Unique id inside the owning bridge.
    pub fn id(&self) -> u64 {
        self.0.id
    }

    /// Id of the bridge that created the instance.
    pub fn owner_id(&self) -> u64 {
        self.0.owner_id
    }

    /// Reflected class name.
    pub fn class_name(&self) -> String {
        self.0.class_name.clone()
    }

    /// Reflected class name without cloning it.
    pub fn class_name_str(&self) -> &str {
        &self.0.class_name
    }

    /// Instance name.
    pub fn name(&self) -> String {
        self.0.name.borrow().clone()
    }

    /// Instance name without cloning it.
    pub fn name_ref(&self) -> std::cell::Ref<'_, str> {
        std::cell::Ref::map(self.0.name.borrow(), String::as_str)
    }

    /// True when the instance name equals `wanted`, without cloning it.
    pub fn name_is(&self, wanted: &str) -> bool {
        self.0.name.borrow().as_str() == wanted
    }

    /// True when the class name equals `wanted`, without cloning it.
    pub fn class_name_is(&self, wanted: &str) -> bool {
        self.class_name_str() == wanted
    }

    /// Parent instance, if it is still alive.
    pub fn parent(&self) -> Option<Instance> {
        self.0
            .parent
            .borrow()
            .as_ref()
            .and_then(Weak::upgrade)
            .map(Instance)
    }

    /// Direct children in insertion order.
    pub fn children(&self) -> Vec<Instance> {
        self.0.children.borrow().clone()
    }

    /// Stored reflected property names, sorted for deterministic walks.
    pub fn property_names(&self) -> Vec<String> {
        let mut names: Vec<String> = self.0.properties.borrow().keys().cloned().collect();
        names.sort();
        names
    }

    /// Bound real-process address (0 when virtual only).
    pub fn real_address(&self) -> usize {
        self.0.real_address.get()
    }

    /// True once the instance has been destroyed.
    pub fn is_destroyed(&self) -> bool {
        self.0.destroyed.get()
    }

    /// True when the class is, or inherits from, `wanted`.
    pub fn is_a(&self, wanted: &str) -> bool {
        if wanted.is_empty() {
            return false;
        }
        if wanted == "Instance" {
            return true;
        }
        let mut current: &str = &self.0.class_name;
        for _ in 0..128 {
            if current == wanted {
                return true;
            }
            if current == "Instance" {
                break;
            }
            match self.0.class_parents.get(current) {
                Some(parent) => current = parent,
                None => break,
            }
        }
        false
    }

    /// True when `ancestor` is above this instance.
    pub fn is_descendant_of(&self, ancestor: &Instance) -> bool {
        let mut cursor = self.parent();
        for _ in 0..crate::runtime::MAX_TREE_DEPTH {
            match cursor {
                Some(node) => {
                    if node == *ancestor {
                        return true;
                    }
                    cursor = node.parent();
                }
                None => return false,
            }
        }
        false
    }

    /// Signal stored on this instance under `name`.
    pub fn find_signal(&self, name: &str) -> Option<Signal> {
        self.0.signals.borrow().get(name).cloned()
    }

    /// First direct child named `wanted`.
    pub fn find_child(&self, wanted: &str) -> Option<Instance> {
        self.0
            .children
            .borrow()
            .iter()
            .find(|child| child.name_is(wanted))
            .cloned()
    }

    pub(crate) fn set_parent(&self, parent: Option<&Instance>) {
        *self.0.parent.borrow_mut() = parent.map(|p| Rc::downgrade(&p.0));
    }

    pub(crate) fn add_child(&self, child: &Instance) {
        let mut children = self.0.children.borrow_mut();
        if !children.iter().any(|c| c == child) {
            children.push(child.clone());
        }
    }

    pub(crate) fn remove_child(&self, child: &Instance) {
        self.0.children.borrow_mut().retain(|c| c != child);
    }

    pub(crate) fn take_children(&self) -> Vec<Instance> {
        std::mem::take(&mut *self.0.children.borrow_mut())
    }
}

impl PartialEq for Instance {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for Instance {}

impl Hash for Instance {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.0.id.hash(state);
        self.0.owner_id.hash(state);
    }
}

impl std::fmt::Debug for Instance {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Instance")
            .field("id", &self.0.id)
            .field("class", &self.0.class_name)
            .field("name", &*self.0.name.borrow())
            .finish()
    }
}
