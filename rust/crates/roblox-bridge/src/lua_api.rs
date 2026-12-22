//! Native Lua functions exposed by the bridge.
//!
//! The C++ implementation keeps every native body in one friend struct so the
//! headers stay free of CLVM plumbing.  The Rust port keeps that shape as free
//! functions over a [`HostContext`] plus the shared bridge state.

use std::rc::Rc;

use clvm_core::{GcRef, NativeFunc, VMState, Value, VmSignal};
use clvm_vm::host_api::{wrap_host_callback, HostCallback, HostContext};
use clvm_vm::vm::VM;

use crate::drawing;
use crate::instance::Instance;
use crate::runtime::{
    self, connect, create_instance, destroy_instance, disconnect, get_attribute, get_property,
    instance_from_handle, instance_value, is_public_signal_name, is_valid_class_name,
    is_valid_property_name, signal_value, to_lua, Shared, MAX_CLONE_DEPTH, MAX_STRING_VALUE_LENGTH,
    MAX_TASK_ARGS,
};
use crate::signal::Signal;
use crate::variant::{ReflectionVariant, VariantKind};

// ---------------------------------------------------------------------------
// Small helpers
// ---------------------------------------------------------------------------

fn fail(ctx: &mut HostContext<'_>, message: impl AsRef<str>) -> VmSignal {
    VM::new(ctx.vm).runtime_error(Some(ctx.co), message.as_ref(), 1)
}

fn value_string(vm: &VMState, value: Value) -> Option<String> {
    match value {
        Value::String(s) => vm
            .string_bytes(s)
            .map(|bytes| String::from_utf8_lossy(bytes).into_owned()),
        _ => None,
    }
}

fn arg_string(ctx: &HostContext<'_>, index: i32) -> Option<String> {
    value_string(ctx.vm, ctx.arg(index))
}

fn set_table_field(vm: &mut VMState, table: GcRef, key: &str, value: Value) {
    let interned = vm.intern_str(key);
    if let Some(object) = vm.table_mut(table) {
        object.raw_set(Value::String(interned), value);
    }
    vm.write_barrier(table, interned);
    vm.write_barrier_val(table, value);
}

fn set_global(vm: &mut VMState, name: &str, value: Value) {
    let interned = vm.intern_str(name);
    let globals = vm.globals();
    if let Some(object) = vm.table_mut(globals) {
        object.raw_set(Value::String(interned), value);
    }
    vm.write_barrier(globals, interned);
    vm.write_barrier_val(globals, value);
}

fn new_native(
    vm: &mut VMState,
    shared: &Shared,
    name: &str,
    f: impl Fn(&mut HostContext, &Shared) -> Result<(), VmSignal> + 'static,
) -> GcRef {
    let shared = shared.clone();
    let callback: HostCallback = Rc::new(move |ctx: &mut HostContext| f(ctx, &shared));
    vm.new_native(name, NativeFunc::Dynamic(wrap_host_callback(callback)))
}

fn lookup_method(vm: &mut VMState, shared: &Shared, class: &str, key: &str) -> Value {
    let methods = shared.borrow().methods;
    let interned = vm.intern_str(&format!("{class}:{key}"));
    vm.table_get(methods, Value::String(interned))
}

fn self_instance(
    ctx: &mut HostContext<'_>,
    shared: &Shared,
    member: &str,
    allow_destroyed: bool,
) -> Result<Instance, VmSignal> {
    let value = ctx.arg(0);
    let Some(instance) = instance_from_handle(shared, ctx.vm, value) else {
        return Err(fail(ctx, format!("{member}: expected Instance")));
    };
    if !allow_destroyed && instance.is_destroyed() {
        return Err(fail(
            ctx,
            format!(
                "{member}: instance '{}' ({} id {}) has been destroyed",
                instance.name(),
                instance.class_name(),
                instance.id()
            ),
        ));
    }
    Ok(instance)
}

fn self_signal(
    ctx: &mut HostContext<'_>,
    shared: &Shared,
    member: &str,
) -> Result<Signal, VmSignal> {
    let value = ctx.arg(0);
    match runtime::signal_from_value(shared, ctx.vm, value) {
        Some(signal) => Ok(signal),
        None => Err(fail(ctx, format!("{member}: expected RBXScriptSignal"))),
    }
}

fn self_connection(
    ctx: &mut HostContext<'_>,
    shared: &Shared,
    member: &str,
) -> Result<crate::signal::Connection, VmSignal> {
    let value = ctx.arg(0);
    match runtime::connection_from_value(shared, ctx.vm, value) {
        Some(connection) => Ok(connection),
        None => Err(fail(ctx, format!("{member}: expected RBXScriptConnection"))),
    }
}

fn self_drawing(ctx: &mut HostContext<'_>, shared: &Shared, member: &str) -> Result<u64, VmSignal> {
    let value = ctx.arg(0);
    match runtime::drawing_from_value(shared, ctx.vm, value) {
        Some(id) => Ok(id),
        None => Err(fail(ctx, format!("{member}: expected Drawing"))),
    }
}

fn join_class_member(prefix: &str, member: &str) -> String {
    format!("{prefix}:{member}")
}

fn push_instance(ctx: &mut HostContext, shared: &Shared, instance: &Instance) {
    let value = instance_value(shared, ctx.vm, instance);
    ctx.push_value(value);
}

fn push_instance_array(ctx: &mut HostContext, shared: &Shared, list: &[Instance]) {
    let table = ctx.vm.new_table(list.len(), 0);
    for (index, instance) in list.iter().enumerate() {
        let item = instance_value(shared, ctx.vm, instance);
        let key = Value::Number((index + 1) as f64);
        if let Some(object) = ctx.vm.table_mut(table) {
            object.raw_set(key, item);
        }
        ctx.vm.write_barrier_val(table, item);
    }
    ctx.push_table(Some(table));
}

// ---------------------------------------------------------------------------
// Metatables and the method cache
// ---------------------------------------------------------------------------

const INSTANCE_METHODS: [&str; 18] = [
    "GetChildren",
    "GetDescendants",
    "FindFirstChild",
    "FindFirstChildOfClass",
    "FindFirstChildWhichIsA",
    "WaitForChild",
    "IsA",
    "IsDescendantOf",
    "IsAncestorOf",
    "Destroy",
    "GetFullName",
    "ClearAllChildren",
    "Clone",
    "GetPropertyChangedSignal",
    "GetAttribute",
    "SetAttribute",
    "GetAttributes",
    "GetAttributeChangedSignal",
];

const SIGNAL_METHODS: [&str; 4] = ["Connect", "Once", "Wait", "Fire"];

/// Install the instance/signal/connection/drawing metatables and method cache.
pub(crate) fn install_metatables(vm: &mut VMState, shared: &Shared) {
    // ---- Instance ----
    let meta = vm.new_table(0, 16);
    for (name, function) in [
        (
            "__index",
            instance_index as fn(&mut HostContext, &Shared) -> Result<(), VmSignal>,
        ),
        ("__newindex", instance_new_index),
        ("__namecall", instance_namecall),
        ("__tostring", instance_to_string),
        ("__eq", instance_equals),
    ] {
        let native = new_native(vm, shared, &format!("instance.{name}"), function);
        set_table_field(vm, meta, name, Value::Native(native));
    }
    let type_name = Value::String(vm.intern_str("Instance"));
    set_table_field(vm, meta, "__type", type_name);
    shared.borrow_mut().instance_metatable = Some(meta);
    shared.borrow_mut().instance_metatable_root =
        runtime::root_value(shared, vm, Value::Table(meta));

    // ---- Signal ----
    let meta = vm.new_table(0, 16);
    for (name, function) in [
        (
            "__index",
            signal_index as fn(&mut HostContext, &Shared) -> Result<(), VmSignal>,
        ),
        ("__newindex", signal_new_index),
        ("__namecall", signal_namecall),
        ("__tostring", signal_to_string),
    ] {
        let native = new_native(vm, shared, &format!("signal.{name}"), function);
        set_table_field(vm, meta, name, Value::Native(native));
    }
    let type_name = Value::String(vm.intern_str("RBXScriptSignal"));
    set_table_field(vm, meta, "__type", type_name);
    shared.borrow_mut().signal_metatable = Some(meta);
    shared.borrow_mut().signal_metatable_root = runtime::root_value(shared, vm, Value::Table(meta));

    // ---- Connection ----
    let meta = vm.new_table(0, 16);
    for (name, function) in [
        (
            "__index",
            connection_index as fn(&mut HostContext, &Shared) -> Result<(), VmSignal>,
        ),
        ("__newindex", connection_new_index),
        ("__namecall", connection_namecall),
        ("__tostring", connection_to_string),
    ] {
        let native = new_native(vm, shared, &format!("connection.{name}"), function);
        set_table_field(vm, meta, name, Value::Native(native));
    }
    let type_name = Value::String(vm.intern_str("RBXScriptConnection"));
    set_table_field(vm, meta, "__type", type_name);
    shared.borrow_mut().connection_metatable = Some(meta);
    shared.borrow_mut().connection_metatable_root =
        runtime::root_value(shared, vm, Value::Table(meta));

    // ---- Drawing ----
    let meta = vm.new_table(0, 16);
    for (name, function) in [
        (
            "__index",
            drawing_index as fn(&mut HostContext, &Shared) -> Result<(), VmSignal>,
        ),
        ("__newindex", drawing_new_index),
        ("__namecall", drawing_namecall),
        ("__tostring", drawing_to_string),
    ] {
        let native = new_native(vm, shared, &format!("drawing.{name}"), function);
        set_table_field(vm, meta, name, Value::Native(native));
    }
    let type_name = Value::String(vm.intern_str("Drawing"));
    set_table_field(vm, meta, "__type", type_name);
    shared.borrow_mut().drawing_metatable = Some(meta);
    shared.borrow_mut().drawing_metatable_root =
        runtime::root_value(shared, vm, Value::Table(meta));

    // ---- cached dot-access methods ----
    for method in INSTANCE_METHODS {
        let name = method.to_string();
        let native = new_native(
            vm,
            shared,
            &format!("instance.{name}"),
            move |ctx, shared| instance_method_call(shared, &name, ctx),
        );
        let key = join_class_member("instance", method);
        set_table_field(vm, shared.borrow().methods, &key, Value::Native(native));
    }
    for method in SIGNAL_METHODS {
        let name = method.to_string();
        let native = new_native(vm, shared, &format!("signal.{name}"), move |ctx, shared| {
            signal_method_call(shared, &name, ctx)
        });
        let key = join_class_member("signal", method);
        set_table_field(vm, shared.borrow().methods, &key, Value::Native(native));
    }
    let name = "Disconnect".to_string();
    let native = new_native(vm, shared, "connection.Disconnect", move |ctx, shared| {
        connection_method_call(shared, &name, ctx)
    });
    set_table_field(
        vm,
        shared.borrow().methods,
        &join_class_member("connection", "Disconnect"),
        Value::Native(native),
    );
    let name = "Remove".to_string();
    let native = new_native(vm, shared, "drawing.Remove", move |ctx, shared| {
        drawing_method_call(shared, &name, ctx)
    });
    set_table_field(
        vm,
        shared.borrow().methods,
        &join_class_member("drawing", "Remove"),
        Value::Native(native),
    );
}

/// Install the script-visible globals and constructor libraries.
pub(crate) fn install_environment(vm: &mut VMState, shared: &Shared) {
    let game = shared.borrow().game.clone();
    if let Some(game) = game {
        let value = instance_value(shared, vm, &game);
        set_global(vm, "game", value);
    }
    let workspace = shared.borrow().workspace.clone();
    if let Some(workspace) = workspace {
        let value = instance_value(shared, vm, &workspace);
        set_global(vm, "workspace", value);
    }

    install_constructor_libraries(vm, shared);
    install_task_library(vm, shared);
    install_drawing_library(vm, shared);

    let native = new_native(vm, shared, "typeof", |ctx, shared| {
        global_typeof(ctx, shared)
    });
    set_global(vm, "typeof", Value::Native(native));
}

// ---------------------------------------------------------------------------
// Instance API
// ---------------------------------------------------------------------------

fn find_child(instance: &Instance, wanted: &str, recursive: bool) -> Option<Instance> {
    if !recursive {
        return instance
            .children()
            .into_iter()
            .find(|child| child.name() == wanted);
    }
    let mut stack: Vec<Instance> = instance.children().into_iter().rev().collect();
    while let Some(node) = stack.pop() {
        if node.name() == wanted {
            return Some(node);
        }
        stack.extend(node.children().into_iter().rev());
    }
    None
}

fn descendants(instance: &Instance) -> Vec<Instance> {
    let mut out = Vec::new();
    let mut stack: Vec<Instance> = instance.children().into_iter().rev().collect();
    while let Some(node) = stack.pop() {
        out.push(node.clone());
        stack.extend(node.children().into_iter().rev());
    }
    out
}

fn clone_node(
    shared: &Shared,
    vm: &mut VMState,
    source: &Instance,
    parent: Option<&Instance>,
    depth: usize,
    error: &mut Option<String>,
) -> Option<Instance> {
    if depth > MAX_CLONE_DEPTH {
        *error = Some("Clone: tree depth exceeds 256".into());
        return None;
    }
    let copy = match create_instance(shared, vm, parent, &source.class_name(), &source.name()) {
        Ok(copy) => copy,
        Err(err) => {
            *error = Some(err.message().to_string());
            return None;
        }
    };
    let properties: Vec<(String, ReflectionVariant)> = source
        .0
        .properties
        .borrow()
        .iter()
        .map(|(key, value)| (key.clone(), value.clone()))
        .collect();
    for (key, value) in properties {
        if let Err(err) = runtime::set_property(shared, vm, &copy, &key, &value, None) {
            *error = Some(err.message().to_string());
            return None;
        }
    }
    let attributes: Vec<(String, ReflectionVariant)> = source
        .0
        .attributes
        .borrow()
        .iter()
        .map(|(key, value)| (key.clone(), value.clone()))
        .collect();
    for (key, value) in attributes {
        if !runtime::set_attribute(shared, vm, &copy, &key, &value, None) {
            *error = Some(format!("Clone: failed to copy attribute '{key}'"));
            return None;
        }
    }
    for child in source.children() {
        clone_node(shared, vm, &child, Some(&copy), depth + 1, error)?;
    }
    Some(copy)
}

fn instance_index(ctx: &mut HostContext<'_>, shared: &Shared) -> Result<(), VmSignal> {
    let instance = self_instance(ctx, shared, "__index", true)?;
    let Some(key) = arg_string(ctx, 1) else {
        ctx.push_nil();
        return Ok(());
    };
    let method = lookup_method(ctx.vm, shared, "instance", &key);
    if !method.is_nil() {
        ctx.push_value(method);
        return Ok(());
    }
    if is_public_signal_name(&key) {
        let signal = runtime::get_signal(shared, &instance, &key);
        let value = signal_value(shared, ctx.vm, &signal);
        ctx.push_value(value);
        return Ok(());
    }
    if let Some(property) = get_property(shared, &instance, &key) {
        let value = to_lua(shared, ctx.vm, &property);
        ctx.push_value(value);
        return Ok(());
    }
    for child in instance.children() {
        if child.name() == key {
            push_instance(ctx, shared, &child);
            return Ok(());
        }
    }
    ctx.push_nil();
    Ok(())
}

fn instance_new_index(ctx: &mut HostContext<'_>, shared: &Shared) -> Result<(), VmSignal> {
    let instance = self_instance(ctx, shared, "__newindex", false)?;
    let Some(key) = arg_string(ctx, 1) else {
        return Err(fail(ctx, "Instance properties require a string key"));
    };
    let value = ctx.arg(2);
    if value.is_nil() {
        if key == "Parent" {
            return runtime::set_parent(shared, ctx.vm, &instance, None, Some(ctx.co))
                .map_err(|err| fail(ctx, err.message()));
        }
        return Err(fail(ctx, format!("cannot assign nil to property '{key}'")));
    }
    let variant = runtime::from_lua(shared, ctx.vm, value);
    if variant.kind == VariantKind::Nil {
        return Err(fail(
            ctx,
            format!(
                "cannot assign {} to property '{key}'",
                ctx.vm.type_name(value)
            ),
        ));
    }
    runtime::set_property(shared, ctx.vm, &instance, &key, &variant, Some(ctx.co))
        .map_err(|err| fail(ctx, err.message()))
}

fn instance_namecall(ctx: &mut HostContext<'_>, shared: &Shared) -> Result<(), VmSignal> {
    let instance = self_instance(ctx, shared, "__namecall", true)?;
    let method = match ctx.vm.coroutine(ctx.co).and_then(|c| c.namecall_method) {
        Some(name) => ctx
            .vm
            .string_bytes(name)
            .map(|b| String::from_utf8_lossy(b).into_owned())
            .unwrap_or_default(),
        None => return Err(fail(ctx, "instance namecall without a method name")),
    };
    instance_method_call_for(shared, &method, ctx, instance)
}

fn instance_method_call(
    shared: &Shared,
    method: &str,
    ctx: &mut HostContext<'_>,
) -> Result<(), VmSignal> {
    let instance = self_instance(ctx, shared, method, true)?;
    instance_method_call_for(shared, method, ctx, instance)
}

fn instance_method_call_for(
    shared: &Shared,
    method: &str,
    ctx: &mut HostContext<'_>,
    instance: Instance,
) -> Result<(), VmSignal> {
    if method == "GetChildren" {
        let children = instance.children();
        push_instance_array(ctx, shared, &children);
        return Ok(());
    }
    if method == "GetDescendants" {
        let list = descendants(&instance);
        push_instance_array(ctx, shared, &list);
        return Ok(());
    }
    if method == "FindFirstChild" {
        let Some(wanted) = arg_string(ctx, 1) else {
            return Err(fail(ctx, "FindFirstChild: name must be a string"));
        };
        let recursive = ctx.to_bool(2, false);
        match find_child(&instance, &wanted, recursive) {
            Some(found) => push_instance(ctx, shared, &found),
            None => ctx.push_nil(),
        }
        return Ok(());
    }
    if method == "FindFirstChildOfClass" {
        let Some(wanted) = arg_string(ctx, 1) else {
            return Err(fail(
                ctx,
                "FindFirstChildOfClass: class name must be a string",
            ));
        };
        match instance
            .children()
            .into_iter()
            .find(|child| child.class_name() == wanted)
        {
            Some(found) => push_instance(ctx, shared, &found),
            None => ctx.push_nil(),
        }
        return Ok(());
    }
    if method == "FindFirstChildWhichIsA" {
        let Some(wanted) = arg_string(ctx, 1) else {
            return Err(fail(
                ctx,
                "FindFirstChildWhichIsA: class name must be a string",
            ));
        };
        let recursive = ctx.to_bool(2, false);
        let found = if recursive {
            descendants(&instance)
                .into_iter()
                .find(|node| node.is_a(&wanted))
        } else {
            instance
                .children()
                .into_iter()
                .find(|child| child.is_a(&wanted))
        };
        match found {
            Some(found) => push_instance(ctx, shared, &found),
            None => ctx.push_nil(),
        }
        return Ok(());
    }
    if method == "WaitForChild" {
        if instance.is_destroyed() {
            return Err(fail(ctx, "WaitForChild: instance has been destroyed"));
        }
        let Some(wanted) = arg_string(ctx, 1) else {
            return Err(fail(ctx, "WaitForChild: name must be a string"));
        };
        let mut recursive = false;
        let mut has_timeout = false;
        let mut timeout = 0.0;
        for index in 2..ctx.nargs {
            match ctx.arg(index) {
                Value::Nil => {}
                Value::Boolean(flag) => recursive = flag,
                Value::Number(seconds) => {
                    has_timeout = true;
                    timeout = seconds;
                }
                _ => return Err(fail(
                    ctx,
                    "WaitForChild: timeout must be a number or recursive flag must be a boolean",
                )),
            }
        }
        if has_timeout && (!timeout.is_finite() || timeout < 0.0) {
            return Err(fail(
                ctx,
                "WaitForChild: timeout must be a finite non-negative number",
            ));
        }
        if let Some(found) = find_child(&instance, &wanted, recursive) {
            push_instance(ctx, shared, &found);
            return Ok(());
        }
        if has_timeout && timeout <= 0.0 {
            ctx.push_nil();
            return Ok(());
        }
        let co = ctx.co;
        let main = ctx.vm.main_thread();
        let outside = co == main
            || ctx
                .vm
                .coroutine(co)
                .map(|c| c.caller.is_none())
                .unwrap_or(true);
        if outside {
            return Err(fail(
                ctx,
                "WaitForChild: attempt to yield from outside a coroutine",
            ));
        }
        let now = shared.borrow().scheduler.now();
        let id = {
            let mut state = shared.borrow_mut();
            let id = state.next_child_waiter_id;
            state.next_child_waiter_id += 1;
            id
        };
        let root = runtime::root_value(shared, ctx.vm, Value::Coroutine(co));
        {
            let mut state = shared.borrow_mut();
            let warn_time = state.wait_for_child_warn_time;
            state.child_waiters.push(runtime::ChildWaiter {
                id,
                parent: instance.clone(),
                name: wanted,
                recursive,
                co,
                coroutine_root_key: root,
                deadline: if has_timeout { now + timeout } else { 0.0 },
                warn_at: if !has_timeout && warn_time > 0.0 {
                    now + warn_time
                } else {
                    0.0
                },
                warned: false,
            });
        }
        VM::new(ctx.vm).yield_current_coroutine(Some(co), &[])?;
        return Ok(());
    }
    if method == "GetService" || method == "service" || method == "Service" {
        let game = shared.borrow().game.clone();
        if game.as_ref() != Some(&instance) {
            return Err(fail(ctx, "GetService: expected the DataModel"));
        }
        let Some(service_name) = arg_string(ctx, 1) else {
            return Err(fail(ctx, "GetService: name must be a string"));
        };
        if service_name == "Workspace" {
            if let Some(workspace) = shared.borrow().workspace.clone() {
                push_instance(ctx, shared, &workspace);
                return Ok(());
            }
        }
        for child in instance.children() {
            if child.class_name() == service_name || child.name() == service_name {
                push_instance(ctx, shared, &child);
                return Ok(());
            }
        }
        if !is_valid_class_name(&service_name) {
            return Err(fail(
                ctx,
                format!("GetService: invalid service name '{service_name}'"),
            ));
        }
        match create_instance(
            shared,
            ctx.vm,
            Some(&instance),
            &service_name,
            &service_name,
        ) {
            Ok(service) => {
                push_instance(ctx, shared, &service);
                Ok(())
            }
            Err(err) => Err(fail(
                ctx,
                if err.message().is_empty() {
                    "GetService failed".to_string()
                } else {
                    err.message().to_string()
                },
            )),
        }
    } else if method == "FindService" {
        let game = shared.borrow().game.clone();
        if game.as_ref() != Some(&instance) {
            return Err(fail(ctx, "FindService: expected the DataModel"));
        }
        let Some(service_name) = arg_string(ctx, 1) else {
            return Err(fail(ctx, "FindService: name must be a string"));
        };
        if service_name == "Workspace" {
            if let Some(workspace) = shared.borrow().workspace.clone() {
                push_instance(ctx, shared, &workspace);
                return Ok(());
            }
        }
        for child in instance.children() {
            if child.class_name() == service_name || child.name() == service_name {
                push_instance(ctx, shared, &child);
                return Ok(());
            }
        }
        ctx.push_nil();
        Ok(())
    } else if method == "IsKeyDown" || method == "IsMouseButtonPressed" {
        let argument = ctx.arg(1);
        let variant = runtime::from_lua(shared, ctx.vm, argument);
        let name_value = if argument.is_str() {
            value_string(ctx.vm, argument).unwrap_or_default()
        } else if variant.kind == VariantKind::EnumItem {
            variant.enum_item_name.clone()
        } else {
            String::new()
        };
        if method == "IsKeyDown" {
            ctx.push_bool(!name_value.is_empty() && runtime::is_key_down(shared, &name_value));
            return Ok(());
        }
        let mut button = 0;
        match name_value.as_str() {
            "MouseButton1" | "Button1" => button = 1,
            "MouseButton2" | "Button2" => button = 2,
            _ => {
                if let Value::Number(n) = argument {
                    button = n as i32;
                }
            }
        }
        ctx.push_bool(button != 0 && runtime::is_mouse_button_pressed(shared, button));
        Ok(())
    } else if method == "IsFocused" {
        ctx.push_bool(shared.borrow().focused);
        Ok(())
    } else if method == "GetKeysPressed" {
        let pressed = shared.borrow().pressed_keys.clone();
        let table = ctx.vm.new_table(pressed.len(), 0);
        let keyboard = to_lua(
            shared,
            ctx.vm,
            &ReflectionVariant::make_enum_item("UserInputType", "Keyboard", 0),
        );
        let begin = to_lua(
            shared,
            ctx.vm,
            &ReflectionVariant::make_enum_item("UserInputState", "Begin", 0),
        );
        for (index, key) in pressed.iter().enumerate() {
            let item = ctx.vm.new_table(0, 4);
            let key_code = to_lua(
                shared,
                ctx.vm,
                &ReflectionVariant::make_enum_item("KeyCode", key.clone(), 0),
            );
            for (name, value) in [
                ("KeyCode", key_code),
                ("UserInputType", keyboard),
                ("UserInputState", begin),
            ] {
                let interned = ctx.vm.intern_str(name);
                if let Some(object) = ctx.vm.table_mut(item) {
                    object.raw_set(Value::String(interned), value);
                }
                ctx.vm.write_barrier(item, interned);
                ctx.vm.write_barrier_val(item, value);
            }
            let slot = Value::Number((index + 1) as f64);
            if let Some(object) = ctx.vm.table_mut(table) {
                object.raw_set(slot, Value::Table(item));
            }
            ctx.vm.write_barrier_val(table, slot);
            ctx.vm.write_barrier_val(table, Value::Table(item));
        }
        ctx.push_table(Some(table));
        Ok(())
    } else if method == "IsA" {
        let Some(wanted) = arg_string(ctx, 1) else {
            return Err(fail(ctx, "IsA: class name must be a string"));
        };
        ctx.push_bool(instance.is_a(&wanted));
        Ok(())
    } else if method == "IsDescendantOf" {
        let Some(ancestor) = instance_from_handle(shared, ctx.vm, ctx.arg(1)) else {
            return Err(fail(ctx, "IsDescendantOf: expected Instance"));
        };
        ctx.push_bool(instance.is_descendant_of(&ancestor));
        Ok(())
    } else if method == "IsAncestorOf" {
        let Some(descendant) = instance_from_handle(shared, ctx.vm, ctx.arg(1)) else {
            return Err(fail(ctx, "IsAncestorOf: expected Instance"));
        };
        ctx.push_bool(descendant.is_descendant_of(&instance));
        Ok(())
    } else if method == "Destroy" {
        destroy_instance(shared, ctx.vm, &instance, Some(ctx.co))
            .map_err(|err| fail(ctx, err.message()))
    } else if method == "GetFullName" {
        let full_name = runtime::instance_path(&instance);
        ctx.push_string(full_name.as_bytes());
        Ok(())
    } else if method == "ClearAllChildren" {
        let children = instance.children();
        for child in children {
            let _ = destroy_instance(shared, ctx.vm, &child, Some(ctx.co));
        }
        Ok(())
    } else if method == "Clone" {
        let mut error = None;
        match clone_node(shared, ctx.vm, &instance, None, 0, &mut error) {
            Some(cloned) => {
                push_instance(ctx, shared, &cloned);
                Ok(())
            }
            None => Err(fail(
                ctx,
                error.unwrap_or_else(|| "Clone failed".to_string()),
            )),
        }
    } else if method == "GetPropertyChangedSignal" {
        let Some(property_name) = arg_string(ctx, 1) else {
            return Err(fail(
                ctx,
                "GetPropertyChangedSignal: property name must be a valid string",
            ));
        };
        if !is_valid_property_name(&property_name) {
            return Err(fail(
                ctx,
                "GetPropertyChangedSignal: property name must be a valid string",
            ));
        }
        let signal = runtime::get_signal(
            shared,
            &instance,
            &format!("PropertyChanged:{property_name}"),
        );
        let value = signal_value(shared, ctx.vm, &signal);
        ctx.push_value(value);
        Ok(())
    } else if method == "GetAttribute" {
        let Some(attribute_name) = arg_string(ctx, 1) else {
            return Err(fail(ctx, "GetAttribute: name must be a string"));
        };
        match get_attribute(&instance, &attribute_name) {
            Some(value) => {
                let converted = to_lua(shared, ctx.vm, &value);
                ctx.push_value(converted);
            }
            None => ctx.push_nil(),
        }
        Ok(())
    } else if method == "SetAttribute" {
        let Some(attribute_name) = arg_string(ctx, 1) else {
            return Err(fail(
                ctx,
                "SetAttribute: attribute name must be a valid string",
            ));
        };
        if !is_valid_property_name(&attribute_name) {
            return Err(fail(
                ctx,
                "SetAttribute: attribute name must be a valid string",
            ));
        }
        let raw = ctx.arg(2);
        let value = if raw.is_nil() {
            ReflectionVariant::make_nil()
        } else {
            runtime::from_lua(shared, ctx.vm, raw)
        };
        if !raw.is_nil() && value.kind == VariantKind::Nil {
            return Err(fail(
                ctx,
                format!(
                    "SetAttribute: unsupported value type {}",
                    ctx.vm.type_name(raw)
                ),
            ));
        }
        if !runtime::set_attribute(
            shared,
            ctx.vm,
            &instance,
            &attribute_name,
            &value,
            Some(ctx.co),
        ) {
            return Err(fail(
                ctx,
                format!("SetAttribute: failed for attribute '{attribute_name}'"),
            ));
        }
        Ok(())
    } else if method == "GetAttributes" {
        let attributes: Vec<(String, ReflectionVariant)> = instance
            .0
            .attributes
            .borrow()
            .iter()
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect();
        let table = ctx.vm.new_table(0, attributes.len());
        for (key, value) in attributes {
            let interned = ctx.vm.intern_str(&key);
            let converted = to_lua(shared, ctx.vm, &value);
            if let Some(object) = ctx.vm.table_mut(table) {
                object.raw_set(Value::String(interned), converted);
            }
            ctx.vm.write_barrier(table, interned);
            ctx.vm.write_barrier_val(table, converted);
        }
        ctx.push_table(Some(table));
        Ok(())
    } else if method == "GetAttributeChangedSignal" {
        let Some(attribute_name) = arg_string(ctx, 1) else {
            return Err(fail(
                ctx,
                "GetAttributeChangedSignal: name must be a string",
            ));
        };
        let signal = runtime::get_signal(
            shared,
            &instance,
            &format!("AttributeChanged:{attribute_name}"),
        );
        let value = signal_value(shared, ctx.vm, &signal);
        ctx.push_value(value);
        Ok(())
    } else {
        Err(fail(
            ctx,
            format!(
                "'{method}' is not a valid member of {}",
                instance.class_name()
            ),
        ))
    }
}

fn instance_to_string(ctx: &mut HostContext<'_>, shared: &Shared) -> Result<(), VmSignal> {
    let instance = self_instance(ctx, shared, "__tostring", true)?;
    ctx.push_string(instance.name().as_bytes());
    Ok(())
}

fn instance_equals(ctx: &mut HostContext<'_>, shared: &Shared) -> Result<(), VmSignal> {
    let equal = match (
        instance_from_handle(shared, ctx.vm, ctx.arg(0)),
        instance_from_handle(shared, ctx.vm, ctx.arg(1)),
    ) {
        (Some(a), Some(b)) => a == b,
        _ => false,
    };
    ctx.push_bool(equal);
    Ok(())
}

// ---------------------------------------------------------------------------
// Signal / Connection API
// ---------------------------------------------------------------------------

fn signal_index(ctx: &mut HostContext<'_>, shared: &Shared) -> Result<(), VmSignal> {
    let signal = self_signal(ctx, shared, "__index")?;
    let _ = signal;
    let Some(key) = arg_string(ctx, 1) else {
        ctx.push_nil();
        return Ok(());
    };
    let method = lookup_method(ctx.vm, shared, "signal", &key);
    if !method.is_nil() {
        ctx.push_value(method);
        return Ok(());
    }
    ctx.push_nil();
    Ok(())
}

fn signal_new_index(ctx: &mut HostContext<'_>, _shared: &Shared) -> Result<(), VmSignal> {
    Err(fail(ctx, "RBXScriptSignal properties are read-only"))
}

fn signal_namecall(ctx: &mut HostContext<'_>, shared: &Shared) -> Result<(), VmSignal> {
    let _signal = self_signal(ctx, shared, "__namecall")?;
    let method = match ctx.vm.coroutine(ctx.co).and_then(|c| c.namecall_method) {
        Some(name) => ctx
            .vm
            .string_bytes(name)
            .map(|b| String::from_utf8_lossy(b).into_owned())
            .unwrap_or_default(),
        None => return Err(fail(ctx, "signal namecall without a method name")),
    };
    signal_method_call(shared, &method, ctx)
}

fn signal_method_call(
    shared: &Shared,
    method: &str,
    ctx: &mut HostContext<'_>,
) -> Result<(), VmSignal> {
    let signal = self_signal(ctx, shared, method)?;
    if method == "Connect" || method == "Once" {
        let callback = ctx.arg(1);
        if !callback.is_callable() {
            return Err(fail(ctx, format!("{method}: expected function")));
        }
        let connection = connect(shared, ctx.vm, &signal, callback, method == "Once");
        let value = runtime::connection_value(shared, ctx.vm, &connection);
        ctx.push_value(value);
        return Ok(());
    }
    if method == "Fire" {
        if (ctx.nargs - 1).max(0) as usize > MAX_TASK_ARGS {
            return Err(fail(ctx, "Fire: too many arguments"));
        }
        let mut args = Vec::new();
        for index in 1..ctx.nargs {
            args.push(ctx.arg(index));
        }
        runtime::signal_fire(shared, ctx.vm, &signal, &args, Some(ctx.co));
        return Ok(());
    }
    if method == "Wait" {
        return runtime::signal_wait(shared, ctx.vm, &signal, ctx.co);
    }
    Err(fail(
        ctx,
        format!("'{method}' is not a valid member of RBXScriptSignal"),
    ))
}

fn signal_to_string(ctx: &mut HostContext<'_>, shared: &Shared) -> Result<(), VmSignal> {
    let signal = self_signal(ctx, shared, "__tostring")?;
    ctx.push_string(format!("Signal({})", signal.name()).as_bytes());
    Ok(())
}

fn connection_index(ctx: &mut HostContext<'_>, shared: &Shared) -> Result<(), VmSignal> {
    let connection = self_connection(ctx, shared, "__index")?;
    let Some(key) = arg_string(ctx, 1) else {
        ctx.push_nil();
        return Ok(());
    };
    if key == "Connected" {
        ctx.push_bool(connection.connected());
        return Ok(());
    }
    let method = lookup_method(ctx.vm, shared, "connection", &key);
    if !method.is_nil() {
        ctx.push_value(method);
        return Ok(());
    }
    ctx.push_nil();
    Ok(())
}

fn connection_new_index(ctx: &mut HostContext<'_>, _shared: &Shared) -> Result<(), VmSignal> {
    Err(fail(ctx, "RBXScriptConnection properties are read-only"))
}

fn connection_namecall(ctx: &mut HostContext<'_>, shared: &Shared) -> Result<(), VmSignal> {
    let _connection = self_connection(ctx, shared, "__namecall")?;
    let method = match ctx.vm.coroutine(ctx.co).and_then(|c| c.namecall_method) {
        Some(name) => ctx
            .vm
            .string_bytes(name)
            .map(|b| String::from_utf8_lossy(b).into_owned())
            .unwrap_or_default(),
        None => return Err(fail(ctx, "connection namecall without a method name")),
    };
    connection_method_call(shared, &method, ctx)
}

fn connection_method_call(
    shared: &Shared,
    method: &str,
    ctx: &mut HostContext<'_>,
) -> Result<(), VmSignal> {
    let connection = self_connection(ctx, shared, method)?;
    if method == "Disconnect" {
        if let Some(signal) = connection.signal() {
            disconnect(shared, ctx.vm, &signal, connection.id());
        }
        return Ok(());
    }
    Err(fail(
        ctx,
        format!("'{method}' is not a valid member of RBXScriptConnection"),
    ))
}

fn connection_to_string(ctx: &mut HostContext<'_>, shared: &Shared) -> Result<(), VmSignal> {
    let connection = self_connection(ctx, shared, "__tostring")?;
    let name = connection
        .signal()
        .map(|signal| signal.name().to_string())
        .unwrap_or_else(|| "?".to_string());
    ctx.push_string(format!("Connection({name})").as_bytes());
    Ok(())
}

// ---------------------------------------------------------------------------
// Drawing API
// ---------------------------------------------------------------------------

fn drawing_index(ctx: &mut HostContext<'_>, shared: &Shared) -> Result<(), VmSignal> {
    let id = self_drawing(ctx, shared, "__index")?;
    let Some(key) = arg_string(ctx, 1) else {
        ctx.push_nil();
        return Ok(());
    };
    let method = lookup_method(ctx.vm, shared, "drawing", &key);
    if !method.is_nil() {
        ctx.push_value(method);
        return Ok(());
    }
    let property = shared
        .borrow()
        .drawing
        .objects
        .get(&id)
        .and_then(|drawing| drawing.properties.get(&key).cloned());
    match property {
        Some(value) => {
            let converted = to_lua(shared, ctx.vm, &value);
            ctx.push_value(converted);
        }
        None => ctx.push_nil(),
    }
    Ok(())
}

fn drawing_new_index(ctx: &mut HostContext<'_>, shared: &Shared) -> Result<(), VmSignal> {
    let id = self_drawing(ctx, shared, "__newindex")?;
    let userdata = match ctx.arg(0) {
        Value::Userdata(userdata) => userdata,
        _ => return Err(fail(ctx, "Drawing.__newindex: expected Drawing")),
    };
    let removed = shared
        .borrow()
        .drawing
        .objects
        .get(&id)
        .map(|drawing| drawing.removed)
        .unwrap_or(true);
    if removed {
        return Err(fail(ctx, "Drawing: object has been removed"));
    }
    let Some(key) = arg_string(ctx, 1) else {
        return Err(fail(ctx, "Drawing properties require a valid string key"));
    };
    if !is_valid_property_name(&key) {
        return Err(fail(ctx, "Drawing properties require a valid string key"));
    }
    let value = ctx.arg(2);
    if value.is_nil() {
        return Err(fail(
            ctx,
            format!("cannot assign nil to Drawing property '{key}'"),
        ));
    }
    let variant = runtime::from_lua(shared, ctx.vm, value);
    if variant.kind == VariantKind::Nil {
        return Err(fail(
            ctx,
            format!(
                "cannot assign {} to Drawing property '{key}'",
                ctx.vm.type_name(value)
            ),
        ));
    }
    if variant.kind == VariantKind::String && variant.string_value.len() > MAX_STRING_VALUE_LENGTH {
        return Err(fail(
            ctx,
            format!("Drawing property '{key}' exceeds string size limit"),
        ));
    }
    if let Some(drawing) = shared.borrow_mut().drawing.objects.get_mut(&id) {
        drawing.properties.insert(key.clone(), variant.clone());
    }
    let new_value = to_lua(shared, ctx.vm, &variant);
    let key_value = Value::String(ctx.vm.intern_str(&key));
    drawing::fire_hooks(
        shared,
        ctx.vm,
        "updated",
        &[Value::Userdata(userdata), key_value, new_value],
        Some(ctx.co),
    );
    Ok(())
}

fn drawing_namecall(ctx: &mut HostContext<'_>, shared: &Shared) -> Result<(), VmSignal> {
    let _id = self_drawing(ctx, shared, "__namecall")?;
    let method = match ctx.vm.coroutine(ctx.co).and_then(|c| c.namecall_method) {
        Some(name) => ctx
            .vm
            .string_bytes(name)
            .map(|b| String::from_utf8_lossy(b).into_owned())
            .unwrap_or_default(),
        None => return Err(fail(ctx, "Drawing namecall without a method name")),
    };
    drawing_method_call(shared, &method, ctx)
}

fn drawing_method_call(
    shared: &Shared,
    method: &str,
    ctx: &mut HostContext<'_>,
) -> Result<(), VmSignal> {
    let id = self_drawing(ctx, shared, method)?;
    if method == "Remove" {
        let removed = shared
            .borrow()
            .drawing
            .objects
            .get(&id)
            .map(|drawing| drawing.removed)
            .unwrap_or(true);
        if !removed {
            drawing::remove(shared, ctx.vm, id, Some(ctx.co));
        }
        return Ok(());
    }
    Err(fail(
        ctx,
        format!("'{method}' is not a valid member of Drawing"),
    ))
}

fn drawing_to_string(ctx: &mut HostContext<'_>, shared: &Shared) -> Result<(), VmSignal> {
    let id = self_drawing(ctx, shared, "__tostring")?;
    let shape = shared
        .borrow()
        .drawing
        .objects
        .get(&id)
        .map(|drawing| drawing.shape.clone())
        .unwrap_or_default();
    ctx.push_string(format!("Drawing({shape})").as_bytes());
    Ok(())
}

// ---------------------------------------------------------------------------
// Constructor libraries
// ---------------------------------------------------------------------------

fn number_arg(ctx: &HostContext<'_>, index: i32, fallback: f64) -> f64 {
    if ctx.arg(index).is_nil() {
        fallback
    } else {
        ctx.to_number(index, fallback)
    }
}

fn finite_float(value: f64) -> f32 {
    if value.is_finite() {
        value as f32
    } else {
        0.0
    }
}

fn install_constructor_libraries(vm: &mut VMState, shared: &Shared) {
    // ---- Instance ----
    let instance_lib = vm.new_table(0, 4);
    let native = new_native(vm, shared, "Instance.new", |ctx, shared| {
        global_instance_new(ctx, shared)
    });
    set_table_field(vm, instance_lib, "new", Value::Native(native));
    set_global(vm, "Instance", Value::Table(instance_lib));

    // ---- Vector3 (native CLVM vector) ----
    let vector3_lib = vm.new_table(0, 8);
    let native = new_native(vm, shared, "Vector3.new", |ctx, _shared| {
        let x = finite_float(number_arg(ctx, 0, 0.0));
        let y = finite_float(number_arg(ctx, 1, 0.0));
        let z = finite_float(number_arg(ctx, 2, 0.0));
        ctx.push_vector(x, y, z);
        Ok(())
    });
    set_table_field(vm, vector3_lib, "new", Value::Native(native));
    set_table_field(
        vm,
        vector3_lib,
        "zero",
        Value::Vector(clvm_core::Vec3::new(0.0, 0.0, 0.0)),
    );
    set_table_field(
        vm,
        vector3_lib,
        "one",
        Value::Vector(clvm_core::Vec3::new(1.0, 1.0, 1.0)),
    );
    set_global(vm, "Vector3", Value::Table(vector3_lib));

    // ---- Vector2 ----
    let vector2_lib = vm.new_table(0, 8);
    let native = new_native(vm, shared, "Vector2.new", |ctx, shared| {
        let x = finite_float(number_arg(ctx, 0, 0.0));
        let y = finite_float(number_arg(ctx, 1, 0.0));
        let value = to_lua(shared, ctx.vm, &ReflectionVariant::make_vector2(x, y));
        ctx.push_value(value);
        Ok(())
    });
    set_table_field(vm, vector2_lib, "new", Value::Native(native));
    let zero = to_lua(shared, vm, &ReflectionVariant::make_vector2(0.0, 0.0));
    set_table_field(vm, vector2_lib, "zero", zero);
    let one = to_lua(shared, vm, &ReflectionVariant::make_vector2(1.0, 1.0));
    set_table_field(vm, vector2_lib, "one", one);
    set_global(vm, "Vector2", Value::Table(vector2_lib));

    // ---- Color3 ----
    let color3_lib = vm.new_table(0, 8);
    let native = new_native(vm, shared, "Color3.new", |ctx, shared| {
        let r = finite_float(number_arg(ctx, 0, 0.0));
        let g = finite_float(number_arg(ctx, 1, 0.0));
        let b = finite_float(number_arg(ctx, 2, 0.0));
        let value = to_lua(shared, ctx.vm, &ReflectionVariant::make_color3(r, g, b));
        ctx.push_value(value);
        Ok(())
    });
    set_table_field(vm, color3_lib, "new", Value::Native(native));
    let native = new_native(vm, shared, "Color3.fromRGB", |ctx, shared| {
        let r = finite_float(number_arg(ctx, 0, 0.0) / 255.0);
        let g = finite_float(number_arg(ctx, 1, 0.0) / 255.0);
        let b = finite_float(number_arg(ctx, 2, 0.0) / 255.0);
        let value = to_lua(shared, ctx.vm, &ReflectionVariant::make_color3(r, g, b));
        ctx.push_value(value);
        Ok(())
    });
    set_table_field(vm, color3_lib, "fromRGB", Value::Native(native));
    let white = to_lua(shared, vm, &ReflectionVariant::make_color3(1.0, 1.0, 1.0));
    set_table_field(vm, color3_lib, "white", white);
    let black = to_lua(shared, vm, &ReflectionVariant::make_color3(0.0, 0.0, 0.0));
    set_table_field(vm, color3_lib, "black", black);
    set_global(vm, "Color3", Value::Table(color3_lib));

    // ---- CFrame ----
    let cframe_lib = vm.new_table(0, 8);
    let native = new_native(vm, shared, "CFrame.new", |ctx, shared| {
        let (x, y, z) = if ctx.arg(0).is_vec() {
            let v = ctx.to_vector(0);
            (v.x, v.y, v.z)
        } else {
            (
                finite_float(number_arg(ctx, 0, 0.0)),
                finite_float(number_arg(ctx, 1, 0.0)),
                finite_float(number_arg(ctx, 2, 0.0)),
            )
        };
        let value = to_lua(
            shared,
            ctx.vm,
            &ReflectionVariant::make_identity_coordinate_frame(x, y, z),
        );
        ctx.push_value(value);
        Ok(())
    });
    set_table_field(vm, cframe_lib, "new", Value::Native(native));
    let identity = to_lua(
        shared,
        vm,
        &ReflectionVariant::make_identity_coordinate_frame(0.0, 0.0, 0.0),
    );
    set_table_field(vm, cframe_lib, "identity", identity);
    set_global(vm, "CFrame", Value::Table(cframe_lib));

    // ---- UDim2 ----
    let udim2_lib = vm.new_table(0, 8);
    let native = new_native(vm, shared, "UDim2.new", |ctx, shared| {
        let sx = finite_float(number_arg(ctx, 0, 0.0));
        let ox = number_arg(ctx, 1, 0.0).round() as i32;
        let sy = finite_float(number_arg(ctx, 2, 0.0));
        let oy = number_arg(ctx, 3, 0.0).round() as i32;
        let value = to_lua(
            shared,
            ctx.vm,
            &ReflectionVariant::make_udim2(sx, ox, sy, oy),
        );
        ctx.push_value(value);
        Ok(())
    });
    set_table_field(vm, udim2_lib, "new", Value::Native(native));
    let native = new_native(vm, shared, "UDim2.fromScale", |ctx, shared| {
        let sx = finite_float(number_arg(ctx, 0, 0.0));
        let sy = finite_float(number_arg(ctx, 1, 0.0));
        let value = to_lua(shared, ctx.vm, &ReflectionVariant::make_udim2(sx, 0, sy, 0));
        ctx.push_value(value);
        Ok(())
    });
    set_table_field(vm, udim2_lib, "fromScale", Value::Native(native));
    let native = new_native(vm, shared, "UDim2.fromOffset", |ctx, shared| {
        let ox = number_arg(ctx, 0, 0.0).round() as i32;
        let oy = number_arg(ctx, 1, 0.0).round() as i32;
        let value = to_lua(
            shared,
            ctx.vm,
            &ReflectionVariant::make_udim2(0.0, ox, 0.0, oy),
        );
        ctx.push_value(value);
        Ok(())
    });
    set_table_field(vm, udim2_lib, "fromOffset", Value::Native(native));
    set_global(vm, "UDim2", Value::Table(udim2_lib));

    // ---- NumberRange ----
    let number_range_lib = vm.new_table(0, 4);
    let native = new_native(vm, shared, "NumberRange.new", |ctx, shared| {
        let min_value = finite_float(number_arg(ctx, 0, 0.0));
        let max_value = finite_float(number_arg(ctx, 1, 1.0));
        let value = to_lua(
            shared,
            ctx.vm,
            &ReflectionVariant::make_number_range(min_value, max_value),
        );
        ctx.push_value(value);
        Ok(())
    });
    set_table_field(vm, number_range_lib, "new", Value::Native(native));
    set_global(vm, "NumberRange", Value::Table(number_range_lib));

    install_enum_library(vm, shared);
}

fn install_enum_library(vm: &mut VMState, shared: &Shared) {
    // ---- EnumItem metatable ----
    let item_meta = vm.new_table(0, 8);
    let type_value = Value::String(vm.intern_str("EnumItem"));
    set_table_field(vm, item_meta, "__type", type_value);
    let native = new_native(vm, shared, "enumitem.__tostring", |ctx, _shared| {
        let mut type_name = String::new();
        let mut item_name = String::new();
        if let Value::Table(table) = ctx.arg(0) {
            let key = ctx.vm.intern_str("EnumType");
            let value = ctx.vm.table_get(table, Value::String(key));
            if let Some(text) = value_string(ctx.vm, value) {
                type_name = text;
            }
            let key = ctx.vm.intern_str("Name");
            let value = ctx.vm.table_get(table, Value::String(key));
            if let Some(text) = value_string(ctx.vm, value) {
                item_name = text;
            }
        }
        ctx.push_string(format!("Enum.{type_name}.{item_name}").as_bytes());
        Ok(())
    });
    set_table_field(vm, item_meta, "__tostring", Value::Native(native));

    // ---- Enum type metatable ----
    let type_meta = vm.new_table(0, 8);
    let native = new_native(vm, shared, "enumtype.__index", |ctx, shared| {
        let (Value::Table(type_table), Value::String(key)) = (ctx.arg(0), ctx.arg(1)) else {
            ctx.push_nil();
            return Ok(());
        };
        let type_name = {
            let interned = ctx.vm.intern_str("__enumTypeName");
            let value = ctx.vm.table_get(type_table, Value::String(interned));
            value_string(ctx.vm, value).unwrap_or_default()
        };
        let item_name = value_string(ctx.vm, Value::String(key)).unwrap_or_default();
        let item = to_lua(
            shared,
            ctx.vm,
            &ReflectionVariant::make_enum_item(type_name, item_name, 0),
        );
        if let Value::Table(item_table) = item {
            let interned = ctx.vm.intern_str("__enumItemMeta");
            let item_meta = ctx.vm.table_get(type_table, Value::String(interned));
            if let Value::Table(meta) = item_meta {
                if let Some(object) = ctx.vm.table_mut(item_table) {
                    object.metatable = Some(meta);
                }
                ctx.vm.write_barrier(item_table, meta);
            }
        }
        if let Some(object) = ctx.vm.table_mut(type_table) {
            object.raw_set(Value::String(key), item);
        }
        ctx.vm.write_barrier_val(type_table, Value::String(key));
        ctx.vm.write_barrier_val(type_table, item);
        ctx.push_value(item);
        Ok(())
    });
    set_table_field(vm, type_meta, "__index", Value::Native(native));

    // ---- Enum root ----
    let enum_lib = vm.new_table(0, 4);
    set_table_field(vm, enum_lib, "__enumItemMeta", Value::Table(item_meta));
    set_table_field(vm, enum_lib, "__enumTypeMeta", Value::Table(type_meta));
    let root_meta = vm.new_table(0, 4);
    let native = new_native(vm, shared, "enum.__index", |ctx, _shared| {
        let (Value::Table(root_table), Value::String(key)) = (ctx.arg(0), ctx.arg(1)) else {
            ctx.push_nil();
            return Ok(());
        };
        let type_name = value_string(ctx.vm, Value::String(key)).unwrap_or_default();
        let interned = ctx.vm.intern_str("__enumItemMeta");
        let item_meta = ctx.vm.table_get(root_table, Value::String(interned));
        let interned = ctx.vm.intern_str("__enumTypeMeta");
        let type_meta = ctx.vm.table_get(root_table, Value::String(interned));
        let type_table = ctx.vm.new_table(0, 4);
        let type_name_value = Value::String(ctx.vm.intern_str(&type_name));
        set_table_field(ctx.vm, type_table, "__enumTypeName", type_name_value);
        if let Value::Table(meta) = item_meta {
            set_table_field(ctx.vm, type_table, "__enumItemMeta", Value::Table(meta));
        }
        if let Value::Table(meta) = type_meta {
            if let Some(object) = ctx.vm.table_mut(type_table) {
                object.metatable = Some(meta);
            }
            ctx.vm.write_barrier(type_table, meta);
        }
        let cached = Value::Table(type_table);
        if let Some(object) = ctx.vm.table_mut(root_table) {
            object.raw_set(Value::String(key), cached);
        }
        ctx.vm.write_barrier_val(root_table, Value::String(key));
        ctx.vm.write_barrier_val(root_table, cached);
        ctx.push_table(Some(type_table));
        Ok(())
    });
    set_table_field(vm, root_meta, "__index", Value::Native(native));
    if let Some(object) = vm.table_mut(enum_lib) {
        object.metatable = Some(root_meta);
    }
    vm.write_barrier(enum_lib, root_meta);
    set_global(vm, "Enum", Value::Table(enum_lib));
}

fn install_task_library(vm: &mut VMState, shared: &Shared) {
    let task_lib = vm.new_table(0, 8);

    let native = new_native(vm, shared, "task.wait", |ctx, shared| {
        let co = ctx.co;
        let main = ctx.vm.main_thread();
        let outside = co == main
            || ctx
                .vm
                .coroutine(co)
                .map(|c| c.caller.is_none())
                .unwrap_or(true);
        if outside {
            return Err(fail(
                ctx,
                "task.wait: attempt to yield from outside a coroutine",
            ));
        }
        let requested = if ctx.arg(0).is_nil() {
            0.0
        } else {
            ctx.to_number(0, 0.0)
        };
        runtime::schedule_wait(
            shared,
            ctx.vm,
            co,
            runtime::sanitize_wait_seconds(requested),
        );
        VM::new(ctx.vm).yield_current_coroutine(Some(co), &[])?;
        Ok(())
    });
    set_table_field(vm, task_lib, "wait", Value::Native(native));

    let native = new_native(vm, shared, "task.spawn", |ctx, shared| {
        let callable = ctx.arg(0);
        if !callable.is_callable() && !callable.is_thr() {
            return Err(fail(ctx, "task.spawn: expected function or thread"));
        }
        if (ctx.nargs - 1).max(0) as usize > MAX_TASK_ARGS {
            return Err(fail(ctx, "task.spawn: too many arguments"));
        }
        let mut args = Vec::new();
        for index in 1..ctx.nargs {
            args.push(ctx.arg(index));
        }
        if !runtime::resume_now_lua(shared, ctx.vm, Some(ctx.co), callable, &args) {
            return Err(fail(ctx, "task.spawn: target thread is not suspended"));
        }
        Ok(())
    });
    set_table_field(vm, task_lib, "spawn", Value::Native(native));

    let native = new_native(vm, shared, "task.defer", |ctx, shared| {
        let callable = ctx.arg(0);
        if !callable.is_callable() && !callable.is_thr() {
            return Err(fail(ctx, "task.defer: expected function or thread"));
        }
        if (ctx.nargs - 1).max(0) as usize > MAX_TASK_ARGS {
            return Err(fail(ctx, "task.defer: too many arguments"));
        }
        let mut args = Vec::new();
        for index in 1..ctx.nargs {
            args.push(ctx.arg(index));
        }
        if runtime::schedule_callable(shared, ctx.vm, 0.0, callable, &args).is_none() {
            return Err(fail(ctx, "task.defer: target thread is not suspended"));
        }
        Ok(())
    });
    set_table_field(vm, task_lib, "defer", Value::Native(native));

    let native = new_native(vm, shared, "task.delay", |ctx, shared| {
        let seconds = if ctx.arg(0).is_nil() {
            0.0
        } else {
            ctx.to_number(0, 0.0)
        };
        let callable = ctx.arg(1);
        if !callable.is_callable() && !callable.is_thr() {
            return Err(fail(
                ctx,
                "task.delay: expected function or thread as argument #2",
            ));
        }
        if (ctx.nargs - 2).max(0) as usize > MAX_TASK_ARGS {
            return Err(fail(ctx, "task.delay: too many arguments"));
        }
        let mut args = Vec::new();
        for index in 2..ctx.nargs {
            args.push(ctx.arg(index));
        }
        if runtime::schedule_callable(shared, ctx.vm, seconds, callable, &args).is_none() {
            return Err(fail(ctx, "task.delay: target thread is not suspended"));
        }
        Ok(())
    });
    set_table_field(vm, task_lib, "delay", Value::Native(native));

    set_global(vm, "task", Value::Table(task_lib));
    for alias in ["wait", "spawn", "delay"] {
        let interned = vm.intern_str(alias);
        let value = vm.table_get(task_lib, Value::String(interned));
        set_global(vm, alias, value);
    }
}

fn install_drawing_library(vm: &mut VMState, shared: &Shared) {
    let drawing_lib = vm.new_table(0, 8);

    let native = new_native(vm, shared, "Drawing.new", |ctx, shared| {
        let Some(shape) = arg_string(ctx, 0) else {
            return Err(fail(ctx, "Drawing.new: shape name must be a string"));
        };
        let value = drawing::create(shared, ctx.vm, &shape);
        if value.is_nil() {
            return Err(fail(
                ctx,
                "Drawing.new: invalid shape or drawing limit reached",
            ));
        }
        ctx.push_value(value);
        Ok(())
    });
    set_table_field(vm, drawing_lib, "new", Value::Native(native));

    let native = new_native(vm, shared, "Drawing.clear", |ctx, shared| {
        drawing::clear(shared, ctx.vm, Some(ctx.co));
        Ok(())
    });
    set_table_field(vm, drawing_lib, "clear", Value::Native(native));

    let native = new_native(vm, shared, "Drawing.getdrawings", |ctx, shared| {
        let list = drawing::get_drawings(shared);
        let table = ctx.vm.new_table(list.len(), 0);
        for (index, value) in list.iter().enumerate() {
            let key = Value::Number((index + 1) as f64);
            if let Some(object) = ctx.vm.table_mut(table) {
                object.raw_set(key, *value);
            }
            ctx.vm.write_barrier_val(table, *value);
        }
        ctx.push_table(Some(table));
        Ok(())
    });
    set_table_field(vm, drawing_lib, "getdrawings", Value::Native(native));

    let native = new_native(vm, shared, "Drawing.addHook", |ctx, shared| {
        let Some(event) = arg_string(ctx, 0) else {
            return Err(fail(ctx, "Drawing.addHook: event must be a string"));
        };
        let callback = ctx.arg(1);
        if !callback.is_callable() {
            return Err(fail(ctx, "Drawing.addHook: callback must be a function"));
        }
        let hook_id = drawing::add_hook(shared, ctx.vm, &event, callback);
        if hook_id == 0 {
            return Err(fail(
                ctx,
                "Drawing.addHook: unknown event or active hook limit reached",
            ));
        }
        ctx.push_int(hook_id as i64);
        Ok(())
    });
    set_table_field(vm, drawing_lib, "addHook", Value::Native(native));

    let native = new_native(vm, shared, "Drawing.removeHook", |ctx, shared| {
        let hook_id = ctx.to_int(0, -1);
        if hook_id <= 0 {
            ctx.push_bool(false);
            return Ok(());
        }
        let removed = drawing::remove_hook(shared, ctx.vm, hook_id as u64);
        ctx.push_bool(removed);
        Ok(())
    });
    set_table_field(vm, drawing_lib, "removeHook", Value::Native(native));

    let native = new_native(vm, shared, "Drawing.render", |ctx, shared| {
        drawing::render(shared, ctx.vm, Some(ctx.co));
        Ok(())
    });
    set_table_field(vm, drawing_lib, "render", Value::Native(native));

    set_global(vm, "Drawing", Value::Table(drawing_lib));
}

// ---------------------------------------------------------------------------
// Global functions
// ---------------------------------------------------------------------------

fn global_typeof(ctx: &mut HostContext<'_>, shared: &Shared) -> Result<(), VmSignal> {
    if ctx.nargs < 1 {
        return Err(fail(ctx, "missing argument #1 to 'typeof'"));
    }
    let value = ctx.arg(0);
    if value.is_vec() {
        ctx.push_string(b"Vector3");
        return Ok(());
    }
    if let Value::Userdata(userdata) = value {
        let tag = ctx
            .vm
            .userdata(userdata)
            .map(|object| object.tag)
            .unwrap_or(0);
        match tag {
            runtime::TAG_INSTANCE => {
                if let Some(instance) = instance_from_handle(shared, ctx.vm, value) {
                    let class_name = instance.class_name();
                    ctx.push_string(class_name.as_bytes());
                    return Ok(());
                }
            }
            runtime::TAG_SIGNAL => {
                ctx.push_string(b"RBXScriptSignal");
                return Ok(());
            }
            runtime::TAG_CONNECTION => {
                ctx.push_string(b"RBXScriptConnection");
                return Ok(());
            }
            runtime::TAG_DRAWING => {
                ctx.push_string(b"Drawing");
                return Ok(());
            }
            _ => {}
        }
    }
    if let Value::Table(table) = value {
        let interned = ctx.vm.intern_str("__type");
        let tag = ctx.vm.table_get(table, Value::String(interned));
        if let Some(text) = value_string(ctx.vm, tag) {
            ctx.push_string(text.as_bytes());
            return Ok(());
        }
    }
    if let Some(metatable) = ctx.vm.get_metatable(value) {
        let interned = ctx.vm.intern_str("__type");
        let tag = ctx.vm.table_get(metatable, Value::String(interned));
        if let Some(text) = value_string(ctx.vm, tag) {
            ctx.push_string(text.as_bytes());
            return Ok(());
        }
    }
    let type_name = ctx.vm.type_name(value).to_string();
    ctx.push_string(type_name.as_bytes());
    Ok(())
}

fn global_instance_new(ctx: &mut HostContext<'_>, shared: &Shared) -> Result<(), VmSignal> {
    let Some(class_name) = arg_string(ctx, 0) else {
        return Err(fail(ctx, "Instance.new: class name must be a string"));
    };
    let parent = if ctx.arg(1).is_nil() {
        None
    } else {
        match runtime::instance_from_value(shared, ctx.vm, ctx.arg(1)) {
            Some(parent) => Some(parent),
            None => {
                return Err(fail(ctx, "Instance.new: parent must be an Instance or nil"));
            }
        }
    };
    match create_instance(shared, ctx.vm, parent.as_ref(), &class_name, "") {
        Ok(instance) => {
            push_instance(ctx, shared, &instance);
            Ok(())
        }
        Err(error) => Err(fail(
            ctx,
            format!(
                "Instance.new: {}",
                if error.message().is_empty() {
                    "failed"
                } else {
                    error.message()
                }
            ),
        )),
    }
}
