//! Host embedding context, mirroring `CLVM/VM/include/host_api.hpp`.

use std::rc::Rc;

use clvm_core::{GcRef, NativeDyn, NativeFunc, UserdataPayload, VMState, Value, Vec3, VmSignal};

use crate::vm::VM;

/// A host callback receiving an argument/result context.
///
/// The C++ callback returns void and throws on error; the Rust port returns
/// the error so it always propagates.
pub type HostCallback = Rc<dyn for<'a> Fn(&mut HostContext<'a>) -> Result<(), VmSignal>>;

/// Arguments and results of one native host call, mirroring `HostContext`.
pub struct HostContext<'a> {
    /// Runtime state.
    pub vm: &'a mut VMState,
    /// Calling coroutine.
    pub co: GcRef,
    /// Argument count.
    pub nargs: i32,
    /// Absolute index of the first argument on the coroutine stack.
    pub base: usize,
    /// Values the callback wants to return.
    pub results: Vec<Value>,
}

impl<'a> HostContext<'a> {
    /// Build a context.
    pub fn new(vm: &'a mut VMState, co: GcRef, nargs: i32, base: usize) -> Self {
        Self {
            vm,
            co,
            nargs,
            base,
            results: Vec::new(),
        }
    }

    /// Argument `index`, or nil when out of range.
    pub fn arg(&self, index: i32) -> Value {
        if index < 0 || index >= self.nargs {
            return Value::Nil;
        }
        self.vm.co_get(self.co, self.base + index as usize)
    }

    /// True when argument `idx` is nil.
    pub fn is_nil(&self, idx: i32) -> bool {
        self.arg(idx).is_nil()
    }
    /// True when argument `idx` is a boolean.
    pub fn is_bool(&self, idx: i32) -> bool {
        self.arg(idx).is_bool()
    }
    /// True when argument `idx` is a number.
    pub fn is_number(&self, idx: i32) -> bool {
        self.arg(idx).is_num()
    }
    /// True when argument `idx` is a string.
    pub fn is_string(&self, idx: i32) -> bool {
        self.arg(idx).is_str()
    }
    /// True when argument `idx` is a table.
    pub fn is_table(&self, idx: i32) -> bool {
        self.arg(idx).is_tab()
    }
    /// True when argument `idx` is callable.
    pub fn is_function(&self, idx: i32) -> bool {
        self.arg(idx).is_callable()
    }
    /// True when argument `idx` is a vector.
    pub fn is_vector(&self, idx: i32) -> bool {
        self.arg(idx).is_vec()
    }
    /// True when argument `idx` is a buffer.
    pub fn is_buffer(&self, idx: i32) -> bool {
        self.arg(idx).is_buf()
    }
    /// True when argument `idx` is userdata.
    pub fn is_userdata(&self, idx: i32) -> bool {
        self.arg(idx).is_udata()
    }
    /// True when argument `idx` is a coroutine.
    pub fn is_coroutine(&self, idx: i32) -> bool {
        self.arg(idx).is_thr()
    }

    /// Argument `idx` as userdata.
    pub fn to_userdata(&self, idx: i32) -> Option<GcRef> {
        match self.arg(idx) {
            Value::Userdata(r) => Some(r),
            _ => None,
        }
    }
    /// Argument `idx` as a table.
    pub fn to_table(&self, idx: i32) -> Option<GcRef> {
        match self.arg(idx) {
            Value::Table(r) => Some(r),
            _ => None,
        }
    }
    /// Argument `idx` as a closure.
    pub fn to_closure(&self, idx: i32) -> Option<GcRef> {
        match self.arg(idx) {
            Value::Closure(r) => Some(r),
            _ => None,
        }
    }
    /// Argument `idx` as a native.
    pub fn to_native(&self, idx: i32) -> Option<GcRef> {
        match self.arg(idx) {
            Value::Native(r) => Some(r),
            _ => None,
        }
    }
    /// Argument `idx` as a buffer.
    pub fn to_buffer(&self, idx: i32) -> Option<GcRef> {
        match self.arg(idx) {
            Value::Buffer(r) => Some(r),
            _ => None,
        }
    }
    /// Argument `idx` as a coroutine.
    pub fn to_coroutine(&self, idx: i32) -> Option<GcRef> {
        match self.arg(idx) {
            Value::Coroutine(r) => Some(r),
            _ => None,
        }
    }

    /// Argument `idx` as a boolean (nil yields `def`).
    pub fn to_bool(&self, idx: i32, def: bool) -> bool {
        match self.arg(idx) {
            Value::Boolean(b) => b,
            Value::Nil => def,
            _ => true,
        }
    }

    /// Argument `idx` as a number, or `def`.
    pub fn to_number(&self, idx: i32, def: f64) -> f64 {
        match self.arg(idx) {
            Value::Number(n) => n,
            Value::String(s) => self
                .vm
                .string_bytes(s)
                .and_then(crate::vm::parse_number)
                .unwrap_or(def),
            _ => def,
        }
    }

    /// Argument `idx` as an integer.
    pub fn to_int(&self, idx: i32, def: i64) -> i64 {
        self.to_number(idx, def as f64) as i64
    }

    /// Argument `idx` rendered with `tostring` semantics.
    pub fn to_string(&mut self, idx: i32, def: &[u8]) -> Result<Vec<u8>, VmSignal> {
        if idx < 0 || idx >= self.nargs {
            return Ok(def.to_vec());
        }
        let v = self.vm.co_get(self.co, self.base + idx as usize);
        VM::new(self.vm).value_to_string(self.co, v)
    }

    /// Argument `idx` as a vector.
    pub fn to_vector(&self, idx: i32) -> Vec3 {
        match self.arg(idx) {
            Value::Vector(v) => v,
            _ => Vec3::default(),
        }
    }

    /// Push nil onto the result list.
    pub fn push_nil(&mut self) {
        self.results.push(Value::Nil);
    }
    /// Push a boolean.
    pub fn push_bool(&mut self, b: bool) {
        self.results.push(Value::Boolean(b));
    }
    /// Push a number.
    pub fn push_number(&mut self, n: f64) {
        self.results.push(Value::Number(n));
    }
    /// Push an integer.
    pub fn push_int(&mut self, i: i64) {
        self.results.push(Value::int(i));
    }
    /// Push a string.
    pub fn push_string(&mut self, bytes: &[u8]) {
        let s = self.vm.intern_string(bytes);
        self.results.push(Value::String(s));
    }
    /// Push a vector.
    pub fn push_vector(&mut self, x: f32, y: f32, z: f32) {
        self.results.push(Value::Vector(Vec3::new(x, y, z)));
    }
    /// Push a table.
    pub fn push_table(&mut self, t: Option<GcRef>) {
        self.results.push(t.map_or(Value::Nil, Value::Table));
    }
    /// Push a closure.
    pub fn push_closure(&mut self, c: Option<GcRef>) {
        self.results.push(c.map_or(Value::Nil, Value::Closure));
    }
    /// Push a native function.
    pub fn push_native(&mut self, n: Option<GcRef>) {
        self.results.push(n.map_or(Value::Nil, Value::Native));
    }
    /// Push a buffer.
    pub fn push_buffer(&mut self, b: Option<GcRef>) {
        self.results.push(b.map_or(Value::Nil, Value::Buffer));
    }
    /// Push a coroutine.
    pub fn push_coroutine(&mut self, c: Option<GcRef>) {
        self.results.push(c.map_or(Value::Nil, Value::Coroutine));
    }
    /// Push userdata.
    pub fn push_userdata(&mut self, u: Option<GcRef>) {
        self.results.push(u.map_or(Value::Nil, Value::Userdata));
    }
    /// Push an arbitrary value.
    pub fn push_value(&mut self, v: Value) {
        self.results.push(v);
    }

    /// Allocate a table.
    pub fn new_table(&mut self, narr: usize, nhash: usize) -> GcRef {
        self.vm.new_table(narr, nhash)
    }

    /// Allocate userdata with an optional metatable.
    pub fn new_userdata(
        &mut self,
        payload: UserdataPayload,
        size: usize,
        tag: i32,
        mt: Option<GcRef>,
    ) -> GcRef {
        let ud = self.vm.new_userdata(payload, size, tag);
        if let Some(mt) = mt {
            if let Some(u) = self.vm.userdata_mut(ud) {
                u.metatable = Some(mt);
            }
            self.vm.write_barrier(ud, mt);
        }
        ud
    }

    /// Allocate a native function that runs a host callback.
    pub fn new_native(&mut self, name: &str, cb: HostCallback) -> GcRef {
        let func = NativeFunc::Dynamic(wrap_host_callback(cb));
        self.vm.new_native(name, func)
    }

    /// Raise an error from the callback.
    pub fn error(&mut self, msg: &str) -> Result<(), VmSignal> {
        let signal = VM::new(self.vm).runtime_error(Some(self.co), msg, 1);
        Err(signal)
    }

    /// Push the collected results at the coroutine top and report their count.
    pub fn finish_return(&mut self) -> i32 {
        let values = std::mem::take(&mut self.results);
        let mut count = 0;
        for v in values {
            self.vm.co_push(self.co, v);
            count += 1;
        }
        count
    }
}

/// Wrap a host callback in the native calling convention.
pub fn wrap_host_callback(cb: HostCallback) -> NativeDyn {
    Rc::new(
        move |vm: &mut VMState, co: GcRef, nargs: i32, base: usize| -> Result<i32, VmSignal> {
            let mut ctx = HostContext::new(vm, co, nargs, base);
            cb(&mut ctx)?;
            Ok(ctx.finish_return())
        },
    )
}
