//! Wire bytecode API and the high-level host VM, mirroring
//! `CLVM/VM/src/clvm_api.cpp` and the `HostVM` part of `host_api.cpp`.

use clvm_bytecode::{error_blob, is_bytecode};
use clvm_compiler::BytecodeCompiler;
use clvm_core::{CallResult, GcRef, VMState, Value, VmSignal};

use crate::host_api::{wrap_host_callback, HostCallback};
use crate::vm::{VmSignalExt, VM};

/// Compiler options, mirroring `clvm::CompileOptions`.
#[derive(Clone, Debug)]
pub struct CompileOptions {
    /// Optimization level.
    pub optimization_level: i32,
    /// Debug level.
    pub debug_level: i32,
    /// Chunk name.
    pub chunk_name: String,
}

impl Default for CompileOptions {
    fn default() -> Self {
        Self {
            optimization_level: 1,
            debug_level: 2,
            chunk_name: "=CLVM".into(),
        }
    }
}

/// Serialize a prototype hierarchy, mirroring `serializeBytecode`.
pub fn serialize_bytecode(vm: &VMState, proto: Option<GcRef>) -> Vec<u8> {
    clvm_bytecode::serialize(vm, proto)
}

/// Deserialize a prototype hierarchy, mirroring `deserializeBytecode`.
pub fn deserialize_bytecode(vm: &mut VMState, data: &[u8]) -> Result<GcRef, String> {
    clvm_bytecode::deserialize(vm, data)
}

/// Compile source straight to wire bytecode, mirroring `compileToBytecode`.
pub fn compile_to_bytecode(source: &str, opts: &CompileOptions) -> Vec<u8> {
    let mut temp = VMState::new();
    let result = {
        let mut compiler = BytecodeCompiler::new(&mut temp, &opts.chunk_name);
        compiler.compile_source(source)
    };
    match result {
        Ok(proto) => serialize_bytecode(&temp, Some(proto)),
        Err(err) => error_blob(&err.to_string()),
    }
}

/// Load bytecode or source into a callable closure, mirroring
/// `loadBytecodeChunk`.
pub fn load_bytecode_chunk(
    vm: &mut VMState,
    chunk_name: &str,
    data: &[u8],
) -> Result<GcRef, String> {
    if is_bytecode(data) {
        let proto = deserialize_bytecode(vm, data)?;
        let globals = vm.globals();
        return Ok(vm.new_closure(Some(proto), Some(globals)));
    }
    if data.first() == Some(&clvm_bytecode::CLVM_BYTECODE_ERROR) {
        return Err(String::from_utf8_lossy(&data[1..]).into_owned());
    }
    let source = std::str::from_utf8(data).map_err(|_| "source is not valid UTF-8".to_string())?;
    let proto = {
        let mut compiler = BytecodeCompiler::new(vm, chunk_name);
        compiler.compile_source(source).map_err(|e| e.to_string())?
    };
    let globals = vm.globals();
    Ok(vm.new_closure(Some(proto), Some(globals)))
}

/// Execute a bytecode blob on a host VM, mirroring `executeBytecode`.
pub fn execute_bytecode(host: &mut HostVM, chunk_name: &str, bytecode: &[u8]) -> CallResult {
    let cl = match load_bytecode_chunk(host.state_mut(), chunk_name, bytecode) {
        Ok(cl) => cl,
        Err(err) => {
            let err_val = Value::String(host.state_mut().intern_str(&err));
            return CallResult::failure(err, err_val, "");
        }
    };
    host.state_mut().push_temp_root(cl);
    let main = host.state().main_thread();
    let result =
        VM::new(host.state_mut()).protected_call(Some(main), Value::Closure(cl), &[], None);
    host.state_mut().pop_temp_root(1);
    match result {
        Ok(res) => res,
        Err(sig) => {
            let err = sig.into_error();
            CallResult::failure(err.message, err.err_val, err.traceback)
        }
    }
}

/// High-level embedding VM, mirroring `clvm::HostVM`.
///
/// Unlike the C++ class this one does not open the standard library itself:
/// `clvm-stdlib` depends on this crate, so library registration is a
/// `clvm_stdlib::open_standard_libraries` call on [`HostVM::state_mut`].
pub struct HostVM {
    state: VMState,
    api_stack: Vec<Value>,
}

impl Default for HostVM {
    fn default() -> Self {
        Self::new()
    }
}

impl HostVM {
    /// New host VM with a fresh state.
    pub fn new() -> Self {
        Self {
            state: VMState::new(),
            api_stack: Vec::new(),
        }
    }

    /// Runtime state.
    pub fn state(&self) -> &VMState {
        &self.state
    }

    /// Runtime state, mutably.
    pub fn state_mut(&mut self) -> &mut VMState {
        &mut self.state
    }

    /// Set the instruction budget.
    pub fn set_instruction_limit(&mut self, max: u64) {
        self.state.sandbox.instruction_limit = max;
        self.state.sandbox.instructions_executed = 0;
    }

    /// Reset the instruction counter.
    pub fn reset_instruction_counter(&mut self) {
        self.state.sandbox.instructions_executed = 0;
    }

    /// Instructions executed so far.
    pub fn instructions_executed(&self) -> u64 {
        self.state.sandbox.instructions_executed
    }

    /// Set the heap limit.
    pub fn set_memory_limit(&mut self, max_bytes: usize) {
        self.state.sandbox.memory_limit_bytes = max_bytes;
    }

    /// Accounted heap bytes.
    pub fn memory_used_bytes(&self) -> usize {
        self.state.bytes_allocated
    }

    /// Run a full collection.
    pub fn collect_garbage(&mut self) {
        self.state.collect_garbage();
    }

    /// Install the output handler used by `print`.
    pub fn set_print_handler(&mut self, handler: Box<dyn FnMut(&str)>) {
        self.state.print_sink = Some(handler);
    }

    /// Set a global to nil.
    pub fn set_global_nil(&mut self, name: &str) {
        self.set_global_value(name, Value::Nil);
    }

    /// Set a global to a boolean.
    pub fn set_global_bool(&mut self, name: &str, v: bool) {
        self.set_global_value(name, Value::Boolean(v));
    }

    /// Set a global to a number.
    pub fn set_global_number(&mut self, name: &str, v: f64) {
        self.set_global_value(name, Value::Number(v));
    }

    /// Set a global to a string.
    pub fn set_global_string(&mut self, name: &str, v: &[u8]) {
        let s = self.state.intern_string(v);
        self.set_global_value(name, Value::String(s));
    }

    /// Set a global to a vector.
    pub fn set_global_vector(&mut self, name: &str, x: f32, y: f32, z: f32) {
        self.set_global_value(name, Value::Vector(clvm_core::Vec3::new(x, y, z)));
    }

    /// Set a global to an arbitrary value.
    pub fn set_global_value(&mut self, name: &str, v: Value) {
        let key = self.state.intern_str(name);
        let globals = self.state.globals();
        self.state.table_set(globals, Value::String(key), v);
        self.state.write_barrier(globals, key);
        self.state.write_barrier_val(globals, v);
    }

    /// Read a global.
    pub fn get_global_value(&mut self, name: &str) -> Value {
        let key = self.state.intern_str(name);
        let globals = self.state.globals();
        self.state.table_get(globals, Value::String(key))
    }

    /// Register a native host function as a global.
    pub fn register_function(&mut self, name: &str, cb: HostCallback) {
        let native = self
            .state
            .new_native(name, clvm_core::NativeFunc::Dynamic(wrap_host_callback(cb)));
        let key = self.state.intern_str(name);
        let globals = self.state.globals();
        self.state
            .table_set(globals, Value::String(key), Value::Native(native));
        self.state.write_barrier(globals, key);
        self.state.write_barrier(globals, native);
    }

    /// Register a library table of host functions as a global.
    pub fn register_library(&mut self, lib_name: &str, funcs: Vec<(&str, HostCallback)>) {
        let lib = self.state.new_table(0, funcs.len());
        for (name, cb) in funcs {
            let native = self
                .state
                .new_native(name, clvm_core::NativeFunc::Dynamic(wrap_host_callback(cb)));
            let key = self.state.intern_str(name);
            self.state
                .table_set(lib, Value::String(key), Value::Native(native));
            self.state.write_barrier(lib, key);
            self.state.write_barrier(lib, native);
        }
        self.set_global_value(lib_name, Value::Table(lib));
    }

    // ---- explicit value stack ------------------------------------------------

    /// Push nil.
    pub fn push_nil(&mut self) {
        self.api_stack.push(Value::Nil);
    }
    /// Push a boolean.
    pub fn push_bool(&mut self, b: bool) {
        self.api_stack.push(Value::Boolean(b));
    }
    /// Push a number.
    pub fn push_number(&mut self, n: f64) {
        self.api_stack.push(Value::Number(n));
    }
    /// Push an integer.
    pub fn push_int(&mut self, i: i64) {
        self.api_stack.push(Value::int(i));
    }
    /// Push a string, rooting it.
    pub fn push_string(&mut self, sv: &[u8]) {
        let s = self.state.intern_string(sv);
        self.state.push_temp_root(s);
        self.api_stack.push(Value::String(s));
    }
    /// Push a vector.
    pub fn push_vector(&mut self, x: f32, y: f32, z: f32) {
        self.api_stack
            .push(Value::Vector(clvm_core::Vec3::new(x, y, z)));
    }
    /// Push a value, rooting it when it is a GC object.
    pub fn push_value(&mut self, v: Value) {
        if let Some(r) = v.as_gc() {
            self.state.push_temp_root(r);
        }
        self.api_stack.push(v);
    }
    /// Push a fresh table.
    pub fn push_new_table(&mut self, narr: usize, nhash: usize) {
        let t = self.state.new_table(narr, nhash);
        self.state.push_temp_root(t);
        self.api_stack.push(Value::Table(t));
    }
    /// Stack size.
    pub fn stack_size(&self) -> i32 {
        self.api_stack.len() as i32
    }
    /// Peek at `idx` (negative counts from the top).
    pub fn peek(&self, idx: i32) -> Value {
        let n = self.api_stack.len() as i32;
        let real = if idx < 0 { n + idx } else { idx };
        if real < 0 || real >= n {
            return Value::Nil;
        }
        self.api_stack[real as usize]
    }
    /// Pop one value.
    pub fn pop(&mut self) -> Value {
        let Some(v) = self.api_stack.pop() else {
            return Value::Nil;
        };
        if v.as_gc().is_some() {
            self.state.pop_temp_root(1);
        }
        v
    }
    /// Pop `n` values.
    pub fn pop_count(&mut self, n: i32) {
        for _ in 0..n.max(0) {
            if self.api_stack.is_empty() {
                break;
            }
            self.pop();
        }
    }
    /// Drop the whole API stack.
    pub fn clear_stack(&mut self) {
        while !self.api_stack.is_empty() {
            self.pop();
        }
    }

    // ---- table helpers ------------------------------------------------------

    /// Read `key` from a table value with metamethods.
    pub fn get_field(&mut self, table_val: Value, key: &str) -> Result<Value, VmSignal> {
        let ks = self.state.intern_str(key);
        let main = self.state.main_thread();
        VM::new(&mut self.state).get_table(main, table_val, Value::String(ks))
    }

    /// Write `key` into a table value with metamethods.
    pub fn set_field(&mut self, table_val: Value, key: &str, val: Value) -> Result<(), VmSignal> {
        let ks = self.state.intern_str(key);
        let main = self.state.main_thread();
        VM::new(&mut self.state).set_table(main, table_val, Value::String(ks), val)
    }

    // ---- compilation & execution -------------------------------------------

    /// Compile source to a prototype.
    pub fn compile(
        &mut self,
        source: &str,
        chunk_name: &str,
    ) -> Result<GcRef, clvm_core::CompileError> {
        let mut compiler = BytecodeCompiler::new(&mut self.state, chunk_name);
        compiler.compile_source(source)
    }

    /// Compile and disassemble source.
    pub fn disassemble(
        &mut self,
        source: &str,
        chunk_name: &str,
    ) -> Result<String, clvm_core::CompileError> {
        let proto = self.compile(source, chunk_name)?;
        Ok(self.disassemble_proto(proto, true))
    }

    /// Disassemble a compiled prototype.
    pub fn disassemble_proto(&self, proto: GcRef, recursive: bool) -> String {
        match self.state.proto(proto) {
            Some(p) => BytecodeCompiler::disassemble(p, recursive, |r| self.state.proto(r)),
            None => "<null proto>\n".into(),
        }
    }

    /// Compile and run a chunk.
    pub fn eval_string(&mut self, source: &str, chunk_name: &str, args: &[Value]) -> CallResult {
        self.reset_instruction_counter();
        let proto = match self.compile(source, chunk_name) {
            Ok(p) => p,
            Err(ce) => {
                let message = ce.to_string();
                let err_val = Value::String(self.state.intern_str(&message));
                return CallResult::failure(message.clone(), err_val, message);
            }
        };
        self.state.push_temp_root(proto);
        let main = self.state.main_thread();
        let result = VM::new(&mut self.state).execute_proto(Some(main), proto, args);
        self.state.pop_temp_root(1);
        match result {
            Ok(res) => res,
            Err(VmSignal::Error(err)) => {
                CallResult::failure(err.message, err.err_val, err.traceback)
            }
            Err(VmSignal::Yield(_)) => {
                let msg = "attempt to yield from the main thread";
                let v = Value::String(self.state.intern_str(msg));
                CallResult::failure(msg, v, msg)
            }
        }
    }

    /// Compile and run a file.
    pub fn eval_file(&mut self, file_path: &str, args: &[Value]) -> CallResult {
        let source = match std::fs::read(file_path) {
            Ok(bytes) => bytes,
            Err(_) => {
                let msg = format!("cannot open file '{file_path}'");
                let v = Value::String(self.state.intern_str(&msg));
                return CallResult::failure(msg.clone(), v, msg);
            }
        };
        match std::str::from_utf8(&source) {
            Ok(text) => self.eval_string(text, &format!("@{file_path}"), args),
            Err(_) => {
                let msg = format!("cannot read script: {file_path}");
                let v = Value::String(self.state.intern_str(&msg));
                CallResult::failure(msg.clone(), v, msg)
            }
        }
    }

    /// Call a global function by name.
    pub fn call_global(&mut self, func_name: &str, args: &[Value]) -> CallResult {
        let func = self.get_global_value(func_name);
        if func.is_nil() {
            let msg = format!("attempt to call nil global '{func_name}'");
            let v = Value::String(self.state.intern_str(&msg));
            return CallResult::failure(msg, v, "");
        }
        self.call_function(func, args)
    }

    /// Call a function value.
    pub fn call_function(&mut self, fn_val: Value, args: &[Value]) -> CallResult {
        self.reset_instruction_counter();
        let main = self.state.main_thread();
        match VM::new(&mut self.state).protected_call(Some(main), fn_val, args, None) {
            Ok(res) => res,
            Err(VmSignal::Error(err)) => {
                CallResult::failure(err.message, err.err_val, err.traceback)
            }
            Err(VmSignal::Yield(_)) => {
                let msg = "attempt to yield from the main thread";
                let v = Value::String(self.state.intern_str(msg));
                CallResult::failure(msg, v, msg)
            }
        }
    }
}
