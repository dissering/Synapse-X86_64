//! Drawing objects and hooks.

use std::collections::HashMap;

use clvm_core::{GcRef, VMState, Value};

use crate::runtime::{
    drawing_value, get_root, invoke_callback_detached, lower_ascii, release_root, root_value,
    Shared, MAX_DRAWINGS, MAX_HOOKS,
};
use crate::variant::ReflectionVariant;

/// One Drawing object.
pub(crate) struct Drawing {
    pub(crate) id: u64,
    pub(crate) shape: String,
    pub(crate) removed: bool,
    pub(crate) properties: HashMap<String, ReflectionVariant>,
    pub(crate) userdata_root_key: u64,
    pub(crate) userdata: Option<GcRef>,
}

/// One registered Drawing hook.
pub(crate) struct Hook {
    /// Hook id kept for parity with the C++ record.
    #[allow(dead_code)]
    pub(crate) id: u64,
    pub(crate) event: String,
    pub(crate) callback_root_key: u64,
    pub(crate) active: bool,
}

/// Drawing object and hook registry.
pub(crate) struct DrawingManagerImpl {
    pub(crate) objects: HashMap<u64, Drawing>,
    pub(crate) object_order: Vec<u64>,
    pub(crate) hooks: HashMap<u64, Hook>,
    pub(crate) hook_order: Vec<u64>,
    pub(crate) next_object_id: u64,
    pub(crate) next_hook_id: u64,
}

impl DrawingManagerImpl {
    pub(crate) fn new() -> Self {
        Self {
            objects: HashMap::new(),
            object_order: Vec::new(),
            hooks: HashMap::new(),
            hook_order: Vec::new(),
            next_object_id: 1,
            next_hook_id: 1,
        }
    }

    pub(crate) fn active_count(&self) -> usize {
        self.objects.values().filter(|d| !d.removed).count()
    }

    pub(crate) fn active_hook_count(&self) -> usize {
        self.hooks.values().filter(|h| h.active).count()
    }
}

/// Canonical shape name, or an empty string for an unknown shape.
pub(crate) fn canonical_shape(shape: &str) -> String {
    match lower_ascii(shape).as_str() {
        "line" => "Line",
        "text" => "Text",
        "square" => "Square",
        "circle" => "Circle",
        "image" => "Image",
        "quad" => "Quad",
        "triangle" => "Triangle",
        _ => "",
    }
    .to_string()
}

/// True for the five hook events.
pub(crate) fn is_drawing_event(event: &str) -> bool {
    matches!(
        event,
        "created" | "updated" | "removed" | "cleared" | "render"
    )
}

fn default_properties(shape: &str) -> HashMap<String, ReflectionVariant> {
    use ReflectionVariant as V;
    let mut props = HashMap::new();
    props.insert("Visible".into(), V::make_bool(true));
    props.insert("Color".into(), V::make_color3(1.0, 1.0, 1.0));
    props.insert("Transparency".into(), V::make_number(1.0));
    props.insert("ZIndex".into(), V::make_integer(1));
    props.insert("Position".into(), V::make_vector2(0.0, 0.0));
    match shape {
        "Line" => {
            props.insert("Thickness".into(), V::make_number(1.0));
            props.insert("From".into(), V::make_vector2(0.0, 0.0));
            props.insert("To".into(), V::make_vector2(0.0, 0.0));
        }
        "Text" => {
            props.insert("Text".into(), V::make_string(""));
            props.insert("Size".into(), V::make_integer(14));
            props.insert("Center".into(), V::make_bool(true));
            props.insert("Outline".into(), V::make_bool(false));
            props.insert("OutlineColor".into(), V::make_color3(0.0, 0.0, 0.0));
            props.insert("Font".into(), V::make_integer(0));
        }
        "Square" | "Circle" | "Image" => {
            let side = if shape == "Circle" { 50.0 } else { 100.0 };
            props.insert("Size".into(), V::make_vector2(side, side));
            if shape == "Image" {
                props.insert("Data".into(), V::make_string(""));
            } else {
                props.insert("Filled".into(), V::make_bool(true));
                props.insert("Thickness".into(), V::make_number(1.0));
            }
        }
        "Quad" | "Triangle" => {
            props.insert("Thickness".into(), V::make_number(1.0));
            props.insert("PointA".into(), V::make_vector2(0.0, 0.0));
            props.insert("PointB".into(), V::make_vector2(0.0, 0.0));
            props.insert("PointC".into(), V::make_vector2(0.0, 0.0));
            if shape == "Quad" {
                props.insert("PointD".into(), V::make_vector2(0.0, 0.0));
            }
        }
        _ => {}
    }
    props
}

/// Create a Drawing and return its userdata value (Nil on failure).
pub(crate) fn create(shared: &Shared, vm: &mut VMState, shape: &str) -> Value {
    let canonical = canonical_shape(shape);
    if canonical.is_empty() {
        return Value::Nil;
    }
    {
        let state = shared.borrow();
        if state.drawing.active_count() >= MAX_DRAWINGS {
            return Value::Nil;
        }
    }
    let id = {
        let mut state = shared.borrow_mut();
        let id = state.drawing.next_object_id;
        state.drawing.next_object_id += 1;
        id
    };
    let userdata = drawing_value(shared, vm, id);
    let Value::Userdata(userdata_ref) = userdata else {
        return Value::Nil;
    };
    let root = root_value(shared, vm, userdata);
    {
        let mut state = shared.borrow_mut();
        state.drawing.objects.insert(
            id,
            Drawing {
                id,
                shape: canonical.clone(),
                removed: false,
                properties: default_properties(&canonical),
                userdata_root_key: root,
                userdata: Some(userdata_ref),
            },
        );
        state.drawing.object_order.push(id);
    }
    let shape_value = Value::String(vm.intern_str(&canonical));
    fire_hooks(shared, vm, "created", &[userdata, shape_value], None);
    userdata
}

/// Remove one Drawing and fire the removed hook.
pub(crate) fn remove(shared: &Shared, vm: &mut VMState, id: u64, caller: Option<GcRef>) -> bool {
    let (userdata, root) = {
        let mut state = shared.borrow_mut();
        let pair = {
            let Some(drawing) = state.drawing.objects.get_mut(&id) else {
                return false;
            };
            if drawing.removed {
                return false;
            }
            drawing.removed = true;
            (drawing.userdata, drawing.userdata_root_key)
        };
        state.drawing.object_order.retain(|entry| *entry != id);
        pair
    };
    if let Some(userdata) = userdata {
        fire_hooks(shared, vm, "removed", &[Value::Userdata(userdata)], caller);
    }
    if root != 0 {
        release_root(shared, vm, root);
    }
    if let Some(drawing) = shared.borrow_mut().drawing.objects.get_mut(&id) {
        drawing.userdata_root_key = 0;
        drawing.userdata = None;
    }
    true
}

/// Remove every active Drawing and fire cleared.
pub(crate) fn clear(shared: &Shared, vm: &mut VMState, caller: Option<GcRef>) {
    let ids: Vec<u64> = shared.borrow().drawing.object_order.clone();
    for id in ids {
        remove(shared, vm, id, caller);
    }
    fire_hooks(shared, vm, "cleared", &[], caller);
}

/// Active Drawing userdata in creation order.
pub(crate) fn get_drawings(shared: &Shared) -> Vec<Value> {
    let state = shared.borrow();
    let mut out = Vec::new();
    for id in &state.drawing.object_order {
        if let Some(drawing) = state.drawing.objects.get(id) {
            if !drawing.removed {
                if let Some(userdata) = drawing.userdata {
                    out.push(Value::Userdata(userdata));
                }
            }
        }
    }
    out
}

/// Active Drawing ids in creation order.
pub(crate) fn active_ids(shared: &Shared) -> Vec<u64> {
    let state = shared.borrow();
    state
        .drawing
        .object_order
        .iter()
        .filter(|id| {
            state
                .drawing
                .objects
                .get(id)
                .is_some_and(|drawing| !drawing.removed)
        })
        .copied()
        .collect()
}

/// Number of live Drawing objects.
pub(crate) fn active_count(shared: &Shared) -> usize {
    shared.borrow().drawing.active_count()
}

/// Number of active hooks.
pub(crate) fn hook_count(shared: &Shared) -> usize {
    shared.borrow().drawing.active_hook_count()
}

/// Register a hook, returning its id (0 on failure).
pub(crate) fn add_hook(shared: &Shared, vm: &mut VMState, event: &str, callback: Value) -> u64 {
    if !is_drawing_event(event) || !callback.is_callable() {
        return 0;
    }
    if shared.borrow().drawing.active_hook_count() >= MAX_HOOKS {
        return 0;
    }
    let callback_root = root_value(shared, vm, callback);
    let mut state = shared.borrow_mut();
    let id = state.drawing.next_hook_id;
    state.drawing.next_hook_id += 1;
    state.drawing.hooks.insert(
        id,
        Hook {
            id,
            event: event.to_string(),
            callback_root_key: callback_root,
            active: true,
        },
    );
    state.drawing.hook_order.push(id);
    id
}

/// Drop a hook.
pub(crate) fn remove_hook(shared: &Shared, vm: &mut VMState, hook_id: u64) -> bool {
    let root = {
        let mut state = shared.borrow_mut();
        let root = {
            let Some(hook) = state.drawing.hooks.get_mut(&hook_id) else {
                return false;
            };
            if !hook.active {
                return false;
            }
            hook.active = false;
            let root = hook.callback_root_key;
            hook.callback_root_key = 0;
            root
        };
        state.drawing.hook_order.retain(|id| *id != hook_id);
        root
    };
    if root != 0 {
        release_root(shared, vm, root);
    }
    true
}

/// Fire the render hook with the active Drawing list.
pub(crate) fn render(shared: &Shared, vm: &mut VMState, caller: Option<GcRef>) -> bool {
    let drawings = get_drawings(shared);
    let table = vm.new_table(drawings.len(), 0);
    for (index, drawing) in drawings.iter().enumerate() {
        let key = Value::Number((index + 1) as f64);
        if let Some(table_ref) = vm.table_mut(table) {
            table_ref.raw_set(key, *drawing);
        }
        vm.write_barrier_val(table, *drawing);
    }
    fire_hooks(shared, vm, "render", &[Value::Table(table)], caller)
}

/// Fire every active hook for `event`.
pub(crate) fn fire_hooks(
    shared: &Shared,
    vm: &mut VMState,
    event: &str,
    args: &[Value],
    caller: Option<GcRef>,
) -> bool {
    let order = shared.borrow().drawing.hook_order.clone();
    let mut invoked = false;
    let label = format!("drawing hook '{event}' error: ");
    for hook_id in order {
        let root = {
            let state = shared.borrow();
            match state.drawing.hooks.get(&hook_id) {
                Some(hook) if hook.active && hook.event == event => hook.callback_root_key,
                _ => continue,
            }
        };
        if root == 0 {
            continue;
        }
        let callback = get_root(shared, vm, root);
        if !callback.is_callable() {
            continue;
        }
        invoked = true;
        invoke_callback_detached(shared, vm, caller, callback, args, &label);
    }
    invoked
}
