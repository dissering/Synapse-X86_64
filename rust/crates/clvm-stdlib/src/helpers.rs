//! Shared argument and registration helpers for the standard library.

use std::rc::Rc;

use clvm_core::{GCColor, GcRef, NativeFn, NativeFunc, VMState, Value, VmSignal};
use clvm_vm::vm::VM;

/// Push `vals` at the coroutine top and report the count, mirroring the C++
/// `returnValues`/`returnVector` helpers.
pub fn return_values(vm: &mut VMState, co: GcRef, vals: &[Value]) -> i32 {
    let mut top = vm.co_top(co);
    vm.co_ensure_stack(co, top + vals.len() + 4);
    for v in vals {
        vm.co_set(co, top, *v);
        top += 1;
    }
    vm.co_set_top(co, top);
    vals.len() as i32
}

/// Read argument `idx` as a number, raising the C++ error messages.
pub fn require_number(
    vm: &mut VMState,
    co: GcRef,
    nargs: i32,
    base: usize,
    idx: i32,
    fn_name: &str,
) -> Result<f64, VmSignal> {
    if idx >= nargs {
        return VM::new(vm).raise(
            Some(co),
            format!(
                "missing argument #{} to '{}' (number expected)",
                idx + 1,
                fn_name
            ),
            1,
        );
    }
    let v = vm.co_get(co, base + idx as usize);
    if let Some(n) = VM::new(vm).try_coerce_number(v) {
        return Ok(n);
    }
    let type_name = vm.type_name(v);
    VM::new(vm).raise(
        Some(co),
        format!(
            "invalid argument #{} to '{}' (number expected, got {})",
            idx + 1,
            fn_name,
            type_name
        ),
        1,
    )
}

/// Read argument `idx` as a table, raising the C++ error messages.
pub fn require_table(
    vm: &mut VMState,
    co: GcRef,
    nargs: i32,
    base: usize,
    idx: i32,
    fn_name: &str,
) -> Result<GcRef, VmSignal> {
    let v = if idx < nargs {
        vm.co_get(co, base + idx as usize)
    } else {
        Value::Nil
    };
    if let Value::Table(t) = v {
        if vm.table(t).is_some() {
            return Ok(t);
        }
    }
    let got = if idx < nargs {
        vm.type_name(v)
    } else {
        "no value"
    };
    VM::new(vm).raise(
        Some(co),
        format!(
            "invalid argument #{} to '{}' (table expected, got {})",
            idx + 1,
            fn_name,
            got
        ),
        1,
    )
}

/// Register a native function on a library table, mirroring `registerLibFunc`.
pub fn register_lib_func(vm: &mut VMState, tab: GcRef, name: &str, f: NativeFn) {
    let key = vm.intern_str(name);
    let native = vm.new_native_fn(name, f);
    vm.table_set(tab, Value::String(key), Value::Native(native));
    vm.write_barrier(tab, key);
    vm.write_barrier(tab, native);
}

/// Register a native function with hidden captures kept alive by the GC.
pub fn register_lib_func_dyn<F>(
    vm: &mut VMState,
    tab: GcRef,
    name: &str,
    captures: Vec<Value>,
    f: F,
) where
    F: Fn(&mut VMState, GcRef, i32, usize) -> Result<i32, VmSignal> + 'static,
{
    let key = vm.intern_str(name);
    let native = vm.new_native(name, NativeFunc::Dynamic(Rc::new(f)));
    if let Some(n) = vm.native_mut(native) {
        n.captures = captures;
    }
    vm.table_set(tab, Value::String(key), Value::Native(native));
    vm.write_barrier(tab, key);
    vm.write_barrier(tab, native);
}

/// Register a native function as a global, mirroring `registerGlobalFunc`.
pub fn register_global_func(vm: &mut VMState, name: &str, f: NativeFn) {
    let globals = vm.globals();
    register_lib_func(vm, globals, name, f);
}

/// Register a capturing native as a global.
pub fn register_global_func_dyn<F>(vm: &mut VMState, name: &str, captures: Vec<Value>, f: F)
where
    F: Fn(&mut VMState, GcRef, i32, usize) -> Result<i32, VmSignal> + 'static,
{
    let globals = vm.globals();
    register_lib_func_dyn(vm, globals, name, captures, f);
}

/// Pin a heap object so the collector never frees it (`GCColor::Fixed`).
pub fn pin_object(vm: &mut VMState, obj: GcRef) {
    if let Some(header) = vm.header_mut(obj) {
        header.color = GCColor::Fixed;
    }
}

/// Store `value` under `name` in a table and run the write barriers.
pub fn table_set_global(vm: &mut VMState, tab: GcRef, name: &str, value: Value) {
    let key = vm.intern_str(name);
    vm.table_set(tab, Value::String(key), value);
    vm.write_barrier(tab, key);
    vm.write_barrier_val(tab, value);
}
